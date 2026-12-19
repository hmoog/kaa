//! What a recovery policy holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, IntoArtifactValue, state};
use kaa_core_account::CallerRef;
use kaa_core_devkit::{Controller, Policy, Result};
use kaspa_consensus_core::Hash;

use crate::{Error, Recovery, RecoveryCall};

/// What a recovery policy holds: the two controllers it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecoveryPolicy {
    /// The covenant ID of the spend controller.
    pub spend: Hash,
    /// The recovery controller, if any.
    pub recovery: Recovery,
}

impl RecoveryPolicy {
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
    /// beside the caller that `caller_ref` names.
    pub fn spend_signature_script(&self, caller_ref: &CallerRef) -> Result<Vec<u8>> {
        self.signature_script(Self::SPEND, caller_ref, &[])
    }

    /// The signature script that spends a policy holding these names through its recover entry,
    /// beside the caller that `caller_ref` names, and leaves it holding `next`.
    pub fn recovery_signature_script(
        &self,
        caller_ref: &CallerRef,
        next: &Self,
    ) -> Result<Vec<u8>> {
        self.signature_script(Self::RECOVER, caller_ref, &next.recover_arguments())
    }

    /// The arguments of the recover entry, after the caller reference, that leave the policy
    /// holding these names.
    pub(crate) fn recover_arguments(&self) -> [ArtifactValue; 2] {
        [self.spend, self.recovery_id()].map(IntoArtifactValue::into_artifact_value)
    }

    /// The entry of the spend path.
    pub(crate) const SPEND: &'static str = "spend";

    /// The entry of the recovery path.
    pub(crate) const RECOVER: &'static str = "recover";
}

impl Controller for RecoveryPolicy {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { spend: self.spend, recovery: self.recovery_id() }
    }

    /// Whether the names can be the two controllers of the recovery policy with covenant ID `id`:
    /// the spend controller is nonzero, a recovery controller is nonzero and another output than
    /// the spend controller, and neither is the policy itself.
    fn check(&self, id: Hash) -> Result<()> {
        // Zero in the spend slot closes the spend path.
        if self.spend == Hash::default() {
            return Err(Error::ZeroSpend.into());
        }

        // In the recovery slot, zero and the spend controller's ID have their own names.
        if let Recovery::Controller(recovery) = self.recovery {
            if recovery == Hash::default() {
                return Err(Error::ZeroRecovery.into());
            }
            if recovery == self.spend {
                return Err(Error::OneController.into());
            }
        }

        // The policy's own ID in the spend slot closes the spend path: beside its caller the policy
        // receives the reference to that caller, never one to itself. In the recovery slot it opens
        // the recover entry to anybody: spent without its caller, it receives any caller reference
        // its witness gives.
        if self.named().contains(&id) {
            return Err(Error::NamesItself.into());
        }
        Ok(())
    }

    const ACTOR: &'static str = "kaa_examples_policy_recovery_contract::Policy";
    const ARTIFACT: &'static str = include_str!("../generated/artifact.json");
}

impl Policy for RecoveryPolicy {
    fn entry(call: &RecoveryCall) -> &'static str {
        match call {
            RecoveryCall::Spend => Self::SPEND,
            RecoveryCall::Recover(_) => Self::RECOVER,
        }
    }

    fn arguments(&self, call: &RecoveryCall) -> Result<Vec<ArtifactValue>> {
        Ok(match call {
            RecoveryCall::Spend => vec![],
            RecoveryCall::Recover(next) => next.recover_arguments().to_vec(),
        })
    }

    fn next_state(&self, call: &RecoveryCall) -> Self {
        match call {
            RecoveryCall::Spend => *self,
            RecoveryCall::Recover(next) => *next,
        }
    }

    fn asks(&self, call: &RecoveryCall) -> Result<Hash> {
        match call {
            RecoveryCall::Spend => Ok(self.spend),
            RecoveryCall::Recover(_) => Ok(self.recoverer().ok_or(Error::NeverOpens)?),
        }
    }

    fn answers_change(call: &RecoveryCall) -> bool {
        matches!(call, RecoveryCall::Recover(_))
    }

    fn names(&self) -> Vec<Hash> {
        self.named()
    }

    type Call = RecoveryCall;
}
