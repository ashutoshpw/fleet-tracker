// Ported from Apache Commons JEXL 3.7.1 (https://commons.apache.org/proper/commons-jexl/),
// Copyright 2001-2026 The Apache Software Foundation, Apache License 2.0. Modified: rewritten in Rust.

//! A recursive-descent parser for JEXL scripts.

use std::sync::Arc;

use crate::Options;
use crate::arithmetic::Operator;
use crate::error::{Error, Result, fail};
use crate::lexer::{Lexeme, Token, parse_float, tokenize, unescape};
use crate::pattern::Pattern;
use crate::syntax::{Case, Function, Literal, Member, MemberName, Node, UnaryOperator, Variable};

/// How deep brackets, blocks and unary operators can nest. Keeps recursion away from the end of the stack.
const MAX_DEPTH: usize = 64;
/// How often the parser may look at a token. A brace is tried as a literal and then as a block, which would
/// otherwise double the work with each level.
const MAX_WORK: usize = 200_000;
const MAX_SOURCE: usize = 1 << 20;

const KEYWORDS: [&str; 38] = [
    "throw",
    "try",
    "catch",
    "finally",
    "instanceof",
    "and",
    "or",
    "eq",
    "ne",
    "gt",
    "ge",
    "lt",
    "le",
    "not",
    "div",
    "mod",
    "if",
    "else",
    "do",
    "while",
    "for",
    "break",
    "continue",
    "function",
    "return",
    "new",
    "size",
    "empty",
    "var",
    "let",
    "const",
    "null",
    "true",
    "false",
    "switch",
    "case",
    "default",
    "import",
];

pub fn parse(source: &str, options: &Options) -> Result<Function> {
    if source.len() > MAX_SOURCE {
        fail!("expression is too long");
    }
    let lexemes = tokenize(source)?;
    let scopes = Scopes { functions: vec![Scope { blocks: vec![Vec::new()], ..Scope::default() }] };
    let mut parser = Parser {
        source,
        options,
        lexemes,
        index: 0,
        depth: 0,
        work: 0,
        loops: 0,
        newline_ends: true,
        in_template: false,
        scopes,
    };
    while parser.eat_word("import") {
        parser.dotted_name()?;
        parser.eat(";");
    }
    let mut body = parser.statements(|parser| parser.at_end())?;
    // A script that is nothing but a function runs that function.
    if let Node::Statements(statements) = &mut body
        && let [Node::Lambda(function)] = &mut statements[..]
        && let Some(function) = Arc::get_mut(function)
        && function.captured.is_empty()
    {
        return Ok(std::mem::replace(
            function,
            Function { body: Node::Break, parameters: Vec::new(), captured: Vec::new(), slots: 0 },
        ));
    }
    let slots = parser.scopes.current().slots;
    Ok(Function { body, parameters: Vec::new(), captured: Vec::new(), slots })
}

/// Names declared in one function.
#[derive(Clone, Debug, Default)]
struct Scope {
    slots: usize,
    /// `var`s and parameters. They stay known after their block.
    names: Vec<Local>,
    /// `let`s and `const`s of open blocks, and the names that any open block declared.
    blocks: Vec<Vec<Local>>,
    captured: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
struct Local {
    name: Box<str>,
    slot: usize,
    lexical: bool,
    constant: bool,
}

#[derive(Clone, Debug, Default)]
struct Scopes {
    functions: Vec<Scope>,
}

impl Scope {
    fn new_slot(&mut self) -> usize {
        self.slots += 1;
        self.slots - 1
    }

    fn declared(&self, name: &str) -> Option<&Local> {
        self.blocks.iter().rev().flatten().find(|local| &*local.name == name)
    }

    fn find(&self, name: &str) -> Option<&Local> {
        self.declared(name).or_else(|| self.names.iter().find(|local| &*local.name == name))
    }
}

impl Scopes {
    fn current(&mut self) -> &mut Scope {
        if self.functions.is_empty() {
            self.functions.push(Scope::default());
        }
        let last = self.functions.len() - 1;
        &mut self.functions[last]
    }

    fn open(&mut self) {
        self.current().blocks.push(Vec::new());
    }

    fn close(&mut self) {
        self.current().blocks.pop();
    }

    fn declare(&mut self, name: &str, lexical: bool, constant: bool) -> Result<usize> {
        let scope = self.current();
        if let Some(local) = scope.declared(name) {
            if lexical || local.lexical {
                fail!("{name}: variable is already declared");
            }
            return Ok(local.slot);
        }
        let known = scope.names.iter().find(|local| &*local.name == name).map(|local| local.slot);
        let slot = match known {
            Some(slot) if !lexical => slot,
            _ => scope.new_slot(),
        };
        let local = Local { name: name.into(), slot, lexical, constant };
        if known.is_none() && !lexical {
            scope.names.push(local.clone());
        }
        if let Some(block) = scope.blocks.last_mut() {
            block.push(local);
        }
        Ok(slot)
    }

    /// Finds a variable, taking it over from an outer function where needed.
    fn resolve(&mut self, name: &str) -> Option<Local> {
        self.resolve_in(self.functions.len().checked_sub(1)?, name)
    }

    fn resolve_in(&mut self, level: usize, name: &str) -> Option<Local> {
        if let Some(local) = self.functions[level].find(name) {
            return Some(local.clone());
        }
        let outer = self.resolve_in(level.checked_sub(1)?, name)?;
        let scope = &mut self.functions[level];
        let slot = scope.new_slot();
        scope.captured.push((outer.slot, slot));
        let local = Local { slot, ..outer };
        scope.names.push(local.clone());
        Some(local)
    }
}

struct Parser<'a> {
    source: &'a str,
    options: &'a Options,
    lexemes: Vec<Lexeme>,
    index: usize,
    depth: usize,
    work: usize,
    /// How many loops and switches are open, for `break` and `continue`.
    loops: usize,
    /// Whether a line break ends a statement.
    newline_ends: bool,
    in_template: bool,
    scopes: Scopes,
}

