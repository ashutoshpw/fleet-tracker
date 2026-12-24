// Ported from Apache Commons JEXL 3.7.1 (https://commons.apache.org/proper/commons-jexl/),
// Copyright 2001-2026 The Apache Software Foundation, Apache License 2.0. Modified: rewritten in Rust.

//! Runs parsed expressions the way JEXL does with Traccar's settings: strict, with safe navigation,
//! and with a sandbox that opens only a few Java classes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;

use crate::arithmetic::{self, Operator, is_empty, size, to_boolean};
use crate::error::Error;
use crate::methods;
use crate::object::{Array, ElementType, MAX_TEXT, Map, Object, contains, hash_order};
use crate::syntax::{Case, Function, Member, MemberName, Node, UnaryOperator, Variable};

/// How deep functions can call each other, counted in nested expressions.
const MAX_DEPTH: usize = 200;
/// How deep collections and functions can hold each other.
const MAX_NESTING: usize = 32;
/// How many values a collection can hold, with those of its collections.
const MAX_SIZE: usize = 10_000;

/// Steps for a regular expression that has to be parsed first.
const PATTERN_STEPS: usize = 200;

/// Why evaluation left an expression early.
pub enum Flow {
    Error(Error),
    /// Out of steps. Nothing can catch this one.
    Limit,
    Return(Object),
    Break,
    Continue,
}

impl From<Error> for Flow {
    fn from(error: Error) -> Self {
        Self::Error(error)
    }
}

type Result<T> = std::result::Result<T, Flow>;

fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(Flow::Error(Error::new(message)))
}

/// A function with the variables it took from its surroundings.
#[derive(Debug)]
pub struct Closure {
    function: Arc<Function>,
    captured: Vec<Option<Object>>,
    /// The outer variable that holds this function, so that it can call itself.
    own_slot: Cell<Option<usize>>,
}

pub struct Interpreter<'a> {
    variables: &'a mut IndexMap<String, Object>,
    /// Local variables. `None` until declared.
    frame: Vec<Option<Object>>,
    steps: u64,
    step_limit: u64,
    depth: usize,
}

pub fn run(function: &Function, variables: &mut IndexMap<String, Object>, step_limit: u64) -> crate::Result<Object> {
    let frame = vec![None; function.slots];
    let mut interpreter = Interpreter { variables, frame, steps: 0, step_limit, depth: 0 };
    let result = interpreter.eval(&function.body).or_else(|flow| match flow {
        Flow::Return(value) => Ok(value),
        flow => Err(flow),
    });
    match result {
        // Whoever gets the value can print it without surprises.
        Ok(value) => value.to_limited_string().map(|_| value),
        Err(Flow::Error(error)) => Err(error),
        Err(Flow::Limit) => Err(Error::new("expression takes too many steps")),
        Err(Flow::Return(_) | Flow::Break | Flow::Continue) => Ok(Object::Null),
    }
}

/// Counts a value and everything in it. `None` when that is too much or nested too deeply.
fn weigh(value: &Object, depth: usize, count: usize) -> Option<usize> {
    let mut count = count + 1;
    let mut add = |item: &Object| {
        count = weigh(item, depth + 1, count)?;
        Some(())
    };
    match value {
        Object::Array(array) => array.items.borrow().iter().try_for_each(add)?,
        Object::List(items) | Object::Set(items) => items.iter().try_for_each(add)?,
        Object::Map(map) => {
            map.entries.borrow().iter().try_for_each(|(key, value)| add(key).and_then(|()| add(value)))?;
        }
        Object::Closure(closure) => closure.captured.iter().flatten().try_for_each(add)?,
        _ => {}
    }
    (count <= MAX_SIZE && depth <= MAX_NESTING).then_some(count)
}

/// Whether the parent of a node may read it as null without an error, as the left side of `?:` does.
#[derive(Clone, Copy, PartialEq)]
enum Nulls {
    Refused,
    /// An undefined variable or property is null.
    Protected,
    /// A variable that is null is an error as well.
    Strict,
}

