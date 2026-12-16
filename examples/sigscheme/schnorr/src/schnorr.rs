//! The Schnorr sigscheme as a controller, and what it adds to the spend builder.

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args};
use kaa_core_account::Request;
use kaa_devkit_argent::{Contracts, Controller, Kit, SigScheme};
use kaa_devkit_wallet::{Coin, Result, Word};
use kaspa_consensus_core::{Hash, tx::Transaction};
use secp256k1::Keypair;

use crate::{SchnorrState, Spend};

/// The live output of one Schnorr sigscheme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schnorr {
    /// Its covenant ID: what an account or a policy names.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// What it holds: its key.
    pub state: SchnorrState,
}

impl Controller for Schnorr {
    type State = SchnorrState;
    const ACTOR: &'static str = "kaa_examples_sigscheme_schnorr::SigScheme";
    const WHAT: &'static str = "Schnorr sigscheme";

    fn new(id: Hash, coin: Coin, state: SchnorrState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &SchnorrState {
        &self.state
    }

    fn artifact(state: &SchnorrState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// [`SchnorrState::check`].
    fn check_state(state: &SchnorrState, _id: Hash) -> Result<()> {
        state.check()
    }
}

impl Schnorr {
    /// The Argent sources of the sigscheme.
    pub const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["sigscheme.ag"],
        contract: "SigScheme",
    };

    /// The length of a signature in the witness: BIP-340, without a hash type byte. The script
    /// appends the byte for "all" itself.
    pub const SIGNATURE_LEN: usize = 64;

    /// A BIP-340 signature by `keypair` over the signing hash `m`, without auxiliary randomness:
    /// the same key and the same signing hash always give the same 64 bytes. The script appends the
    /// hash type byte itself. It is the signing function a [`Spend`] takes for a key the caller
    /// holds.
    pub fn sign(keypair: &Keypair, m: &Word) -> Result<[u8; Schnorr::SIGNATURE_LEN]> {
        Ok(secp256k1::SECP256K1
            .sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), keypair)
            .serialize())
    }

    /// The signature script that spends a controller holding `state` with `signature`, beside the
    /// caller that asks `request` of it, and leaves it holding `next_key`. This is the direct form
    /// of what [`Spend`] builds through the Argent runtime.
    pub fn unlock(
        kit: &Kit<'_>,
        state: &SchnorrState,
        request: &Request,
        signature: &[u8; Schnorr::SIGNATURE_LEN],
        next_key: Word,
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(request.number.to_vec()),
            ArtifactValue::Bytes(signature.to_vec()),
            ArtifactValue::Bytes(next_key.to_vec()),
        ];
        kit.unlock(Self::ACTOR, state.artifact(), "authorize", &args)
    }
}

impl SigScheme for Schnorr {
    /// The engine's signing hash of the controller's input, hash type "all", which the script
    /// fixes.
    type Message = Word;
    type Signature = [u8; Schnorr::SIGNATURE_LEN];
    const ENTRY: &'static str = "authorize";

    /// The next key must be a key: [`crate::SchnorrState::check`].
    fn check_spend(spend: &Spend, _kit: &Kit<'_>) -> Result<()> {
        spend
            .next
            .check()
            .map_err(|_| "the next key is not an x-only public key of secp256k1".into())
    }

    fn message(_spend: &Spend, m: Word) -> Result<Word> {
        Ok(m)
    }

    /// The signature and the next key.
    fn arguments(
        spend: &Spend,
        _tx: &Transaction,
        signature: &[u8; Schnorr::SIGNATURE_LEN],
        _m: Word,
    ) -> Result<Vec<ArgValue>> {
        Ok(args![*signature, spend.next.key])
    }
}