impl Parser<'_> {
    // Tokens

    fn peek_at(&self, ahead: usize) -> &Token {
        self.lexemes.get(self.index + ahead).map_or(&Token::End, |lexeme| &lexeme.token)
    }

    fn peek(&self) -> &Token {
        self.peek_at(0)
    }

    fn at_end(&self) -> bool {
        *self.peek() == Token::End
    }

    fn advance(&mut self) {
        self.index += 1;
        self.work += 1;
    }

    fn at(&self, symbol: &str) -> bool {
        matches!(self.peek(), Token::Symbol(other) if *other == symbol)
    }

    fn at_word(&self, word: &str) -> bool {
        matches!(self.peek(), Token::Word(other) if &**other == word)
    }

    fn eat(&mut self, symbol: &str) -> bool {
        let found = self.at(symbol);
        if found {
            self.advance();
        }
        found
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = self.at_word(word);
        if found {
            self.advance();
        }
        found
    }

    fn unexpected<T>(&self) -> Result<T> {
        let Some(lexeme) = self.lexemes.get(self.index).filter(|lexeme| lexeme.token != Token::End) else {
            fail!("parsing error: unexpected end");
        };
        fail!("parsing error in line {} near '{}'", lexeme.lines.0, &self.source[lexeme.start..lexeme.end])
    }

    fn expect(&mut self, symbol: &str) -> Result<()> {
        if self.eat(symbol) { Ok(()) } else { self.unexpected() }
    }

    fn expect_word(&mut self, word: &str) -> Result<()> {
        if self.eat_word(word) { Ok(()) } else { self.unexpected() }
    }

    /// A name that is not a keyword.
    fn identifier_at(&self, ahead: usize) -> Option<&str> {
        match self.peek_at(ahead) {
            Token::Word(word) if !KEYWORDS.contains(&&**word) && &**word != "NaN" && !is_annotation(word) => Some(word),
            _ => None,
        }
    }

    fn identifier(&mut self) -> Result<Box<str>> {
        let Some(name) = self.identifier_at(0).map(Box::from) else { return self.unexpected() };
        self.advance();
        Ok(name)
    }

    /// Runs a part of the parser one level deeper.
    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= MAX_DEPTH {
            fail!("expression is nested too deeply");
        }
        if self.work > MAX_WORK {
            fail!("expression is too complex");
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    /// Runs a part of the parser, and goes back to where it started when that fails.
    fn attempt<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let (index, depth, loops, newline_ends) = (self.index, self.depth, self.loops, self.newline_ends);
        let scopes = self.scopes.clone();
        self.work += 1 + scopes.functions.iter().map(|scope| scope.names.len()).sum::<usize>();
        let result = parse(self);
        if result.is_err() {
            (self.index, self.depth, self.loops, self.newline_ends) = (index, depth, loops, newline_ends);
            self.scopes = scopes;
        }
        result
    }

    // Statements

    fn statements(&mut self, ends: impl Fn(&Self) -> bool) -> Result<Node> {
        let mut statements = Vec::new();
        while !ends(self) {
            if self.at("#pragma") {
                self.pragma()?;
            } else if let Some(statement) = self.nested(Self::statement)? {
                statements.push(statement);
            }
        }
        Ok(Node::Statements(statements))
    }

    /// `#pragma key value`. JEXL gives a meaning to a few keys that Traccar has no use for.
    fn pragma(&mut self) -> Result<()> {
        self.expect("#pragma")?;
        self.dotted_name()?;
        if !self.eat("-") {
            self.eat("+");
        }
        match self.peek() {
            Token::Number(_) | Token::String(_) => self.advance(),
            Token::Word(word) if matches!(&**word, "true" | "false" | "null" | "NaN") => self.advance(),
            _ => drop(self.dotted_name()?),
        }
        Ok(())
    }

    fn dotted_name(&mut self) -> Result<String> {
        let mut name = self.identifier()?.into_string();
        while self.at(".")
            && let Token::Member(member) = self.peek_at(1)
        {
            name = format!("{name}.{member}");
            self.advance();
            self.advance();
        }
        Ok(name)
    }

    fn block(&mut self) -> Result<Node> {
        self.expect("{")?;
        self.scopes.open();
        let body = self.statements(|parser| parser.at("}") || parser.at_end())?;
        self.scopes.close();
        self.expect("}")?;
        Ok(body)
    }

    /// The body of `if` or a loop, or `None` for a lone semicolon. A brace always starts a block here.
    fn body(&mut self) -> Result<Option<Node>> {
        self.nested(|parser| {
            if parser.at("{") {
                return parser.block().map(Some);
            }
            if parser.at_word("let") || parser.at_word("const") {
                return parser.unexpected();
            }
            parser.statement()
        })
    }

    fn loop_body(&mut self) -> Result<Node> {
        self.loops += 1;
        let body = self.body()?;
        self.loops -= 1;
        Ok(body.unwrap_or(Node::Statements(Vec::new())))
    }

    fn condition(&mut self) -> Result<Node> {
        self.expect("(")?;
        let condition = self.expression()?;
        self.expect(")")?;
        Ok(condition)
    }

    fn statement(&mut self) -> Result<Option<Node>> {
        if self.eat(";") {
            return Ok(None);
        }
        if matches!(self.peek(), Token::Word(word) if is_annotation(word)) {
            return self.annotated().map(Some);
        }
        let word = match self.peek() {
            Token::Word(word) => word.clone(),
            _ => Box::default(),
        };
        let statement = match &*word {
            "var" | "let" | "const" => self.declaration()?,
            "if" => self.if_statement()?,
            "for" => self.for_statement()?,
            "while" => {
                self.check_loops()?;
                self.advance();
                let condition = self.condition()?;
                Node::While { condition: condition.into(), body: self.loop_body()?.into() }
            }
            "do" => {
                self.check_loops()?;
                self.advance();
                let body = self.loop_body()?;
                self.expect_word("while")?;
                Node::DoWhile { body: body.into(), condition: self.condition()?.into() }
            }
            "return" => {
                self.advance();
                Node::Return(self.result_value()?.map(Box::new))
            }
            "throw" => {
                self.advance();
                match self.result_value()? {
                    Some(value) => Node::Throw(value.into()),
                    None => fail!("throw needs a value"),
                }
            }
            "break" | "continue" => {
                if self.loops == 0 {
                    return self.unexpected();
                }
                self.advance();
                if &*word == "break" { Node::Break } else { Node::Continue }
            }
            "try" => self.try_statement()?,
            "switch" => self.switch(true)?,
            "function" if self.identifier_at(1).is_some() => self.function_statement()?,
            _ if self.at("{") => match self.attempt(Self::expression_statement) {
                Ok(statement) => statement,
                Err(error) => self.block().map_err(|_| error)?,
            },
            _ => self.expression_statement()?,
        };
        Ok(Some(statement))
    }

    /// `@name(arguments) statement`. Traccar gives annotations no meaning, so only the statement counts.
    fn annotated(&mut self) -> Result<Node> {
        self.advance();
        let mut statements = if self.eat("(") { self.arguments()? } else { Vec::new() };
        statements.extend(self.nested(Self::statement)?);
        Ok(Node::Statements(statements))
    }

    /// Whether an expression can start here.
    fn at_expression(&self) -> bool {
        match self.peek() {
            Token::Word(word) => {
                matches!(&**word, "not" | "size" | "empty" | "null" | "true" | "false" | "NaN" | "new" | "function")
                    || self.identifier_at(0).is_some()
            }
            Token::Symbol(symbol) => matches!(*symbol, "-" | "+" | "~" | "!" | "--" | "++" | "(" | "[" | "{" | "."),
            Token::End | Token::Member(_) => false,
            _ => true,
        }
    }

    fn expression_statement(&mut self) -> Result<Node> {
        let expression = self.expression()?;
        if self.at_expression() {
            let previous = self.lexemes[self.index - 1].lines.1;
            let same_line = self.lexemes[self.index].lines.0 == previous;
            if same_line || !self.newline_ends {
                fail!("ambiguous statement, missing ';' between expressions");
            }
        }
        self.eat(";");
        Ok(expression)
    }

    /// What `return` or `throw` hands over. It may start on the next line, but not be followed by another one.
    fn result_value(&mut self) -> Result<Option<Node>> {
        if !self.at_expression() && !self.at_word("switch") {
            return Ok(None);
        }
        let before = std::mem::replace(&mut self.newline_ends, false);
        let value = self.expression_statement()?;
        self.newline_ends = before;
        Ok(Some(value))
    }

    fn check_loops(&self) -> Result<()> {
        if !self.options.loops {
            fail!("loops are not allowed");
        }
        Ok(())
    }

    fn declaration(&mut self) -> Result<Node> {
        let constant = self.at_word("const");
        let lexical = constant || self.at_word("let");
        self.advance();
        let mut declarations = Vec::new();
        loop {
            let slot = self.declare(lexical, constant)?;
            if constant && !self.at("=") {
                return self.unexpected();
            }
            let value = if self.eat("=") { Some(self.expression()?.into()) } else { None };
            declarations.push(Node::Declare { slot, lexical, value });
            if !self.eat(",") {
                break;
            }
        }
        Ok(Node::Statements(declarations))
    }

    fn declare(&mut self, lexical: bool, constant: bool) -> Result<usize> {
        let name = self.identifier()?;
        if !self.options.local_variables {
            fail!("local variables are not allowed");
        }
        self.scopes.declare(&name, lexical, constant)
    }

    /// JEXL keeps conditions and bodies in one list. A lone semicolon as a body is missing there, which shifts
    /// what follows: `if (a) ; else b` runs `b` when `a` is true.
    fn if_statement(&mut self) -> Result<Node> {
        let mut parts = Vec::new();
        loop {
            self.expect_word("if")?;
            parts.push(self.condition()?);
            parts.extend(self.body()?);
            if !self.eat_word("else") {
                break;
            }
            if !self.at_word("if") {
                parts.extend(self.body()?);
                break;
            }
        }
        let otherwise = if parts.len() % 2 == 1 { parts.pop().map(Box::new) } else { None };
        let mut parts = parts.into_iter();
        let mut cases = Vec::new();
        while let (Some(condition), Some(body)) = (parts.next(), parts.next()) {
            cases.push((condition, body));
        }
        Ok(Node::If { cases, otherwise })
    }

    /// `var x`, `let x`, `const x` or the name of a known variable.
    fn inline_variable(&mut self) -> Result<Variable> {
        let constant = self.at_word("const");
        let lexical = constant || self.at_word("let");
        if lexical || self.at_word("var") {
            self.advance();
            let name = self.identifier_at(0).map(Box::from).unwrap_or_default();
            let slot = self.declare(lexical, constant)?;
            return Ok(Variable { name, slot: Some(slot) });
        }
        let name = self.identifier()?;
        Ok(self.variable(name))
    }

    fn for_statement(&mut self) -> Result<Node> {
        self.check_loops()?;
        self.advance();
        self.expect("(")?;
        self.scopes.open();
        let declares = ["var", "let", "const"].iter().any(|word| self.at_word(word));
        let name = declares as usize;
        let each = self.identifier_at(name).is_some() && *self.peek_at(name + 1) == Token::Symbol(":");
        let statement = if each {
            let variable = self.inline_variable()?;
            self.expect(":")?;
            let items = self.expression()?.into();
            self.expect(")")?;
            Node::ForEach { variable, items, body: self.loop_body()?.into() }
        } else {
            let start = if self.at(";") {
                None
            } else if declares {
                Some(self.declaration()?.into())
            } else {
                Some(self.expression()?.into())
            };
            self.expect(";")?;
            let condition = if self.at(";") { None } else { Some(self.expression()?.into()) };
            self.expect(";")?;
            let step = if self.at(")") { None } else { Some(self.expression()?.into()) };
            self.expect(")")?;
            if self.at(";") {
                fail!("loop has no body");
            }
            Node::For { start, condition, step, body: self.loop_body()?.into() }
        };
        self.scopes.close();
        Ok(statement)
    }

    fn try_statement(&mut self) -> Result<Node> {
        self.expect_word("try")?;
        if self.at("(") {
            fail!("try with resources is not supported");
        }
        let body = self.block()?.into();
        let mut catch = None;
        if self.eat_word("catch") {
            self.scopes.open();
            self.expect("(")?;
            let variable = self.inline_variable()?;
            self.expect(")")?;
            catch = Some((variable, self.block()?.into()));
            self.scopes.close();
        }
        let finally = if self.eat_word("finally") { Some(self.block()?.into()) } else { None };
        Ok(Node::Try { body, catch, finally })
    }

    fn switch(&mut self, statement: bool) -> Result<Node> {
        self.expect_word("switch")?;
        let value = self.condition()?.into();
        self.expect("{")?;
        let mut cases: Vec<Case> = Vec::new();
        let mut arrows = None;
        while !self.eat("}") {
            let mut values = None;
            if !self.eat_word("default") {
                self.expect_word("case")?;
                let list = values.get_or_insert_with(Vec::new);
                loop {
                    list.push(self.constant()?);
                    if !self.eat(",") {
                        break;
                    }
                }
            }
            let arrow = self.at("->");
            if arrows.is_some_and(|arrows| arrows != arrow) || !arrow && !statement {
                return self.unexpected();
            }
            arrows = Some(arrow);
            self.expect(if arrow { "->" } else { ":" })?;
            let known = cases.iter().filter_map(|case| case.values.as_ref()).flatten();
            if known.into_iter().any(|known| values.iter().flatten().any(|value| value == known)) {
                fail!("duplicate case");
            }
            let body = if arrow { self.case_result()? } else { self.case_statements()? };
            cases.push(Case { values, body });
        }
        Ok(Node::Switch { value, cases, falls_through: arrows == Some(false) })
    }

    fn case_result(&mut self) -> Result<Node> {
        let loops = std::mem::replace(&mut self.loops, 0);
        let body = self.function_body()?;
        self.loops = loops;
        self.eat(";");
        Ok(body)
    }

    fn case_statements(&mut self) -> Result<Node> {
        self.loops += 1;
        let ends =
            |parser: &Self| parser.at("}") || parser.at_word("case") || parser.at_word("default") || parser.at_end();
        let body = if self.at("{") { self.block()? } else { self.statements(ends)? };
        self.loops -= 1;
        Ok(body)
    }

    fn constant(&mut self) -> Result<Literal> {
        let negative = self.at("-");
        if negative || self.at("+") {
            self.advance();
            let Token::Number(number) = self.peek().clone() else { return self.unexpected() };
            self.advance();
            return Ok(match number {
                Literal::Int(value) if negative => Literal::Int(-value),
                Literal::Long(value) if negative => Literal::Long(-value),
                Literal::BigInteger(value) if negative => Literal::BigInteger(-value),
                Literal::Float(value) if negative => Literal::Float(-value),
                Literal::Double(value) if negative => Literal::Double(-value),
                Literal::Decimal(value) if negative => Literal::Decimal(value.negate()),
                other => other,
            });
        }
        let literal = match self.peek() {
            Token::Number(number) => number.clone(),
            Token::String(text) => Literal::String(text.clone()),
            Token::Word(word) => match &**word {
                "true" => Literal::Bool(true),
                "false" => Literal::Bool(false),
                "null" => Literal::Null,
                "NaN" => Literal::Double(f64::NAN),
                _ => return self.unexpected(),
            },
            _ => return self.unexpected(),
        };
        self.advance();
        Ok(literal)
    }

    // Functions

    fn function_statement(&mut self) -> Result<Node> {
        self.expect_word("function")?;
        let name = self.identifier()?;
        let slot = self.scopes.declare(&name, false, false)?;
        let function = self.function(true, false)?;
        Ok(Node::Declare { slot, lexical: false, value: Some(Node::Lambda(function.into()).into()) })
    }

    /// Whether `(a, var b) ->`, `a ->` or `function (` starts here.
    fn at_lambda(&self) -> bool {
        let arrow = |ahead| matches!(self.peek_at(ahead), Token::Symbol("->" | "=>"));
        if self.at_word("function") || self.identifier_at(0).is_some() && arrow(1) {
            return true;
        }
        if !self.at("(") {
            return false;
        }
        let mut ahead = 1;
        if *self.peek_at(ahead) != Token::Symbol(")") {
            loop {
                if matches!(self.peek_at(ahead), Token::Word(word) if matches!(&**word, "var" | "let" | "const")) {
                    ahead += 1;
                }
                if self.identifier_at(ahead).is_none() {
                    return false;
                }
                ahead += 1;
                if *self.peek_at(ahead) != Token::Symbol(",") {
                    break;
                }
                ahead += 1;
            }
        }
        *self.peek_at(ahead) == Token::Symbol(")") && arrow(ahead + 1)
    }

    fn lambda(&mut self) -> Result<Node> {
        if self.at_word("function") {
            self.advance();
            if self.identifier_at(0).is_some() {
                let name = self.identifier()?;
                let slot = self.scopes.declare(&name, false, false)?;
                let function = self.function(true, false)?;
                return Ok(Node::Declare { slot, lexical: false, value: Some(Node::Lambda(function.into()).into()) });
            }
            return Ok(Node::Lambda(self.function(true, false)?.into()));
        }
        let listed = self.at("(");
        Ok(Node::Lambda(self.function(listed, true)?.into()))
    }

    fn function(&mut self, listed: bool, arrow: bool) -> Result<Function> {
        self.scopes.functions.push(Scope::default());
        self.scopes.open();
        let mut parameters = Vec::new();
        if listed {
            self.expect("(")?;
            while !self.eat(")") {
                if !parameters.is_empty() {
                    self.expect(",")?;
                }
                let constant = self.at_word("const");
                let lexical = constant || self.at_word("let");
                if lexical || self.at_word("var") {
                    self.advance();
                }
                parameters.push(self.declare(lexical, constant)?);
            }
        } else {
            parameters.push(self.declare(false, false)?);
        }
        if arrow {
            if self.at("=>") {
                fail!("'=>' is not allowed, use '->'");
            }
            self.expect("->")?;
        }
        let loops = std::mem::replace(&mut self.loops, 0);
        let body = self.function_body()?;
        self.loops = loops;
        let scope = self.scopes.functions.pop().unwrap_or_default();
        Ok(Function { body, parameters, captured: scope.captured, slots: scope.slots })
    }

    /// A block, or an expression where the brace turns out to start a literal.
    fn function_body(&mut self) -> Result<Node> {
        self.nested(|parser| {
            if !parser.at("{") {
                return parser.expression();
            }
            match parser.attempt(Self::block) {
                Ok(block) => Ok(block),
                Err(error) => parser.expression().map_err(|_| error),
            }
        })
    }

    // Expressions

    fn expression(&mut self) -> Result<Node> {
        self.nested(|parser| {
            let target = parser.conditional()?;
            let operator = match parser.peek() {
                Token::Symbol("=") => None,
                Token::Symbol(symbol) => match assignment_operator(symbol) {
                    Some(operator) => Some(operator),
                    None => return Ok(target),
                },
                _ => return Ok(target),
            };
            parser.check_target(&target)?;
            parser.advance();
            Ok(Node::Assign { target: target.into(), operator, value: parser.expression()?.into() })
        })
    }

    /// Only variables and members can change, and only those that are not `const`. JEXL looks at the end of
    /// the target only: `1 + x = 5` parses, and fails when it runs.
    fn check_target(&mut self, target: &Node) -> Result<()> {
        self.check_side_effects()?;
        if let Node::Variable(variable) = target
            && self.scopes.resolve(&variable.name).is_some_and(|local| local.constant)
        {
            fail!("cannot assign to constant '{}'", variable.name);
        }
        if ends_with_target(target) { Ok(()) } else { fail!("assignment error") }
    }

    /// JEXL parses an expression in a template without these, unless the script has local variables.
    fn check_side_effects(&self) -> Result<()> {
        if self.in_template && self.scopes.functions.iter().all(|scope| scope.names.is_empty() && scope.slots == 0) {
            fail!("an expression in a template cannot change anything");
        }
        Ok(())
    }

    fn conditional(&mut self) -> Result<Node> {
        let mut cases = Vec::new();
        loop {
            let condition = self.or()?;
            let last = if self.eat("?") {
                let value = self.expression()?;
                self.expect(":")?;
                cases.push((condition, value));
                continue;
            } else if self.eat("?:") {
                Node::Elvis(condition.into(), self.expression()?.into())
            } else if self.eat("??") {
                Node::Coalesce(condition.into(), self.expression()?.into())
            } else if !cases.is_empty()
                && matches!(self.peek(), Token::Symbol(s) if *s == "=" || assignment_operator(s).is_some())
            {
                // The last branch is a whole expression, so it can be an assignment.
                let symbol = match self.peek() {
                    Token::Symbol(symbol) => *symbol,
                    _ => "=",
                };
                self.check_target(&condition)?;
                self.advance();
                let operator = assignment_operator(symbol);
                Node::Assign { target: condition.into(), operator, value: self.expression()?.into() }
            } else {
                condition
            };
            return Ok(if cases.is_empty() { last } else { Node::Conditional { cases, otherwise: last.into() } });
        }
    }

    fn or(&mut self) -> Result<Node> {
        let mut operands = vec![self.and()?];
        while self.eat("||") || self.eat_word("or") {
            operands.push(self.and()?);
        }
        Ok(if operands.len() == 1 { operands.remove(0) } else { Node::Or(operands) })
    }

    fn and(&mut self) -> Result<Node> {
        let mut operands = vec![self.bitwise_or()?];
        while self.eat("&&") || self.eat_word("and") {
            operands.push(self.bitwise_or()?);
        }
        Ok(if operands.len() == 1 { operands.remove(0) } else { Node::And(operands) })
    }

    /// Operators of one precedence. With `once` there can be only one of them.
    fn binary(
        &mut self,
        next: fn(&mut Self) -> Result<Node>,
        operator: fn(&str) -> Option<Operator>,
        once: bool,
    ) -> Result<Node> {
        let first = next(self)?;
        let mut rest = Vec::new();
        while let Some(operator) = match self.peek() {
            Token::Symbol(symbol) => operator(symbol),
            Token::Word(word) => operator(word),
            _ => None,
        } {
            self.advance();
            rest.push((operator, next(self)?));
            if once {
                break;
            }
        }
        Ok(if rest.is_empty() { first } else { Node::Binary { first: first.into(), rest } })
    }

    fn bitwise_or(&mut self) -> Result<Node> {
        self.binary(Self::bitwise_xor, |symbol| (symbol == "|").then_some(Operator::Or), false)
    }

    fn bitwise_xor(&mut self) -> Result<Node> {
        self.binary(Self::bitwise_and, |symbol| (symbol == "^").then_some(Operator::Xor), false)
    }

    fn bitwise_and(&mut self) -> Result<Node> {
        self.binary(Self::equality, |symbol| (symbol == "&").then_some(Operator::And), false)
    }

    fn equality(&mut self) -> Result<Node> {
        let operator = |symbol: &str| {
            Some(match symbol {
                "==" | "eq" => Operator::Equal,
                "!=" | "ne" => Operator::NotEqual,
                "===" => Operator::StrictEqual,
                "!==" => Operator::StrictNotEqual,
                ".." => Operator::Range,
                _ => return None,
            })
        };
        self.binary(Self::relational, operator, true)
    }

    fn relational(&mut self) -> Result<Node> {
        let operator = |symbol: &str| {
            Some(match symbol {
                "<" | "lt" => Operator::Less,
                ">" | "gt" => Operator::Greater,
                "<=" | "le" => Operator::LessOrEqual,
                ">=" | "ge" => Operator::GreaterOrEqual,
                "=~" => Operator::Matches,
                "!~" => Operator::NotMatches,
                "=^" => Operator::StartsWith,
                "!^" => Operator::NotStartsWith,
                "=$" => Operator::EndsWith,
                "!$" => Operator::NotEndsWith,
                _ => return None,
            })
        };
        let mut value = self.binary(Self::shift, operator, true)?;
        if let Node::Binary { rest, .. } = &mut value
            && let [(Operator::Matches | Operator::NotMatches, pattern)] = &mut rest[..]
            && let Node::Constant(Literal::String(source)) = pattern
        {
            *pattern = match Pattern::compile(source) {
                Ok(pattern) => Node::Regex(Arc::new(pattern)),
                Err(error) => Node::Fail(error.to_string().into()),
            };
        }
        let negated = self.at("!instanceof");
        if matches!(value, Node::Binary { ref rest, .. } if rest.iter().any(|(operator, _)| operator.is_relational()))
            || !negated && !self.at_word("instanceof")
        {
            return Ok(value);
        }
        self.advance();
        Ok(Node::InstanceOf { value: value.into(), class: self.shift()?.into(), negated })
    }

    fn shift(&mut self) -> Result<Node> {
        let operator = |symbol: &str| {
            Some(match symbol {
                "<<" => Operator::ShiftLeft,
                ">>" => Operator::ShiftRight,
                ">>>" => Operator::ShiftRightUnsigned,
                _ => return None,
            })
        };
        self.binary(Self::additive, operator, false)
    }

    fn additive(&mut self) -> Result<Node> {
        let operator = |symbol: &str| {
            Some(match symbol {
                "+" => Operator::Add,
                "-" => Operator::Subtract,
                _ => return None,
            })
        };
        self.binary(Self::multiplicative, operator, false)
    }

    fn multiplicative(&mut self) -> Result<Node> {
        let operator = |symbol: &str| {
            Some(match symbol {
                "*" => Operator::Multiply,
                "/" | "div" => Operator::Divide,
                "%" | "mod" => Operator::Modulo,
                _ => return None,
            })
        };
        self.binary(Self::unary, operator, false)
    }

    fn unary(&mut self) -> Result<Node> {
        let operator = match self.peek() {
            Token::Symbol("-") => UnaryOperator::Negate,
            Token::Symbol("+") => UnaryOperator::Plus,
            Token::Symbol("~") => UnaryOperator::Complement,
            Token::Symbol("!") => UnaryOperator::Not,
            Token::Symbol(symbol @ ("++" | "--")) => {
                let by = if *symbol == "++" { 1 } else { -1 };
                self.advance();
                let target = self.nested(Self::unary)?;
                self.check_target(&target)?;
                return Ok(Node::Increment { target: target.into(), by, postfix: false });
            }
            Token::Word(word) if &**word == "not" => UnaryOperator::Not,
            Token::Word(word) if &**word == "empty" => UnaryOperator::Empty,
            Token::Word(word) if &**word == "size" => UnaryOperator::Size,
            _ => return self.postfix(),
        };
        self.advance();
        let literal = self.index;
        let operand = self.nested(Self::unary)?;
        if operator == UnaryOperator::Negate
            && let Node::Constant(number) = &operand
            && matches!(self.lexemes[literal].token, Token::Number(_))
        {
            let lexeme = &self.lexemes[literal];
            let has_suffix = self.source[lexeme.start..lexeme.end].ends_with(['l', 'L']);
            match number {
                Literal::Long(value) if !has_suffix && *value == 1 << 31 => {
                    return Ok(Node::Constant(Literal::Int(i32::MIN)));
                }
                // JEXL turns negative fractions of any type into a `Double`.
                Literal::Float(value) if value.fract() != 0.0 => {
                    return Ok(Node::Constant(Literal::Double(-f64::from(*value))));
                }
                Literal::Decimal(value) if value.to_exact_i64().is_none() => {
                    return Ok(Node::Constant(Literal::Double(-value.to_f64())));
                }
                _ => {}
            }
        }
        Ok(Node::Unary(operator, operand.into()))
    }

    fn postfix(&mut self) -> Result<Node> {
        let target = self.value()?;
        let by = match self.peek() {
            Token::Symbol("++") => 1,
            Token::Symbol("--") => -1,
            _ => return Ok(target),
        };
        self.check_target(&target)?;
        self.advance();
        Ok(Node::Increment { target: target.into(), by, postfix: true })
    }

    /// Something with its `.members`, `[indexes]` and `(calls)`.
    fn value(&mut self) -> Result<Node> {
        let base = self.primary()?;
        let mut members = Vec::new();
        loop {
            let member = match self.peek() {
                Token::Symbol("." | "?.") => self.property()?,
                Token::Symbol("[" | "?[") => {
                    let mut indexes = Vec::new();
                    while let Token::Symbol(symbol @ ("[" | "?[")) = *self.peek() {
                        self.advance();
                        indexes.push((self.expression()?, symbol == "?["));
                        self.expect("]")?;
                    }
                    Member::Index(indexes)
                }
                _ => break,
            };
            let calls = self.calls()?;
            members.push(if calls.is_empty() { member } else { Member::Call { method: member.into(), calls } });
        }
        Ok(if members.is_empty() { base } else { Node::Reference { base: base.into(), members } })
    }

    fn property(&mut self) -> Result<Member> {
        let safe = self.at("?.");
        self.advance();
        let name = match self.peek().clone() {
            Token::Member(name) | Token::String(name) => MemberName::Fixed(name),
            Token::Template(source) => MemberName::Template(self.template(&source)?),
            _ => return self.unexpected(),
        };
        self.advance();
        Ok(Member::Property { name, safe })
    }

    fn calls(&mut self) -> Result<Vec<Vec<Node>>> {
        let mut calls = Vec::new();
        while self.eat("(") {
            calls.push(self.arguments()?);
        }
        Ok(calls)
    }

    /// Arguments after an opening bracket.
    fn arguments(&mut self) -> Result<Vec<Node>> {
        let mut arguments = Vec::new();
        while !self.eat(")") {
            if !arguments.is_empty() {
                self.expect(",")?;
            }
            arguments.push(self.expression()?);
        }
        Ok(arguments)
    }

    fn variable(&mut self, name: Box<str>) -> Variable {
        let slot = self.scopes.resolve(&name).map(|local| local.slot);
        Variable { name, slot }
    }

    fn primary(&mut self) -> Result<Node> {
        if self.at_lambda() {
            return self.nested(Self::lambda);
        }
        match self.peek().clone() {
            Token::Symbol("(") => {
                self.advance();
                let group = Node::Group(self.expression()?.into());
                self.expect(")")?;
                let calls = self.calls()?;
                Ok(if calls.is_empty() { group } else { Node::CallValue { callee: group.into(), calls } })
            }
            Token::Symbol("[") => self.array(),
            Token::Symbol("{") => self.braces(),
            // `. 5`
            Token::Symbol(".") => {
                self.advance();
                let digits = match self.peek() {
                    Token::Member(digits) if digits.bytes().all(|b| b.is_ascii_digit()) => digits.clone(),
                    _ => return self.unexpected(),
                };
                self.advance();
                Ok(Node::Constant(parse_float(&format!(".{digits}"))?))
            }
            Token::Number(_) | Token::String(_) => self.constant().map(Node::Constant),
            Token::Regex(source) => {
                self.advance();
                Ok(Node::Regex(Arc::new(Pattern::compile(&source)?)))
            }
            Token::Template(source) => {
                let template = self.template(&source)?;
                self.advance();
                Ok(template)
            }
            Token::Word(word) => match &*word {
                "null" | "true" | "false" | "NaN" => self.constant().map(Node::Constant),
                "new" => self.new_instance(),
                "switch" => self.nested(|parser| parser.switch(false)),
                _ => self.name_or_call(),
            },
            _ => self.unexpected(),
        }
    }

    fn name_or_call(&mut self) -> Result<Node> {
        let name = self.identifier()?;
        if self.at(":")
            && let Some(function) = self.identifier_at(1).map(Box::from)
            && *self.peek_at(2) == Token::Symbol("(")
        {
            // `x ? a : b(c)` with a variable `a` is a choice, not a function `b` of a namespace `a`.
            let lexemes = &self.lexemes[self.index - 1..];
            let close = lexemes[0].end == lexemes[1].start && lexemes[1].end == lexemes[2].start;
            let known = self.scopes.resolve(&name).is_some() || self.scopes.resolve(&function).is_some();
            if !known || close || &*name == "math" && lexemes[0].end == lexemes[1].start {
                for _ in 0..3 {
                    self.advance();
                }
                let arguments = self.arguments()?;
                let variable = Variable { name: function, slot: None };
                return Ok(Node::Function { namespace: Some(name), name: variable, arguments });
            }
        }
        let name = self.variable(name);
        if self.eat("(") {
            return Ok(Node::Function { namespace: None, name, arguments: self.arguments()? });
        }
        Ok(Node::Variable(name))
    }

    fn new_instance(&mut self) -> Result<Node> {
        if !self.options.new_instance {
            fail!("creating objects is not allowed");
        }
        self.check_side_effects()?;
        self.expect_word("new")?;
        if self.eat("(") {
            let mut arguments = self.arguments()?;
            if arguments.is_empty() {
                return self.unexpected();
            }
            let class = arguments.remove(0).into();
            return Ok(Node::New { class, arguments });
        }
        let class = Node::Constant(Literal::String(self.dotted_name()?.into())).into();
        self.expect("(")?;
        Ok(Node::New { class, arguments: self.arguments()? })
    }

    fn array(&mut self) -> Result<Node> {
        self.expect("[")?;
        if self.at(",") && *self.peek_at(1) == Token::Symbol("...") {
            self.advance();
        }
        let (items, list) = self.items(Vec::new(), "]")?;
        Ok(Node::Array { items, list })
    }

    /// Items up to the closing bracket. Tells whether `...` was the last one.
    fn items(&mut self, mut items: Vec<Node>, close: &str) -> Result<(Vec<Node>, bool)> {
        loop {
            if self.eat("...") {
                self.expect(close)?;
                return Ok((items, true));
            }
            if self.eat(close) {
                return Ok((items, false));
            }
            items.push(self.expression()?);
            if !self.at(close) {
                self.expect(",")?;
            }
        }
    }

    /// A map or a set.
    fn braces(&mut self) -> Result<Node> {
        self.expect("{")?;
        if self.eat(":") {
            self.expect("}")?;
            return Ok(Node::Map { entries: Vec::new(), linked: false });
        }
        if self.eat("}") {
            return Ok(Node::Set { items: Vec::new(), linked: false });
        }
        let first = self.map_key()?;
        if !self.at(":") {
            if !self.at("}") {
                self.expect(",")?;
            }
            let (items, linked) = self.items(vec![first], "}")?;
            return Ok(Node::Set { items, linked });
        }
        let mut entries = Vec::new();
        let mut key = first;
        loop {
            self.expect(":")?;
            entries.push((key, self.expression()?));
            if self.eat(",") && self.eat("...") {
                self.expect("}")?;
                return Ok(Node::Map { entries, linked: true });
            }
            if self.eat("}") {
                return Ok(Node::Map { entries, linked: false });
            }
            key = self.map_key()?;
        }
    }

    fn map_key(&mut self) -> Result<Node> {
        if self.identifier_at(0).is_some() && *self.peek_at(1) == Token::Symbol(":") {
            let name = self.identifier()?;
            return Ok(Node::Variable(self.variable(name)));
        }
        self.expression()
    }

    /// Text with `${expressions}` in it.
    fn template(&mut self, source: &str) -> Result<Node> {
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut rest = source;
        while let Some(c) = rest.chars().next() {
            if let Some(expression) = rest.strip_prefix("${").or_else(|| rest.strip_prefix("#{")) {
                let end = expression_end(expression)?;
                if !text.is_empty() {
                    let part = unescape(&std::mem::take(&mut text), '`');
                    parts.push(Node::Constant(Literal::String(part.into())));
                }
                if !expression[..end].trim().is_empty() {
                    parts.push(self.nested(|parser| parser.embedded(&expression[..end]))?);
                }
                rest = &expression[end + 1..];
                continue;
            }
            // An escaped dollar sign is plain text.
            let length = match rest.strip_prefix('\\').and_then(|rest| rest.chars().next()) {
                Some('$') => {
                    rest = &rest[1..];
                    1
                }
                Some(escaped) => 1 + escaped.len_utf8(),
                None => c.len_utf8(),
            };
            text.push_str(&rest[..length]);
            rest = &rest[length..];
        }
        if !text.is_empty() {
            parts.push(Node::Constant(Literal::String(unescape(&text, '`').into())));
        }
        Ok(Node::Template(parts))
    }

    /// Parses the expression of a template among the same variables.
    fn embedded(&mut self, source: &str) -> Result<Node> {
        let lexemes = tokenize(source)?;
        let outer = std::mem::replace(&mut self.lexemes, lexemes);
        let index = std::mem::replace(&mut self.index, 0);
        let in_template = std::mem::replace(&mut self.in_template, true);
        let result = self.expression().and_then(|node| if self.at_end() { Ok(node) } else { self.template_error() });
        self.lexemes = outer;
        self.index = index;
        self.in_template = in_template;
        result
    }

    fn template_error<T>(&self) -> Result<T> {
        Err(Error::new("parsing error in a template expression"))
    }
}

