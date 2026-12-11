//! What a one-time-signature sigscheme holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, state};
use serde::{Deserialize, Serialize};

use kaa_devkit_argent::{Result, Word};

/// What a one-time-signature sigscheme holds: the guard of its key chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OtsState {
    /// `link(previous guard, next one-time public key)`
    /// ([`crate::one_time_signature::link`]). The chain's last key commits to a zero
    /// predecessor.
    pub guard: Word,
}

impl OtsState {
    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this sigscheme in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { guard: self.guard }
    }

    /// Whether the guard can be one. A script holds whatever 32 bytes it is
    /// given.
    pub fn check(&self) -> Result<()> {
        if self.guard == [0; 32] {
            return Err("a one-time-signature sigscheme needs a nonzero guard".into());
        }
        Ok(())
    }
}
