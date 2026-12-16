//! The Schnorr sigscheme: what it holds, and what it adds to a [`Spend`].

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args, state};
use kaa_devkit_argent::{Contracts, Controller, SigScheme, Spend};
use kaa_devkit_wallet::{Result, Word};
use kaspa_consensus_core::{Hash, tx::Transaction};
use secp256k1::{Keypair, Message, SECP256K1, XOnlyPublicKey, constants::SCHNORR_SIGNATURE_SIZE};

/// What a Schnorr sigscheme holds: the key that signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schnorr {
    /// An x-only public key, as BIP-340 and the script engine take it.
    pub key: Word,
}

impl Schnorr {
    /// The state that holds the x-only public key of `keypair`.
    pub fn of_key(keypair: &Keypair) -> Self {
        Self { key: keypair.x_only_public_key().0.serialize() }
    }
}

impl Controller for Schnorr {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { key: self.key }
    }

    /// Refuses a key that is no x-only public key of secp256k1.
    fn check(&self, _id: Hash) -> Result<()> {
        // The script holds any 32 bytes, and no signature verifies under 32 bytes that are no key:
        // a controller holding them never signs again.
        XOnlyPublicKey::from_slice(&self.key)
            .map_err(|_| "the key is not an x-only public key of secp256k1")?;
        Ok(())
    }

    const ACTOR: &'static str = "kaa_examples_sigscheme_schnorr::SigScheme";
    const NAME: &'static str = "Schnorr sigscheme";
    const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["sigscheme.ag"],
    };
}

impl SigScheme for Schnorr {
    fn message(_spend: &Spend<Self>, m: Word) -> Result<Word> {
        Ok(m)
    }

    /// A BIP-340 signature without auxiliary randomness: the same key and the same signing hash
    /// always give the same 64 bytes.
    fn sign(keypair: &Keypair, m: &Word) -> Result<[u8; SCHNORR_SIGNATURE_SIZE]> {
        Ok(SECP256K1.sign_schnorr_no_aux_rand(&Message::from_digest(*m), keypair).serialize())
    }

    /// The signature and the next key.
    fn arguments(
        spend: &Spend<Self>,
        _tx: &Transaction,
        signature: &[u8; SCHNORR_SIGNATURE_SIZE],
        _m: Word,
    ) -> Result<Vec<ArgValue>> {
        Ok(args![*signature, spend.next_state.key])
    }

    type Key = Keypair;
    /// The engine's signing hash of the controller's input, hash type "all", which the script
    /// fixes.
    type Message = Word;
    /// The 64 bytes of BIP-340, without the hash type byte, which the script appends for "all".
    type Signature = [u8; SCHNORR_SIGNATURE_SIZE];
}
