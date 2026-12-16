//! The recovery policy: what it holds, and what it hands to a spend.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, IntoArtifactValue, state};
use kaa_core_account::Request;
use kaa_devkit_argent::{Contracts, Controller, Kit, Live};
use kaa_devkit_wallet::{Policy, Result};
use kaspa_consensus_core::Hash;

use crate::Recovery;

/// What a recovery policy holds: the two controllers it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recoverable {
    /// The covenant ID of the spend controller.
    pub spend: Hash,
    /// The recovery controller, if any.
    pub recovery: Recovery,
}

impl Recoverable {
    /// The placeholder request of a policy's signature script, which [`Policy::signature_script`]
    /// replaces with the caller's.
    const UNASKED: Request = Request::new(0, false).unwrap();

    /// The covenant ID the recovery slot holds.
    pub fn recovery_id(&self) -> Hash {
        match self.recovery {
            Recovery::Controller(id) => id,
            Recovery::NotYet => self.spend,
            // No input carries covenant ID zero, an ordinary coin included.
            Recovery::Never => Hash::default(),
        }
    }

    /// The controller that opens the recovery path: the recovery controller, or the spend
    /// controller while there is none yet, or `None` if the path never opens.
    pub fn recoverer(&self) -> Option<Hash> {
        (self.recovery != Recovery::Never).then(|| self.recovery_id())
    }

    /// The controllers the policy names: the spend controller, and the recovery controller if it is
    /// another output.
    pub fn named(&self) -> Vec<Hash> {
        match self.recovery {
            Recovery::Controller(id) => vec![self.spend, id],
            _ => vec![self.spend],
        }
    }

    /// The signature script that spends a policy holding these names through its spend entry,
    /// beside the caller that asks `request` of it.
    pub fn unlock_spend(&self, kit: &Kit<'_>, request: &Request) -> Result<Vec<u8>> {
        self.unlock(kit, "spend", request, &[])
    }

    /// The signature script that spends a policy holding these names through its recover entry,
    /// beside the caller that asks `request` of it, and leaves it holding `next`.
    pub fn unlock_recovery(
        &self,
        kit: &Kit<'_>,
        request: &Request,
        next: &Self,
    ) -> Result<Vec<u8>> {
        let names = [next.spend, next.recovery_id()].map(IntoArtifactValue::into_artifact_value);
        self.unlock(kit, "recover", request, &names)
    }
}

impl Controller for Recoverable {
    const ACTOR: &'static str = "kaa_examples_policy_recovery::Policy";
    const WHAT: &'static str = "recovery policy";
    const CONTRACTS: Contracts = Contracts {
        folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"),
        sources: &["policy.ag"],
    };

    fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { spend: self.spend, recovery: self.recovery_id() }
    }

    /// Whether the names can be the two controllers of the recovery policy with covenant ID `id`:
    /// the spend controller is nonzero, a recovery controller is nonzero and another output than
    /// the spend controller, and neither is the policy itself.
    fn check(&self, id: Hash) -> Result<()> {
        // Zero in the spend slot closes the spend path.
        if self.spend == Hash::default() {
            return Err(
                "the spend controller of a recovery policy has a nonzero covenant ID".into()
            );
        }

        // In the recovery slot, zero and the spend controller's ID have their own names.
        if let Recovery::Controller(recovery) = self.recovery {
            if recovery == Hash::default() {
                return Err(
                    "a recovery controller has a nonzero covenant ID: Recovery::Never names none"
                        .into(),
                );
            }
            if recovery == self.spend {
                return Err("the spend controller and the recovery controller are two outputs: \
                            Recovery::NotYet leaves recovery to the spend controller"
                    .into());
            }
        }

        // The policy's own ID in the spend slot closes the spend path: beside its caller the policy
        // carries the caller's request, never its own. In the recovery slot it opens the recover
        // entry to anybody: spent without its caller, it carries any request its witness gives.
        if self.named().contains(&id) {
            return Err("a recovery policy does not name itself".into());
        }
        Ok(())
    }
}

/// What a live recovery policy hands to a spend: itself as a [`Policy`], through either entry.
pub trait RecoverableExt {
    /// This recovery policy through its spend entry, which answers no caller that is changed: it
    /// asks its spend controller and comes back as it is. Refused if [`Live::check`] refuses it.
    fn spend_policy(&self, kit: &Kit<'_>) -> Result<Policy>;

    /// This recovery policy through its recover entry, which answers any caller: it asks its
    /// recovery controller, or its spend controller while it names no recovery controller yet, and
    /// comes back naming `next`. Refused if [`Live::check`] refuses it, if [`Controller::check`]
    /// refuses `next`, and for a policy whose recover entry never opens.
    fn recovery_policy(&self, kit: &Kit<'_>, next: &Recoverable) -> Result<Policy>;
}

impl RecoverableExt for Live<Recoverable> {
    fn spend_policy(&self, kit: &Kit<'_>) -> Result<Policy> {
        self.check(kit)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: self.state.unlock_spend(kit, &Recoverable::UNASKED)?,
            script: self.coin.utxo.script_public_key.clone(),
            changed: false,
            answers_change: false,
            asks_for: Some(self.state.spend),
            names: self.state.named(),
        })
    }

    fn recovery_policy(&self, kit: &Kit<'_>, next: &Recoverable) -> Result<Policy> {
        self.check(kit)?;
        next.check(self.id)?;
        let recoverer = self
            .state
            .recoverer()
            .ok_or("the recovery path of this recovery policy never opens")?;
        let script = next.script(kit)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: self.state.unlock_recovery(kit, &Recoverable::UNASKED, next)?,
            changed: script != self.coin.utxo.script_public_key,
            script,
            answers_change: true,
            asks_for: Some(recoverer),
            names: next.named(),
        })
    }
}
