//! The masked Schnorr sigscheme as a controller, and what it adds to the spend builder.

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args};
use kaa_core_account::Request;
use kaa_devkit_argent::{Contracts, Controller, Kit, SigScheme};
use kaa_devkit_wallet::{Coin, Result, Word};
use kaspa_consensus_core::{Hash, tx::Transaction};

use crate::{MaskedSignature, SchnorrMaskedState, Spend};

/// The live output of one masked Schnorr sigscheme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchnorrMasked {
    /// Its covenant ID: what an account or a policy names.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// What it holds: the commitment to the key that spends it next.
    pub state: SchnorrMaskedState,
}

impl Controller for SchnorrMasked {
    type State = SchnorrMaskedState;
    const ACTOR: &'static str = "kaa_examples_sigscheme_schnorr_masked::SigScheme";
    const WHAT: &'static str = "masked Schnorr sigscheme";

    fn new(id: Hash, coin: Coin, state: SchnorrMaskedState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &SchnorrMaskedState {
        &self.state
    }

    fn artifact(state: &SchnorrMaskedState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// [`SchnorrMaskedState::check`].
    fn check_state(state: &SchnorrMaskedState, _id: Hash) -> Result<()> {
        state.check()
    }
}

impl SchnorrMasked {
    /// The Argent sources of the sigscheme. `commitment.ag` holds the commitment as a function for
    /// other crates to import. `sigscheme.ag` writes it out and imports nothing.
    pub const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["sigscheme.ag", "commitment.ag"],
        contract: "SigScheme",
    };

    /// The signature by the secret key `secret` over the signing hash `m`, with the key it reveals
    /// ([`MaskedSignature::sign`]). It is the signing function a [`crate::Spend`] takes for a key
    /// the caller holds.
    pub fn sign(secret: &Word, m: &Word) -> Result<MaskedSignature> {
        Ok(MaskedSignature::sign(secret, m)?)
    }

    /// The signature script that spends a controller holding `state` with `signature`, the key it
    /// reveals and the signature by it, beside the caller that asks `request` of it, and leaves it
    /// holding `next`. This is the direct form of what [`crate::Spend`] builds through the Argent
    /// runtime.
    pub fn unlock(
        kit: &Kit<'_>,
        state: &SchnorrMaskedState,
        request: &Request,
        signature: &MaskedSignature,
        next: &SchnorrMaskedState,
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(request.number.to_vec()),
            ArtifactValue::Bytes(signature.key.to_vec()),
            ArtifactValue::Bytes(signature.signature.to_vec()),
            ArtifactValue::Bytes(next.commitment.to_vec()),
        ];
        kit.unlock(Self::ACTOR, state.artifact(), "authorize", &args)
    }
}

impl SigScheme for SchnorrMasked {
    /// The engine's signing hash of the controller's input, hash type "all", which the script
    /// fixes.
    type Message = Word;
    type Signature = MaskedSignature;
    const ENTRY: &'static str = "authorize";

    /// The next commitment is nonzero ([`crate::SchnorrMaskedState::check`]) and not the one the
    /// controller holds, which the script refuses as well: the key that signs now is revealed by
    /// this spend.
    fn check_spend(spend: &Spend, _kit: &Kit<'_>) -> Result<()> {
        spend.next.check()?;
        if spend.next == spend.signer.state {
            return Err("the next commitment is the one the controller holds".into());
        }
        Ok(())
    }

    fn message(_spend: &Spend, m: Word) -> Result<Word> {
        Ok(m)
    }

    /// The key, the signature and the next commitment.
    fn arguments(
        spend: &Spend,
        _tx: &Transaction,
        signature: &MaskedSignature,
        _m: Word,
    ) -> Result<Vec<ArgValue>> {
        Ok(args![signature.key, signature.signature, spend.next.commitment])
    }
}
