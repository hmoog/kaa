//! The one-time-signature sigscheme: what it holds, and what it adds to a [`Spend`].
//!
//! An [`Ots`] holds the public key of a one-time key and is spent by one signature of that key over
//! the whole transaction, which the script engine verifies and which names the key that signs next.
//! It is a sigscheme: it names no other controller. An account names it directly, or a policy does.

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args, state};
use kaa_devkit_argent::{Contracts, Controller, Result, SigScheme, Spend, kcc20::Transfer};
use kaa_devkit_wallet::Word;
use kaspa_consensus_core::Hash;

use crate::{Error, Signature, Signer, SigningRequest};

/// What a one-time-signature sigscheme holds: its public key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ots {
    /// The public key of the one-time key that signs next.
    pub public_key: Word,
}

impl Controller for Ots {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { public_key: self.public_key }
    }

    /// Refuses a zero public key.
    fn check(&self, _id: Hash) -> Result<()> {
        // A script holds whatever 32 bytes it is given.
        if self.public_key == [0; 32] {
            return Err(Error::ZeroPublicKey.into());
        }
        Ok(())
    }

    const ACTOR: &'static str = "kaa_examples_sigscheme_ots_contract::SigScheme";
    const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["sigscheme.ag"],
    };
}

impl SigScheme for Ots {
    /// Refuses a public key that stays in place, and a token input that is open to borrowed
    /// receive.
    fn check_spend(spend: &Spend<Self>) -> Result<()> {
        if spend.next_state.public_key == spend.signer.state.public_key {
            return Err(Error::PublicKeyUnchanged.into());
        }
        // A key that signs once cannot afford an input that anyone may replace before the
        // transaction confirms.
        Transfer::check_closed_to_borrowing(spend.account.id, &spend.transfers)
    }

    /// `m`, with the public key the sigscheme holds now and the one it holds afterwards.
    fn message(spend: &Spend<Self>, m: Word) -> Result<SigningRequest> {
        Ok(SigningRequest {
            public_key: spend.signer.state.public_key,
            next_public_key: spend.next_state.public_key,
            sighash: m,
        })
    }

    fn sign(signer: &dyn Signer, request: &SigningRequest) -> Result<Signature> {
        signer.sign(request)
    }

    /// The next public key and the signature as `OpWotsC` takes it. The script takes the signing
    /// hash from the engine and holds the public key.
    fn arguments(spend: &Spend<Self>, signature: &Signature) -> Result<Vec<ArgValue>> {
        Ok(args![spend.next_state.public_key, signature.bytes()])
    }

    type Key = dyn Signer;
    type Message = SigningRequest;
    type Signature = Signature;
}
