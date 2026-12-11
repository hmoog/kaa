//! The result every fallible function of the framework returns.

/// A result whose error is any error, boxed.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
