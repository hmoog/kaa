//! The result of a fallible function.

/// A result whose error is any error that crosses threads, boxed.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