impl Interpreter<'_> {
    pub fn charge(&mut self, steps: usize) -> Result<()> {
        self.steps += steps as u64;
        if self.steps > self.step_limit { Err(Flow::Limit) } else { Ok(()) }
    }

    /// Counts the work of going through a value.
    fn charge_for(&mut self, value: &Object) -> Result<()> {
        match value {
            Object::String(text) => self.charge(text.len() / 64),
            Object::Array(_) | Object::List(_) | Object::Set(_) | Object::Map(_) | Object::Closure(_) => {
                match weigh(value, 0, 0) {
                    Some(count) => self.charge(count / 8),
                    None => fail("collection is too large"),
                }
            }
            _ => Ok(()),
        }
    }

    /// Refuses a new collection that is too large. Without this, collections could double in size with each step.
    fn check(&mut self, value: Object) -> Result<Object> {
        self.charge_for(&value)?;
        Ok(value)
    }

    fn eval(&mut self, node: &Node) -> Result<Object> {
        self.eval_as(node, Nulls::Refused)
    }

    fn eval_as(&mut self, node: &Node, nulls: Nulls) -> Result<Object> {
        self.charge(1)?;
        if self.depth >= MAX_DEPTH {
            return fail("expression is nested too deeply");
        }
        self.depth += 1;
        let result = self.dispatch(node, nulls);
        self.depth -= 1;
        result
    }

    fn dispatch(&mut self, node: &Node, nulls: Nulls) -> Result<Object> {
        match node {
            Node::Constant(literal) => Ok(literal.to_object()),
            Node::Regex(pattern) => Ok(Object::Pattern(Arc::clone(pattern))),
            Node::Fail(message) => fail(&**message),
            // An error in a template is always an error, even left of `??`.
            Node::Template(parts) => self.template(parts).map_err(|flow| match flow {
                Flow::Error(error) => Flow::Error(Error::new(error.to_string())),
                flow => flow,
            }),
            Node::Variable(variable) => self.variable(variable, nulls),
            Node::Function { namespace, name, arguments } => {
                self.function(namespace.as_deref(), name, arguments, false)
            }
            Node::Group(node) => self.eval(node),
            Node::CallValue { callee, calls } => self.call_value(callee, calls, false),
            Node::Reference { base, members } => self.reference(base, members, nulls),
            Node::Array { items, list } => self.array(items, *list),
            Node::Set { items, linked } => self.set(items, *linked),
            Node::Map { entries, linked } => self.map(entries, *linked),
            Node::New { class, arguments } => self.new_instance(class, arguments),
            Node::Lambda(function) => self.closure(function),
            Node::Unary(operator, operand) => self.unary(*operator, operand),
            Node::Binary { first, rest } => self.binary(first, rest),
            Node::And(operands) => self.logical(operands, false),
            Node::Or(operands) => self.logical(operands, true),
            Node::Conditional { cases, otherwise } => self.conditional(cases, otherwise),
            Node::Elvis(value, otherwise) => match self.nullable(value)? {
                value if !value.is_null() && to_boolean(&value)? => Ok(value),
                _ => self.eval(otherwise),
            },
            Node::Coalesce(value, otherwise) => match self.nullable(value)? {
                Object::Null => self.eval(otherwise),
                value => Ok(value),
            },
            Node::InstanceOf { value, class, negated } => {
                let (value, class) = (self.eval(value)?, self.eval(class)?);
                Ok(Object::Bool(methods::is_instance(&value, &class) != *negated))
            }
            Node::Assign { target, operator, value } => self.assign(target, *operator, value),
            Node::Increment { target, by, postfix } => self.increment(target, *by, *postfix),
            Node::Declare { slot, lexical, value } => self.declare(*slot, *lexical, value.as_deref()),
            Node::Statements(statements) => self.statements(statements),
            Node::If { cases, otherwise } => self.if_statement(cases, otherwise.as_deref()),
            Node::While { condition, body } => self.while_loop(condition, body),
            Node::DoWhile { body, condition } => self.do_while(body, condition),
            Node::ForEach { variable, items, body } => self.for_each(variable, items, body),
            Node::For { start, condition, step, body } => {
                self.for_loop([start, condition, step].map(|node| node.as_deref()), body)
            }
            Node::Switch { value, cases, falls_through } => self.switch(value, cases, *falls_through),
            Node::Try { body, catch, finally } => {
                self.try_statement(body, catch.as_ref().map(|(v, b)| (v, &**b)), finally.as_deref())
            }
            Node::Throw(value) => {
                let value = self.eval(value)?;
                fail(value.to_limited_string()?)
            }
            Node::Return(value) => {
                let value = value.as_ref().map_or(Ok(Object::Null), |value| self.eval(value))?;
                Err(Flow::Return(value))
            }
            Node::Break => Err(Flow::Break),
            Node::Continue => Err(Flow::Continue),
        }
    }

    // Values

    /// Text with expressions in it. An expression on its own keeps its type, and digits become an `Integer`.
    fn template(&mut self, parts: &[Node]) -> Result<Object> {
        let value = match parts {
            [] => Object::Null,
            [part] => self.eval(part)?,
            parts => {
                let mut text = String::new();
                for part in parts {
                    match self.eval(part)? {
                        Object::Null => {}
                        value => text.push_str(&value.to_limited_string()?),
                    }
                    self.charge(text.len() / 64)?;
                    if text.len() > MAX_TEXT {
                        return fail("text is too long");
                    }
                }
                text.into()
            }
        };
        let index = if value.is_null() { None } else { parse_index(&value.to_limited_string()?) };
        Ok(index.map_or(value, Object::Int))
    }

    fn local(&self, slot: Option<usize>) -> Option<Object> {
        self.frame.get(slot?).cloned().flatten()
    }

    fn variable(&mut self, variable: &Variable, nulls: Nulls) -> Result<Object> {
        let value = match self.local(variable.slot) {
            Some(value) => value,
            None => match self.variables.get(&*variable.name) {
                Some(value) => value.clone(),
                None if nulls == Nulls::Protected || variable.slot.is_some() => return Ok(Object::Null),
                None => return fail(format!("variable '{}' is undefined", variable.name)),
            },
        };
        if value.is_null() && nulls == Nulls::Strict {
            return fail(format!("variable '{}' is null", variable.name));
        }
        Ok(value)
    }

    fn values(&mut self, nodes: &[Node]) -> Result<Vec<Object>> {
        nodes.iter().map(|node| self.eval(node)).collect()
    }

    fn array(&mut self, items: &[Node], list: bool) -> Result<Object> {
        let items = self.values(items)?;
        let value = if list {
            Object::list(items)
        } else {
            Object::Array(Rc::new(Array { element: element_type(&items), items: RefCell::new(items) }))
        };
        self.check(value)
    }

    fn set(&mut self, nodes: &[Node], linked: bool) -> Result<Object> {
        let mut items: Vec<Object> = Vec::with_capacity(nodes.len());
        for node in nodes {
            let item = self.eval(node)?;
            self.charge(items.len() / 16)?;
            if !contains(&items, &item) {
                items.push(item);
            }
        }
        if !linked {
            hash_order(&mut items, nodes.len(), |item| item);
        }
        self.check(Object::Set(Rc::new(items)))
    }

    fn map(&mut self, nodes: &[(Node, Node)], linked: bool) -> Result<Object> {
        let mut entries: Vec<(Object, Object)> = Vec::with_capacity(nodes.len());
        for (key, value) in nodes {
            let (key, value) = (self.eval(key)?, self.eval(value)?);
            self.charge(entries.len() / 16)?;
            match entries.iter_mut().find(|(name, _)| key.java_equals(name)) {
                Some((_, old)) => *old = value,
                None => entries.push((key, value)),
            }
        }
        if !linked {
            hash_order(&mut entries, nodes.len(), |(key, _)| key);
        }
        self.check(Object::Map(Rc::new(Map { linked, entries: RefCell::new(entries) })))
    }

    fn new_instance(&mut self, class: &Node, arguments: &[Node]) -> Result<Object> {
        let class = self.eval(class)?;
        let arguments = self.values(arguments)?;
        match methods::construct(&class.to_string(), &arguments)? {
            Some(value) => Ok(value),
            None => fail(format!("cannot create {class}")),
        }
    }

    // Operators

    /// How a null variable reads as an operand.
    fn strict(is_strict: bool) -> Nulls {
        if is_strict { Nulls::Strict } else { Nulls::Refused }
    }

    fn unary(&mut self, operator: UnaryOperator, operand: &Node) -> Result<Object> {
        let strict = matches!(operator, UnaryOperator::Not | UnaryOperator::Complement);
        let value = self.eval_as(operand, Self::strict(strict))?;
        Ok(match operator {
            UnaryOperator::Negate => arithmetic::negate(&value)?,
            UnaryOperator::Plus => arithmetic::positivize(&value)?,
            UnaryOperator::Complement => arithmetic::complement(&value)?,
            UnaryOperator::Not => arithmetic::not(&value)?,
            UnaryOperator::Empty => Object::Bool(is_empty(&value)),
            UnaryOperator::Size => Object::Int(size(&value)),
        })
    }

    fn apply(&mut self, operator: Operator, left: &Object, right: &Object) -> Result<Object> {
        self.charge_for(left)?;
        self.charge_for(right)?;
        if matches!(operator, Operator::Matches | Operator::NotMatches) && matches!(right, Object::String(_)) {
            self.charge(PATTERN_STEPS)?;
        }
        Ok(operator.apply(left, right)?)
    }

    fn binary(&mut self, first: &Node, rest: &[(Operator, Node)]) -> Result<Object> {
        let strict = rest.first().is_some_and(|(operator, _)| operator.is_strict());
        let mut value = self.eval_as(first, Self::strict(strict))?;
        for (operator, node) in rest {
            let right = self.eval_as(node, Self::strict(operator.is_strict()))?;
            value = self.apply(*operator, &value, &right)?;
        }
        Ok(value)
    }

    /// `&&` and `||` answer the last operand they looked at, not a boolean.
    fn logical(&mut self, operands: &[Node], until: bool) -> Result<Object> {
        let mut value = Object::Null;
        for operand in operands {
            value = self.eval(operand)?;
            if to_boolean(&value)? == until {
                break;
            }
        }
        Ok(value)
    }

    /// The left side of `?:`, `??` or `? :`, where something missing is null.
    fn nullable(&mut self, node: &Node) -> Result<Object> {
        match self.eval_as(node, Nulls::Protected) {
            Err(Flow::Error(error)) if error.null_operand => Ok(Object::Null),
            result => result,
        }
    }

    fn conditional(&mut self, cases: &[(Node, Node)], otherwise: &Node) -> Result<Object> {
        for (condition, value) in cases {
            let condition = self.nullable(condition)?;
            if !condition.is_null() && to_boolean(&condition)? {
                return self.eval(value);
            }
        }
        self.eval(otherwise)
    }

    // Members

    /// A chain such as `a.b[0].c()`. A chain of plain names also finds a variable called `a.b`.
    fn reference(&mut self, base: &Node, members: &[Member], nulls: Nulls) -> Result<Object> {
        let mut object = match base {
            Node::Function { namespace: Some(namespace), name, arguments } => {
                self.function(Some(namespace), name, arguments, true)?
            }
            Node::CallValue { callee, calls } => self.call_value(callee, calls, true)?,
            base => self.eval_as(base, Nulls::Protected)?,
        };
        let mut path = match base {
            Node::Variable(variable) if object.is_null() => Some(variable.name.to_string()),
            _ => None,
        };
        for (index, member) in members.iter().enumerate() {
            let last = index + 1 == members.len();
            if object.is_null() {
                let Some(name) = &mut path else {
                    // What follows a null is skipped, except for an index at the end.
                    return Ok(Object::Null);
                };
                match member {
                    Member::Property { name: MemberName::Fixed(member), safe: false } => {
                        *name = format!("{name}.{member}");
                        object = self.variables.get(&**name).cloned().unwrap_or(Object::Null);
                        continue;
                    }
                    Member::Call { method, calls } => {
                        if let Member::Property { name: MemberName::Fixed(member), .. } = &**method
                            && let Some(Object::Closure(closure)) = self.variables.get(&format!("{name}.{member}"))
                        {
                            let closure = Rc::clone(closure);
                            object = self.call_all(Object::Closure(closure), calls)?.unwrap_or(Object::Null);
                            path = None;
                            continue;
                        }
                        return Ok(Object::Null);
                    }
                    Member::Index(indexes)
                        if last && nulls != Nulls::Protected && indexes.first().is_some_and(|(_, safe)| !safe) =>
                    {
                        return fail(format!("'{name}' is undefined"));
                    }
                    _ => return Ok(Object::Null),
                }
            }
            path = None;
            object = self.member(&object, member, nulls == Nulls::Protected)?;
        }
        Ok(object)
    }

    /// `map.1` is the same as `map[1]`.
    fn member_name(&mut self, name: &MemberName) -> Result<Object> {
        match name {
            MemberName::Fixed(name) => Ok(parse_index(name).map_or_else(|| Object::string(&**name), Object::Int)),
            MemberName::Template(template) => self.eval(template),
        }
    }

    fn member(&mut self, object: &Object, member: &Member, protected: bool) -> Result<Object> {
        self.charge(1)?;
        match member {
            // Java's `isEmpty()` comes before a key of that name.
            Member::Property { name: MemberName::Fixed(name), .. }
                if &**name == "empty" && matches!(object, Object::Map(_)) =>
            {
                Ok(Object::Bool(is_empty(object)))
            }
            Member::Property { name, safe } => {
                let name = self.member_name(name)?;
                self.property(object, &name, protected || *safe)
            }
            Member::Index(indexes) => {
                let mut value = object.clone();
                for (index, safe) in indexes {
                    if value.is_null() {
                        if *safe || protected {
                            return Ok(Object::Null);
                        }
                        return fail("cannot index null");
                    }
                    let index = self.eval_as(index, if protected { Nulls::Protected } else { Nulls::Refused })?;
                    value = self.property(&value, &index, protected)?;
                }
                Ok(value)
            }
            Member::Call { method, calls } => match &**method {
                Member::Property { name, .. } => {
                    let name = self.member_name(name)?.to_string();
                    self.call_method(object, &name, calls)
                }
                index => {
                    let callee = self.member(object, index, protected)?;
                    match self.call_all(callee, calls)? {
                        Some(value) => Ok(value),
                        None => fail("not a function"),
                    }
                }
            },
        }
    }

    fn property(&mut self, object: &Object, name: &Object, optional: bool) -> Result<Object> {
        self.charge(1)?;
        match methods::property(object, name) {
            Some(value) => Ok(value),
            None if optional => Ok(Object::Null),
            None => fail(format!("property '{name}' is undefined")),
        }
    }

    // Calls

    fn call_method(&mut self, object: &Object, name: &str, calls: &[Vec<Node>]) -> Result<Object> {
        let Some((first, more)) = calls.split_first() else { return Ok(Object::Null) };
        let arguments = self.values(first)?;
        self.charge_for(object)?;
        for argument in &arguments {
            self.charge_for(argument)?;
        }
        if matches!(name, "matches" | "split" | "replaceAll" | "replaceFirst") {
            self.charge(PATTERN_STEPS)?;
        }
        let value = match methods::call(object, name, &arguments)? {
            Some(value) => value,
            None => match methods::property(object, &Object::string(name)) {
                Some(Object::Closure(closure)) => self.call_closure(&closure, arguments)?,
                // An unknown method answers null, because safe navigation is on.
                _ => return Ok(Object::Null),
            },
        };
        self.charge_for(&value)?;
        Ok(if more.is_empty() { value } else { self.call_all(value, more)?.unwrap_or(Object::Null) })
    }

    /// `callee(...)(...)`. `None` when something in between is not a function.
    fn call_all(&mut self, mut callee: Object, calls: &[Vec<Node>]) -> Result<Option<Object>> {
        for arguments in calls {
            let arguments = self.values(arguments)?;
            callee = match &callee {
                Object::Closure(closure) => self.call_closure(closure, arguments)?,
                _ => return Ok(None),
            };
        }
        Ok(Some(callee))
    }

    fn call_value(&mut self, callee: &Node, calls: &[Vec<Node>], followed: bool) -> Result<Object> {
        let callee = self.eval(callee)?;
        match self.call_all(callee, calls)? {
            Some(value) => Ok(value),
            None if followed => Ok(Object::Null),
            None => fail("not a function"),
        }
    }

    /// `name(...)` or `math:name(...)`. An unknown one is an error unless something follows it.
    fn function(
        &mut self,
        namespace: Option<&str>,
        name: &Variable,
        arguments: &[Node],
        followed: bool,
    ) -> Result<Object> {
        if let Some(namespace) = namespace.filter(|namespace| *namespace != "math") {
            return fail(format!("no such function namespace {namespace}"));
        }
        let arguments = self.values(arguments)?;
        if namespace.is_some() {
            if let Some(value) = methods::call_math(&name.name, &arguments)? {
                return Ok(value);
            }
        } else {
            let callee = self.local(name.slot).or_else(|| self.variables.get(&*name.name).cloned());
            if let Some(Object::Closure(closure)) = callee {
                return self.call_closure(&closure, arguments);
            }
        }
        if followed { Ok(Object::Null) } else { fail(format!("unsolvable function '{}'", name.name)) }
    }

    fn closure(&mut self, function: &Arc<Function>) -> Result<Object> {
        let captured: Vec<_> = function.captured.iter().map(|(outer, _)| self.local(Some(*outer))).collect();
        let closure = Closure { function: Arc::clone(function), captured, own_slot: Cell::new(None) };
        self.check(Object::Closure(Rc::new(closure)))
    }

    fn call_closure(&mut self, closure: &Rc<Closure>, arguments: Vec<Object>) -> Result<Object> {
        let function = &closure.function;
        let mut frame = vec![None; function.slots];
        for ((outer, inner), value) in function.captured.iter().zip(&closure.captured) {
            frame[*inner] = if closure.own_slot.get() == Some(*outer) {
                Some(Object::Closure(Rc::clone(closure)))
            } else {
                value.clone()
            };
        }
        let mut arguments = arguments.into_iter();
        for parameter in &function.parameters {
            frame[*parameter] = Some(arguments.next().unwrap_or(Object::Null));
        }
        let outer = std::mem::replace(&mut self.frame, frame);
        let result = self.eval(&function.body);
        self.frame = outer;
        match result {
            Err(Flow::Return(value)) => Ok(value),
            result => result,
        }
    }

    // Assignments

    fn store(&mut self, variable: &Variable, value: Object) {
        match variable.slot {
            Some(slot) => self.store_local(slot, value),
            None => drop(self.variables.insert(variable.name.to_string(), value)),
        }
    }

    fn store_local(&mut self, slot: usize, value: Object) {
        if let Object::Closure(closure) = &value
            && closure.own_slot.get().is_none()
            && closure.function.captured.iter().any(|(outer, _)| *outer == slot)
        {
            closure.own_slot.set(Some(slot));
        }
        if let Some(place) = self.frame.get_mut(slot) {
            *place = Some(value);
        }
    }

    fn declare(&mut self, slot: usize, lexical: bool, value: Option<&Node>) -> Result<Object> {
        let value = match value {
            Some(value) => self.assigned_value(value)?,
            None => match self.local(Some(slot)) {
                Some(value) if !lexical => return Ok(value),
                _ => Object::Null,
            },
        };
        self.store_local(slot, value.clone());
        Ok(value)
    }

    /// The right side of an assignment. An undefined variable is null there.
    fn assigned_value(&mut self, node: &Node) -> Result<Object> {
        let nulls = if matches!(node, Node::Variable(_)) { Nulls::Protected } else { Nulls::Refused };
        self.eval_as(node, nulls)
    }

    fn assign(&mut self, target: &Node, operator: Option<Operator>, value: &Node) -> Result<Object> {
        let right = self.assigned_value(value)?;
        self.update(target, |interpreter, current| {
            let Some(operator) = operator else { return Ok((right.clone(), right)) };
            let value = interpreter.apply(operator, &current()?, &right)?;
            Ok((value.clone(), value))
        })
    }

    fn increment(&mut self, target: &Node, by: i8, postfix: bool) -> Result<Object> {
        self.update(target, |_, current| {
            let old = current()?;
            let new = arithmetic::increment(&old, by)?;
            Ok((new.clone(), if postfix { old } else { new }))
        })
    }

    /// Writes to a variable or member. `change` gets the current value, and answers the new one and the result.
    fn update(
        &mut self,
        target: &Node,
        change: impl FnOnce(&mut Self, &dyn Fn() -> Result<Object>) -> Result<(Object, Object)>,
    ) -> Result<Object> {
        match target {
            Node::Variable(variable) => {
                let old = match variable.slot {
                    Some(slot) => self.local(Some(slot)),
                    None => self.variables.get(&*variable.name).cloned(),
                };
                let (new, result) = change(self, &|| Ok(old.clone().unwrap_or(Object::Null)))?;
                self.store(variable, new);
                Ok(result)
            }
            Node::Reference { base, members } => self.update_member(base, members, change),
            _ => fail("illegal assignment form"),
        }
    }

    fn update_member(
        &mut self,
        base: &Node,
        members: &[Member],
        change: impl FnOnce(&mut Self, &dyn Fn() -> Result<Object>) -> Result<(Object, Object)>,
    ) -> Result<Object> {
        let Some((last, path)) = members.split_last() else { return fail("illegal assignment form") };
        let mut object = self.eval_as(base, Nulls::Protected)?;
        let mut name = match base {
            Node::Variable(variable) if variable.slot.is_none() && object.is_null() => Some(variable.name.to_string()),
            _ => None,
        };
        for member in path {
            if !object.is_null() {
                name = None;
                object = self.member(&object, member, false)?;
                continue;
            }
            match (&mut name, member) {
                (Some(name), Member::Property { name: MemberName::Fixed(member), safe: false }) => {
                    *name = format!("{name}.{member}");
                    object = self.variables.get(&**name).cloned().unwrap_or(Object::Null);
                }
                _ => return fail("illegal assignment form"),
            }
        }
        let property = match last {
            Member::Property { name: MemberName::Fixed(member), safe: false } if object.is_null() => {
                // `a.b = 5` without an `a` makes a variable called `a.b`.
                let Some(name) = name.map(|name| format!("{name}.{member}")) else {
                    return fail("illegal assignment form");
                };
                let variable = Variable { name: name.into(), slot: None };
                return self.update(&Node::Variable(variable), change);
            }
            Member::Property { name, .. } => self.member_name(name)?,
            Member::Index(indexes) => {
                let Some(((last, _), path)) = indexes.split_last() else { return fail("illegal assignment form") };
                for (index, _) in path {
                    let index = self.eval(index)?;
                    object = self.property(&object, &index, false)?;
                }
                self.eval(last)?
            }
            Member::Call { .. } => return fail("illegal assignment form"),
        };
        if object.is_null() {
            return fail("cannot change a property of null");
        }
        let current = || match methods::property(&object, &property) {
            Some(value) => Ok(value),
            None => fail(format!("property '{property}' is undefined")),
        };
        let (new, result) = change(self, &current)?;
        self.charge(1 + size(&object) as usize / 16)?;
        methods::set_property(&object, property, new)?;
        Ok(result)
    }

    // Statements

    fn statements(&mut self, statements: &[Node]) -> Result<Object> {
        let mut result = Object::Null;
        for statement in statements {
            result = self.eval(statement)?;
        }
        Ok(result)
    }

    fn test(&mut self, condition: &Node) -> Result<bool> {
        Ok(to_boolean(&self.eval(condition)?)?)
    }

    fn if_statement(&mut self, cases: &[(Node, Node)], otherwise: Option<&Node>) -> Result<Object> {
        for (condition, body) in cases {
            if self.test(condition)? {
                return self.eval(body);
            }
        }
        otherwise.map_or(Ok(Object::Null), |body| self.eval(body))
    }

    /// Runs the body of a loop. Answers whether the loop goes on.
    fn iterate(&mut self, body: &Node, result: &mut Object) -> Result<bool> {
        match self.eval(body) {
            Ok(value) => *result = value,
            Err(Flow::Continue) => {}
            Err(Flow::Break) => return Ok(false),
            Err(flow) => return Err(flow),
        }
        Ok(true)
    }

    fn while_loop(&mut self, condition: &Node, body: &Node) -> Result<Object> {
        let mut result = Object::Null;
        while self.test(condition)? && self.iterate(body, &mut result)? {}
        Ok(result)
    }

    fn do_while(&mut self, body: &Node, condition: &Node) -> Result<Object> {
        let mut result = Object::Null;
        while self.iterate(body, &mut result)? && self.test(condition)? {}
        Ok(result)
    }

    fn for_loop(&mut self, [start, condition, step]: [Option<&Node>; 3], body: &Node) -> Result<Object> {
        let mut result = Object::Null;
        if let Some(start) = start {
            self.eval(start)?;
        }
        loop {
            if let Some(condition) = condition
                && !self.test(condition)?
            {
                return Ok(result);
            }
            if !self.iterate(body, &mut result)? {
                return Ok(result);
            }
            if let Some(step) = step {
                self.eval(step)?;
            }
        }
    }

    fn for_each(&mut self, variable: &Variable, items: &Node, body: &Node) -> Result<Object> {
        let mut result = Object::Null;
        // Traccar's sandbox hides the iterators of ranges, lists and sets, so that loops over them do nothing.
        let items = match self.eval(items)? {
            Object::Array(array) if !matches!(array.element, ElementType::Other(_)) => array.items.borrow().clone(),
            Object::Map(map) => map.entries.borrow().iter().map(|(_, value)| value.clone()).collect(),
            _ => return Ok(result),
        };
        for item in items {
            self.store(variable, item);
            if !self.iterate(body, &mut result)? {
                break;
            }
        }
        Ok(result)
    }

    fn switch(&mut self, value: &Node, cases: &[Case], falls_through: bool) -> Result<Object> {
        let value = self.eval(value)?;
        let matches = |case: &Case| {
            let values = case.values.as_ref();
            values.is_some_and(|values| values.iter().any(|other| value.java_equals(&other.to_object())))
        };
        let found = cases.iter().position(matches).or_else(|| cases.iter().position(|case| case.values.is_none()));
        let Some(found) = found else { return fail(format!("no case in switch statement for: {value}")) };
        if !falls_through {
            return self.eval(&cases[found].body);
        }
        let mut result = value;
        for case in &cases[found..] {
            match self.eval(&case.body) {
                Err(Flow::Break) => break,
                value => result = value?,
            }
        }
        Ok(result)
    }

    fn try_statement(
        &mut self,
        body: &Node,
        catch: Option<(&Variable, &Node)>,
        finally: Option<&Node>,
    ) -> Result<Object> {
        let mut result = self.eval(body);
        if let (Err(Flow::Error(error)), Some((variable, body))) = (&result, catch) {
            self.store(variable, Object::Exception(Rc::new(error.clone())));
            result = self.eval(body);
        }
        if let Some(finally) = finally
            && !matches!(result, Err(Flow::Limit))
        {
            self.eval(finally)?;
        }
        result
    }
}

