//! JEXL-compatible expressions for Fleet computed attributes.
//!
//! Traccar evaluates computed attributes with Apache Commons JEXL. This crate follows JEXL 3.7.1 with
//! Traccar's settings: strict, with safe navigation, and with a sandbox that opens a few Java classes.
//! Expressions never panic, and a step limit stops those that would run forever.

mod arithmetic;
mod decimal;
mod error;
mod format;
mod interpreter;
mod lexer;
mod methods;
mod object;
mod parser;
mod pattern;
mod syntax;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexMap;

pub use error::Error;
pub use object::Object;

use error::Result;
use syntax::Function;

/// Engine settings, named after `processing.computedAttributes.*`.
#[derive(Clone, Debug)]
pub struct Options {
    /// Allow `var`, `let` and `const`.
    pub local_variables: bool,
    /// Allow `for`, `while` and `do`.
    pub loops: bool,
    /// Allow `new`.
    pub new_instance: bool,
    /// How many parsed expressions to keep.
    pub cache_size: usize,
    /// Longer expressions are not kept.
    pub cache_threshold: usize,
    /// How many steps one evaluation may take. Traccar has no limit.
    pub step_limit: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            local_variables: false,
            loops: false,
            new_instance: false,
            cache_size: 128,
            cache_threshold: 1024,
            step_limit: 100_000,
        }
    }
}

/// Variables of one evaluation. Expressions can change and add variables, which goes no further.
#[derive(Clone, Debug, Default)]
pub struct Variables(IndexMap<String, Object>);

impl Variables {
    pub fn set(&mut self, name: &str, value: impl Into<Object>) {
        self.0.insert(name.to_owned(), value.into());
    }
}

/// Evaluates expressions, and keeps the parsed form of recent ones.
pub struct Engine {
    options: Options,
    cache: Mutex<Cache>,
}

#[derive(Default)]
struct Cache {
    scripts: HashMap<String, (Arc<Function>, u64)>,
    clock: u64,
}

impl Engine {
    pub fn new(options: Options) -> Self {
        Self { options, cache: Mutex::default() }
    }

    pub fn evaluate(&self, expression: &str, mut variables: Variables) -> std::result::Result<Object, Error> {
        let script = self.script(expression)?;
        interpreter::run(&script, &mut variables.0, self.options.step_limit)
    }

    fn script(&self, expression: &str) -> Result<Arc<Function>> {
        let keep = self.options.cache_size > 0 && expression.len() <= self.options.cache_threshold;
        if keep {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            cache.clock += 1;
            let clock = cache.clock;
            if let Some((script, used)) = cache.scripts.get_mut(expression) {
                *used = clock;
                return Ok(Arc::clone(script));
            }
        }
        let script = Arc::new(parser::parse(expression, &self.options)?);
        if keep {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            if cache.scripts.len() >= self.options.cache_size {
                let oldest = cache.scripts.iter().min_by_key(|(_, (_, used))| *used).map(|(source, _)| source.clone());
                oldest.map(|source| cache.scripts.remove(&source));
            }
            let clock = cache.clock;
            cache.scripts.insert(expression.to_owned(), (Arc::clone(&script), clock));
        }
        Ok(script)
    }
}

const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Engine>();
};
