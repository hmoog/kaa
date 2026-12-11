//! The budget an input runs under in a test.

/// How many script units an input may use when it is executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Budget {
    /// The budget committed in the transaction, as a node enforces it.
    Committed,
    /// No limit. Tests use this to see why a mutated script fails.
    Unlimited,
}
