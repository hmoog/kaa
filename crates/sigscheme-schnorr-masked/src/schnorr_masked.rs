//! The masked Schnorr sigscheme as a controller, and what it adds to the
//! spend builder.

use std::collections::BTreeMap;

use argent_runtime::{ArgValue, ArtifactValue, args};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use kaa_account::{Coin, Result, Word};
use kaa_devkit_argent::{Controller, Kit, SigScheme, Signer, SigningHash};

use crate::{MaskedSignature, SCHNORR_MASKED, SchnorrMaskedState, Spend};

/// The live output of one masked Schnorr sigscheme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchnorrMasked {
    /// Its covenant ID: what an account or a policy names.
    pub id: Hash,
    pub coin: Coin,
    pub state: SchnorrMaskedState,
}

impl Controller for SchnorrMasked {
    type State = SchnorrMaskedState;
    const ACTOR: &'static str = SCHNORR_MASKED;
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
    /// The signature script that spends a controller holding `state` with
    /// `signature`, the key it reveals and the signature by it, and leaves
    /// it holding `next`. This is the direct form of what [`crate::Spend`]
    /// builds through the Argent runtime.
    pub fn unlock(
        kit: &Kit<'_>,
        state: &SchnorrMaskedState,
        signature: &MaskedSignature,
        next: &SchnorrMaskedState,
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(signature.key.to_vec()),
            ArtifactValue::Bytes(signature.signature.to_vec()),
            ArtifactValue::Bytes(next.commitment.to_vec()),
        ];
        kit.unlock(SCHNORR_MASKED, state.artifact(), "authorize", &args)
    }
}

impl SigScheme for SchnorrMasked {
    /// The engine's signing hash of the controller's input, hash type
    /// "all", which the script fixes.
    type Message = SigningHash;
    type Signature = MaskedSignature;
    const ENTRY: &'static str = "authorize";

    /// The next commitment is nonzero
    /// ([`crate::SchnorrMaskedState::check`]) and not the one the
    /// controller holds, which the script refuses as well: the key that
    /// signs now is revealed by this spend.
    fn check_spend(spend: &Spend, _kit: &Kit<'_>) -> Result<()> {
        spend.next.check()?;
        if spend.next == spend.signer.state {
            return Err("the next commitment is the one the controller holds".into());
        }
        Ok(())
    }

    fn message(_spend: &Spend, m: SigningHash) -> Result<SigningHash> {
        Ok(m)
    }

    /// The key, the signature and the next commitment.
    fn arguments(spend: &Spend, signature: &MaskedSignature, _m: Word) -> Result<Vec<ArgValue>> {
        Ok(args![signature.key, signature.signature, spend.next.commitment])
    }
}

impl Signer for SchnorrMasked {
    /// A secret key of secp256k1, 32 bytes.
    type Key = Word;

    fn sign(secret: &Word, m: &SigningHash) -> Result<MaskedSignature> {
        Ok(MaskedSignature::sign(secret, m)?)
    }
}
