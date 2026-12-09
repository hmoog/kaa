//! One transaction of an account, signed by a Schnorr controller: a
//! payment, or whatever else the controllers between the account and this
//! one let its key do.
//!
//! The builder is kaa-account's [`kaa_account::Spend`]. This file says what
//! is this controller's own: its key signs the engine's signing hash of
//! its input, and its witness carries the signature and the next key.

use argent_runtime::{ArgValue, args};
use kaa_account::{Endpoint, Kit, Result, Signer, SigningHash, Word};

use crate::{Keypair, SIGNATURE_BYTES, SchnorrController};

/// One spend of an account that a Schnorr controller signs: kaa-account's
/// builder with this controller as the endpoint. `next` holds the key the
/// controller holds afterwards. It may be the key it holds now.
pub type Spend = kaa_account::Spend<SchnorrController>;

impl Endpoint for SchnorrController {
    /// The engine's signing hash of the controller's input, hash type
    /// "all", which the script fixes.
    type Message = SigningHash;
    type Signature = [u8; SIGNATURE_BYTES];
    const ENTRY: &'static str = "authorize";

    /// The next key must be a key: [`crate::SchnorrState::check`].
    fn check_spend(spend: &Spend, _kit: &Kit<'_>) -> Result<()> {
        spend.next.check().map_err(|_| "the next key is not an x-only public key of secp256k1".into())
    }

    fn message(_spend: &Spend, m: SigningHash) -> Result<SigningHash> {
        Ok(m)
    }

    /// The signature and the next key.
    fn arguments(spend: &Spend, signature: &[u8; SIGNATURE_BYTES], _m: Word) -> Result<Vec<ArgValue>> {
        Ok(args![*signature, spend.next.key])
    }
}

impl Signer for SchnorrController {
    type Key = Keypair;

    /// A BIP-340 signature by `keypair` without auxiliary randomness: the
    /// same key and the same signing hash always give the same 64 bytes.
    /// The script appends the hash type byte itself.
    fn sign(keypair: &Keypair, m: &SigningHash) -> Result<[u8; SIGNATURE_BYTES]> {
        Ok(secp256k1::SECP256K1.sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(m.bytes()), keypair).serialize())
    }
}
