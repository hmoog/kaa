//! An output a spend creates after the successors.

use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey},
};
use serde::{Deserialize, Serialize};

use kaa_account::Result;

/// One output of a transaction as its creator describes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    /// Sompi.
    pub value: u64,
    pub script: ScriptPublicKey,
    /// The covenant the output belongs to, and the input that admits it.
    /// `None` for an ordinary output.
    #[serde(default)]
    pub covenant: Option<CovenantBinding>,
}

impl Output {
    /// An output that belongs to no covenant.
    pub const fn unbound(value: u64, script: ScriptPublicKey) -> Self {
        Self { value, script, covenant: None }
    }

    /// The covenant ID the output carries: zero for none.
    pub fn covenant_id(&self) -> Hash {
        self.covenant.map(|binding| binding.covenant_id).unwrap_or_default()
    }

    /// `None`, for an output that must belong to no covenant.
    pub fn unbound_binding(&self) -> Result<Option<CovenantBinding>> {
        match self.covenant {
            None => Ok(None),
            Some(_) => Err("this output cannot belong to a covenant".into()),
        }
    }
}
