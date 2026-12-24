//! Why an expression has no result.

use std::fmt;

/// A parse or evaluation error. Traccar logs it and leaves the attribute as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    message: String,
    /// Caused by a missing operand. `?:` and `??` turn that into their other side.
    pub(crate) null_operand: bool,
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), null_operand: false }
    }

    pub(crate) fn null_operand() -> Self {
        Self { message: "operand is null".to_owned(), null_operand: true }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

macro_rules! fail {
    ($($argument:tt)*) => {
        return Err($crate::error::Error::new(format!($($argument)*)))
    };
}
pub(crate) use fail;
