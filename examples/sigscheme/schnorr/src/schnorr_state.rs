//! What a Schnorr sigscheme holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, state};
use kaa_devkit_wallet::{Result, Word};
use secp256k1::Keypair;

/// What a Schnorr sigscheme holds: the key that signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchnorrState {
    /// An x-only public key, as BIP-340 and the script engine take it.
    pub key: Word,
}

impl SchnorrState {
    /// The state that holds the x-only public key of `keypair`.
    pub fn of_key(keypair: &Keypair) -> Self {
        Self { key: keypair.x_only_public_key().0.serialize() }
    }

    /// Whether the key is an x-only public key of secp256k1. The script holds any 32 bytes, and no
    /// signature verifies under 32 bytes that are no key: a controller holding them never signs
    /// again.
    pub fn check(&self) -> Result<()> {
        secp256k1::XOnlyPublicKey::from_slice(&self.key)
            .map_err(|_| "the key is not an x-only public key of secp256k1")?;
        Ok(())
    }

    /// The state as the Argent runtime takes it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { key: self.key }
    }
}
