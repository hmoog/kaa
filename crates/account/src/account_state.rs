//! What an account output holds.

use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::{Result, Word};

/// What an account output holds: the covenant ID of its controller, and
/// nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountState {
    /// The controller. Whatever it approves, the account follows.
    pub controller: Word,
}

impl AccountState {
    pub fn naming(controller: Hash) -> Self {
        Self { controller: controller.as_bytes() }
    }

    /// Whether the state names an output. A script holds whatever 32 bytes
    /// it is given, and zero is the covenant ID of every ordinary coin. The
    /// account's script never lets an account come to name zero: naming
    /// zero next closes it.
    pub fn check(&self) -> Result<()> {
        if self.controller == [0; 32] {
            return Err("an account names a controller".into());
        }
        Ok(())
    }
}