/// Digits without a leading zero, as an index. Like JEXL's, larger ones than an `Integer` wrap around.
fn parse_index(text: &str) -> Option<i32> {
    let digits = (1..=10).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    if !digits || text.len() > 1 && text.starts_with('0') {
        return None;
    }
    text.parse::<i64>().ok().map(|index| index as i32)
}

/// The type JEXL gives an array literal: the closest class that all items share.
fn element_type(items: &[Object]) -> ElementType {
    let has_null = items.iter().any(Object::is_null);
    let mut values = items.iter().filter(|item| !item.is_null());
    let Some(first) = values.next() else { return ElementType::Other("[Ljava.lang.Object;") };
    if !values.clone().all(|value| value.same_class(first)) {
        let copies = |value: &Object| {
            matches!(value, Object::Array(_) | Object::List(_) | Object::Set(_) | Object::Map(_) | Object::Date(_))
        };
        let compares = |value: &Object| {
            value.is_number()
                || matches!(value, Object::Bool(_) | Object::Char(_) | Object::String(_) | Object::Date(_))
        };
        let second = values.clone().find(|value| !value.same_class(first));
        return ElementType::Other(if items.iter().all(Object::is_number) {
            "[Ljava.lang.Number;"
        } else if first.is_number() && !second.is_some_and(Object::is_number) && values.clone().all(compares) {
            "[Ljava.lang.Comparable;"
        } else if copies(first) && values.all(copies) {
            "[Ljava.lang.Cloneable;"
        } else {
            "[Ljava.io.Serializable;"
        });
    }
    ElementType::Other(match (first, has_null) {
        (Object::Bool(_), false) => return ElementType::Bool,
        (Object::Int(_), false) => return ElementType::Int,
        (Object::Double(_), false) => return ElementType::Double,
        (Object::String(_), _) => return ElementType::String,
        (Object::Long(_), false) => "[J",
        (Object::Float(_), false) => "[F",
        (Object::Char(_), false) => "[C",
        (Object::Bool(_), true) => "[Ljava.lang.Boolean;",
        (Object::Int(_), true) => "[Ljava.lang.Integer;",
        (Object::Double(_), true) => "[Ljava.lang.Double;",
        (Object::Long(_), true) => "[Ljava.lang.Long;",
        (Object::BigInteger(_), _) => "[Ljava.math.BigInteger;",
        (Object::Decimal(_), _) => "[Ljava.math.BigDecimal;",
        (Object::Date(_), _) => "[Ljava.util.Date;",
        (Object::Map(_), _) => "[Ljava.util.HashMap;",
        (Object::Set(_), _) => "[Ljava.util.HashSet;",
        (Object::List(_), _) => "[Ljava.util.ArrayList;",
        (Object::Opaque(_), _) => "[Lorg.traccar.model.Network;",
        (Object::Array(array), _) => match array.element {
            ElementType::Bool => "[[Z",
            ElementType::Int => "[[I",
            ElementType::Double => "[[D",
            ElementType::String => "[[Ljava.lang.String;",
            ElementType::Other(_) => "[[Ljava.lang.Object;",
        },
        _ => "[Ljava.lang.Object;",
    })
}
