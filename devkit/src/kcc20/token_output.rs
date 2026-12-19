//! A token output a spend creates.

use crate::kcc20::TokenState;

/// A token output to create.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenOutput {
    /// The KCC-20 state the output holds.
    pub state: TokenState,
    /// Sompi the output carries.
    pub value: u64,
}
