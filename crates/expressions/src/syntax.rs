// Ported from Apache Commons JEXL 3.7.1 (https://commons.apache.org/proper/commons-jexl/),
// Copyright 2001-2026 The Apache Software Foundation, Apache License 2.0. Modified: rewritten in Rust.

//! A parsed expression.

use std::rc::Rc;
use std::sync::Arc;

use crate::arithmetic::Operator;
use crate::decimal::Decimal;
use crate::object::Object;
use crate::pattern::Pattern;

/// A constant. Unlike an [`Object`] it can be shared between threads.
#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Null,
    Bool(bool),
    Int(i32),
    Long(i64),
    BigInteger(i128),
    Float(f32),
    Double(f64),
    Decimal(Decimal),
    String(Box<str>),
}

impl Literal {
    pub fn to_object(&self) -> Object {
        match self {
            Self::Null => Object::Null,
            Self::Bool(value) => Object::Bool(*value),
            Self::Int(value) => Object::Int(*value),
            Self::Long(value) => Object::Long(*value),
            Self::BigInteger(value) => Object::BigInteger(*value),
            Self::Float(value) => Object::Float(*value),
            Self::Double(value) => Object::Double(*value),
            Self::Decimal(value) => Object::Decimal(Rc::new(value.clone())),
            Self::String(value) => Object::string(&**value),
        }
    }
}

#[derive(Debug)]
pub enum Node {
    Constant(Literal),
    Regex(Arc<Pattern>),
    /// An error that JEXL finds only when it gets here.
    Fail(Box<str>),
    Template(Vec<Node>),
    Variable(Variable),
    /// `name(...)` or `namespace:name(...)`.
    Function {
        namespace: Option<Box<str>>,
        name: Variable,
        arguments: Vec<Node>,
    },
    /// `(...)`
    Group(Box<Node>),
    /// `(...)(...)(...)`
    CallValue {
        callee: Box<Node>,
        calls: Vec<Vec<Node>>,
    },
    Reference {
        base: Box<Node>,
        members: Vec<Member>,
    },
    /// An array, or a list when it ends with `...`.
    Array {
        items: Vec<Node>,
        list: bool,
    },
    /// Keeps the order of its items when it ends with `...`.
    Set {
        items: Vec<Node>,
        linked: bool,
    },
    Map {
        entries: Vec<(Node, Node)>,
        linked: bool,
    },
    New {
        class: Box<Node>,
        arguments: Vec<Node>,
    },
    Lambda(Arc<Function>),
    Unary(UnaryOperator, Box<Node>),
    /// Operators of the same precedence, applied from left to right.
    Binary {
        first: Box<Node>,
        rest: Vec<(Operator, Node)>,
    },
    And(Vec<Node>),
    Or(Vec<Node>),
    /// `a ? b : c ? d : e`
    Conditional {
        cases: Vec<(Node, Node)>,
        otherwise: Box<Node>,
    },
    /// `?:`
    Elvis(Box<Node>, Box<Node>),
    /// `??`
    Coalesce(Box<Node>, Box<Node>),
    InstanceOf {
        value: Box<Node>,
        class: Box<Node>,
        negated: bool,
    },
    Assign {
        target: Box<Node>,
        operator: Option<Operator>,
        value: Box<Node>,
    },
    /// `++` and `--`
    Increment {
        target: Box<Node>,
        by: i8,
        postfix: bool,
    },
    /// `var x`, `let x = 5`
    Declare {
        slot: usize,
        lexical: bool,
        value: Option<Box<Node>>,
    },
    Statements(Vec<Node>),
    If {
        cases: Vec<(Node, Node)>,
        otherwise: Option<Box<Node>>,
    },
    While {
        condition: Box<Node>,
        body: Box<Node>,
    },
    DoWhile {
        body: Box<Node>,
        condition: Box<Node>,
    },
    ForEach {
        variable: Variable,
        items: Box<Node>,
        body: Box<Node>,
    },
    For {
        start: Option<Box<Node>>,
        condition: Option<Box<Node>>,
        step: Option<Box<Node>>,
        body: Box<Node>,
    },
    Switch {
        value: Box<Node>,
        cases: Vec<Case>,
        falls_through: bool,
    },
    Try {
        body: Box<Node>,
        catch: Option<(Variable, Box<Node>)>,
        finally: Option<Box<Node>>,
    },
    Throw(Box<Node>),
    Return(Option<Box<Node>>),
    Break,
    Continue,
}

#[derive(Clone, Debug)]
pub struct Variable {
    pub name: Box<str>,
    /// Where a local variable is kept. The others belong to the position.
    pub slot: Option<usize>,
}

#[derive(Debug)]
pub enum Member {
    Property {
        name: MemberName,
        safe: bool,
    },
    /// `[a][b]`, with a flag for `?[`.
    Index(Vec<(Node, bool)>),
    /// `.name(...)(...)` or `[index](...)`.
    Call {
        method: Box<Member>,
        calls: Vec<Vec<Node>>,
    },
}

#[derive(Debug)]
pub enum MemberName {
    Fixed(Box<str>),
    Template(Node),
}

/// `values` is `None` for `default`.
#[derive(Debug)]
pub struct Case {
    pub values: Option<Vec<Literal>>,
    pub body: Node,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOperator {
    Negate,
    Plus,
    Complement,
    Not,
    Empty,
    Size,
}

/// A whole script, or a function in one.
#[derive(Debug)]
pub struct Function {
    pub body: Node,
    pub parameters: Vec<usize>,
    /// Outer slot, and the slot here that gets its value when the function is made.
    pub captured: Vec<(usize, usize)>,
    pub slots: usize,
}
