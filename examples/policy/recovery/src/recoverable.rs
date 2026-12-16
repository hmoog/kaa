//! The recovery policy as a controller.

use std::collections::BTreeMap;

use argent_runtime::ArtifactValue;
use kaa_core_account::Request;
use kaa_devkit_argent::{Contracts, Controller, Kit};
use kaa_devkit_wallet::{Coin, Policy, Result};
use kaspa_consensus_core::Hash;

use crate::RecoverableState;

/// The live output of one recovery policy.
#[derive(Clone, Debug, PartialEq, Eq)]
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

    /// The placeholder request of a policy's signature script, which [`Policy::signature_script`]
    /// replaces with the caller's.
    const UNASKED: Request = Request::new(0, false).unwrap();

    /// The signature script that takes the spend entry of a recovery policy holding `state`, beside
    /// the caller that asks `request` of it. The entry answers no caller that is changed.
    pub fn unlock_spend(
        kit: &Kit<'_>,
        state: &RecoverableState,
        request: &Request,
    ) -> Result<Vec<u8>> {
        let args = [ArtifactValue::Bytes(request.number.to_vec())];
        kit.unlock(Self::ACTOR, state.artifact(), "spend", &args)
    }

    /// The signature script that takes the recover entry of a recovery policy holding `state`,
    /// beside the caller that asks `request` of it, and leaves it holding `next`.
    pub fn unlock_recovery(
        kit: &Kit<'_>,
        state: &RecoverableState,
        request: &Request,
        next: &RecoverableState,
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(request.number.to_vec()),
            ArtifactValue::Bytes(next.spend.as_bytes().to_vec()),
            ArtifactValue::Bytes(next.recovery_id().as_bytes().to_vec()),
        ];
        kit.unlock(Self::ACTOR, state.artifact(), "recover", &args)
    }

    /// This recovery policy through its spend entry, which answers no caller that is changed: it
    /// asks its spend controller and comes back as it is.
    pub fn spend_policy(&self, kit: &Kit<'_>) -> Result<Policy> {
        self.check(kit)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: Self::unlock_spend(kit, &self.state, &Self::UNASKED)?,
            script: self.coin.utxo.script_public_key.clone(),
            changed: false,
            answers_change: false,
            asks_for: Some(self.state.spend),
            names: self.state.named(),
        })
    }

    /// This recovery policy through its recover entry, which answers any caller: it asks its
    /// recovery controller, or its spend controller while it names no recovery controller yet, and
    /// comes back naming `next`. Refused if [`RecoverableState::check`] refuses `next`, and for a
    /// policy whose recover entry never opens.
    pub fn recovery_policy(&self, kit: &Kit<'_>, next: &RecoverableState) -> Result<Policy> {
        self.check(kit)?;
        next.check(self.id)?;
        let recoverer = self
            .state
            .recoverer()
            .ok_or("the recovery path of this recovery policy never opens")?;
        let script = Self::script(kit, next)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: Self::unlock_recovery(kit, &self.state, &Self::UNASKED, next)?,
            changed: script != self.coin.utxo.script_public_key,
            script,
            answers_change: true,
            asks_for: Some(recoverer),
            names: next.named(),
        })
    }
}
