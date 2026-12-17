//! The masked Schnorr sigscheme: what it holds, and what it adds to a [`Spend`].

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args, state};
use kaa_devkit_argent::{Contracts, Controller, Kit, SigScheme, Spend};
use kaa_devkit_wallet::{Result, Word};
use kaspa_consensus_core::{Hash, tx::Transaction};
use secp256k1::{Keypair, Message, SECP256K1};

use crate::MaskedSignature;

/// What a masked Schnorr sigscheme holds: the commitment to the key that spends it next,
/// [`SchnorrMasked::commitment`] of that key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchnorrMasked {
    /// The commitment to the x-only public key that spends the sigscheme next.
    pub commitment: Word,
}

impl SchnorrMasked {
    /// The state that commits to the x-only public key of `keypair`.
    pub fn of_key(keypair: &Keypair) -> Self {
        Self { commitment: Self::commitment(&keypair.x_only_public_key().0.serialize()) }
    }

    /// The commitment to the x-only public key `key`: `BLAKE3(KEY || key)`, all 32 bytes, where
    /// `KEY` is this crate's one-byte key tag.
    pub fn commitment(key: &Word) -> Word {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&[KEY]);
        hasher.update(key);
        *hasher.finalize().as_bytes()
    }
}

impl Controller for SchnorrMasked {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { commitment: self.commitment }
    }

    /// Refuses a zero commitment.
    fn check(&self, _id: Hash) -> Result<()> {
        // The script holds any 32 bytes. Zero is what a wallet writes when it forgot to write
        // anything, and it is the commitment of no key anybody holds: a controller holding it never
        // signs again.
        if self.commitment == [0; 32] {
            return Err("a masked Schnorr sigscheme holds a nonzero commitment".into());
        }
        Ok(())
    }

    const ACTOR: &'static str = "kaa_examples_sigscheme_schnorr_masked::SigScheme";
    const NAME: &'static str = "masked Schnorr sigscheme";
    /// `sigscheme.ag`, the app, imports nothing. `commitment.ag` is the commitment as a function.
    const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["sigscheme.ag", "commitment.ag"],
    };
}

impl SigScheme for SchnorrMasked {
    /// Refuses a next commitment that is the one the controller holds.
    fn check_spend(spend: &Spend<Self>, _kit: &Kit<'_>) -> Result<()> {
        // The script refuses it as well: the key that signs now is revealed by this spend.
        if spend.next_state == spend.signer.state {
            return Err("the next commitment is the one the controller holds".into());
        }
        Ok(())
    }

    fn message(_spend: &Spend<Self>, m: Word) -> Result<Word> {
        Ok(m)
    }

    /// The x-only public key of `keypair` and its BIP-340 signature without auxiliary randomness:
    /// the same key and the same signing hash always give the same 64 bytes.
    fn sign(keypair: &Keypair, m: &Word) -> Result<MaskedSignature> {
        Ok(MaskedSignature {
            key: keypair.x_only_public_key().0.serialize(),
            signature: SECP256K1
                .sign_schnorr_no_aux_rand(&Message::from_digest(*m), keypair)
                .serialize(),
        })
    }

    /// The key, the signature and the next commitment.
    fn arguments(
        spend: &Spend<Self>,
        _tx: &Transaction,
        signature: &MaskedSignature,
        _m: Word,
    ) -> Result<Vec<ArgValue>> {
        Ok(args![signature.key, signature.signature, spend.next_state.commitment])
    }

    type Key = Keypair;
    /// The engine's signing hash of the controller's input, hash type "all", which the script
    /// fixes.
    type Message = Word;
    type Signature = MaskedSignature;
}

// A format that changes gets a new byte, and a byte that is retired is never used again. A script
// computes the commitment too, with the same byte: in `key_commitment` of contracts/commitment.ag,
// and written out in contracts/sigscheme.ag, this crate's own script.
/// The tag of the commitment to a key, the one tag of this crate: one byte.
const KEY: u8 = 0x01;
