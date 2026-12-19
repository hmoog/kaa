//! The result of a fallible function.

use crate::wallet::Error;

/// A result whose error is this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
