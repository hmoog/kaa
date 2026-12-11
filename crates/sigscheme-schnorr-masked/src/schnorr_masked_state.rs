//! What a masked Schnorr sigscheme holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, state};
use serde::{Deserialize, Serialize};

use kaa_devkit_argent::{Result, Word};

/// What a masked Schnorr sigscheme holds: the commitment to the key that
/// spends it next, [`crate::commitment`] of that key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchnorrMaskedState {
    pub commitment: Word,
}

impl SchnorrMaskedState {
    /// The state that commits to the x-only public key `key`.
    pub fn of_key(key: &Word) -> Self {
        Self { commitment: crate::commitment(key) }
    }

    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this controller in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { commitment: self.commitment }
    }

    /// Whether the commitment is nonzero. The script holds any 32 bytes.
    /// Zero is what a wallet writes when it forgot to write anything, and
    /// it is the commitment of no key anybody holds: a controller holding
    /// it never signs again.
    pub fn check(&self) -> Result<()> {
        if self.commitment == [0; 32] {
            return Err("a masked Schnorr sigscheme holds a nonzero commitment".into());
        }
        Ok(())
    }
}
