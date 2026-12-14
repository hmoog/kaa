//! A token output a spend creates.

use serde::{Deserialize, Serialize};

use crate::kcc20::TokenState;

/// A token output to create.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenOutput {
    /// The KCC-20 state the output holds.
    pub state: TokenState,
    /// Sompi the output carries.
    pub value: u64,
}
