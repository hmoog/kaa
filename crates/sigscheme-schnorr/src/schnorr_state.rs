//! What a Schnorr sigscheme holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, state};
use kaa_devkit_argent::{Result, Word};
use serde::{Deserialize, Serialize};

use crate::Keypair;

/// What a Schnorr sigscheme holds: the key that signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchnorrState {
    /// An x-only public key, as BIP-340 and the script engine take it.
    /// The script holds whatever 32 bytes it is given: 32 bytes that are
    /// no key on the curve are installed like a key, and nothing signs
    /// for them. This crate refuses them ([`SchnorrState::check`]).
    pub key: Word,
}

impl SchnorrState {
    /// The state that holds the x-only public key of `keypair`.
    pub fn of_key(keypair: &Keypair) -> Self {
        Self { key: keypair.x_only_public_key().0.serialize() }
    }

    /// Whether the key is an x-only public key of secp256k1. The script
    /// holds any 32 bytes, and no signature verifies under 32 bytes that
    /// are no key: a controller holding them never signs again.
    pub fn check(&self) -> Result<()> {
        secp256k1::XOnlyPublicKey::from_slice(&self.key)
            .map_err(|_| "the key is not an x-only public key of secp256k1")?;
        Ok(())
    }

    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this controller in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { key: self.key }
    }
}
