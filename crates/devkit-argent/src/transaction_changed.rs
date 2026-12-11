//! The error of a transaction that is not the one that was signed.

use std::fmt::Debug;

/// The transaction being assembled is not the one whose signing hash was
/// signed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransactionChanged;

impl std::fmt::Display for TransactionChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the transaction differs from the one signed")
    }
}

impl std::error::Error for TransactionChanged {}