fn ends_with_target(node: &Node) -> bool {
    let last = |nodes: &[Node]| nodes.last().is_some_and(ends_with_target);
    let last_call = |calls: &[Vec<Node>]| calls.last().is_some_and(|arguments| last(arguments));
    match node {
        Node::Variable(_) => true,
        Node::Group(node) | Node::Unary(_, node) | Node::Increment { target: node, .. } => ends_with_target(node),
        Node::Reference { members, .. } => match members.last() {
            Some(Member::Call { calls, .. }) => last_call(calls),
            _ => true,
        },
        Node::Function { arguments: nodes, .. }
        | Node::Array { items: nodes, .. }
        | Node::Set { items: nodes, .. }
        | Node::And(nodes)
        | Node::Or(nodes) => last(nodes),
        Node::CallValue { calls, .. } => last_call(calls),
        Node::Map { entries, .. } => entries.last().is_some_and(|(_, value)| ends_with_target(value)),
        Node::Binary { rest, .. } => rest.last().is_some_and(|(_, node)| ends_with_target(node)),
        Node::InstanceOf { class, .. } => ends_with_target(class),
        _ => false,
    }
}

fn is_annotation(word: &str) -> bool {
    word.strip_prefix('@').is_some_and(|name| !name.is_empty() && !name.contains('@'))
}

/// Index of the brace that ends an expression in a template.
fn expression_end(text: &str) -> Result<usize> {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    for (index, c) in text.char_indices() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '{') => depth += 1,
            (None, '}') if depth == 0 => return Ok(index),
            (None, '}') => depth -= 1,
            _ => {}
        }
    }
    fail!("template expression does not end")
}

fn assignment_operator(symbol: &str) -> Option<Operator> {
    Some(match symbol {
        "+=" => Operator::Add,
        "-=" => Operator::Subtract,
        "*=" => Operator::Multiply,
        "/=" => Operator::Divide,
        "%=" => Operator::Modulo,
        "&=" => Operator::And,
        "|=" => Operator::Or,
        "^=" => Operator::Xor,
        "<<=" => Operator::ShiftLeft,
        ">>=" => Operator::ShiftRight,
        ">>>=" => Operator::ShiftRightUnsigned,
        _ => return None,
    })
}
