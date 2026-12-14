//! The recovery policy as a controller.

use std::collections::BTreeMap;

use argent_runtime::ArtifactValue;
use kaa_devkit_argent::{Contracts, Controller, Kit};
use kaa_devkit_wallet::{Coin, Policy, Result};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::RecoverableState;

/// The live output of one recovery policy: what an account names, or what another recovery policy
/// names for its recovery path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recoverable {
    /// Its covenant ID.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// What it names: the controller that spends and the one that recovers.
    pub state: RecoverableState,
}

impl Controller for Recoverable {
    type State = RecoverableState;
    const ACTOR: &'static str = "kaa_examples_policy_recovery::Policy";
    const WHAT: &'static str = "recovery policy";

    fn new(id: Hash, coin: Coin, state: RecoverableState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &RecoverableState {
        &self.state
    }

    fn artifact(state: &RecoverableState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// [`RecoverableState::check`].
    fn check_state(state: &RecoverableState, id: Hash) -> Result<()> {
        state.check(id)
    }
}

impl Recoverable {
    /// The Argent sources of the policy.
    pub const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["policy.ag"],
        contract: "Policy",
    };

    /// The signature script that takes the spend path of a recovery policy holding `state`. It
    /// holds nothing: the path asks for the spend controller among the inputs, and that controller
    /// decides.
    pub fn unlock_spend(kit: &Kit<'_>, state: &RecoverableState) -> Result<Vec<u8>> {
        kit.unlock(Self::ACTOR, state.artifact(), "spend", &[])
    }

    /// The signature script that takes the recovery path of a recovery policy holding `state` and
    /// leaves it holding `next`. It holds no secret: the path asks for the recovery controller
    /// among the inputs, and that controller decides.
    pub fn unlock_recovery(
        kit: &Kit<'_>,
        state: &RecoverableState,
        next: &RecoverableState,
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(next.spend.as_bytes().to_vec()),
            ArtifactValue::Bytes(next.recovery_id().as_bytes().to_vec()),
        ];
        kit.unlock(Self::ACTOR, state.artifact(), "recover", &args)
    }

    /// This recovery policy on its spend path: spent beside its spend controller and returned as it
    /// is. For the spend builder of kaa-core-account, which lays the policy in. The path asks that
    /// the input right before it come back as it was, so the policy says so:
    /// [`Policy::holds_input_before`].
    pub fn spend_policy(&self, kit: &Kit<'_>) -> Result<Policy> {
        self.check(kit)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: Self::unlock_spend(kit, &self.state)?,
            script: self.coin.utxo.script_public_key.clone(),
            holds_input_before: true,
            asks_for: Some(self.state.spend),
            names: self.state.named(),
        })
    }

    /// This recovery policy on its recovery path: spent beside its recovery controller, or beside
    /// its spend controller while it names no recovery controller yet, and returned naming `next`.
    /// Refused if [`RecoverableState::check`] refuses `next`, and for a policy whose recovery path
    /// never opens.
    pub fn recovery_policy(&self, kit: &Kit<'_>, next: &RecoverableState) -> Result<Policy> {
        self.check(kit)?;
        next.check(self.id)?;
        let recoverer = self
            .state
            .recoverer()
            .ok_or("the recovery path of this recovery policy never opens")?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: Self::unlock_recovery(kit, &self.state, next)?,
            script: Self::script(kit, next)?,
            holds_input_before: false,
            asks_for: Some(recoverer),
            names: next.named(),
        })
    }
}
