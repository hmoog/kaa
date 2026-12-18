//! What a live recovery policy hands to a spend.

use kaa_devkit_argent::{Controller, Kit, LiveExt, Result};
use kaa_devkit_wallet::{Live, Policy};

use crate::{Error, RecoveryPolicy};

/// What a live recovery policy hands to a spend: itself as a [`Policy`], through either entry.
pub trait RecoveryPolicyExt {
    /// This recovery policy through its spend entry, which answers no caller that is changed: it
    /// asks its spend controller and comes back as it is. Refused if [`LiveExt::check`] refuses it.
    fn on_spend_path(&self, kit: &Kit<'_>) -> Result<Policy>;

    /// This recovery policy through its recover entry, which answers any caller: it asks its
    /// recovery controller, or its spend controller while it names no recovery controller yet, and
    /// comes back naming `next`. Refused if [`LiveExt::check`] refuses it, if [`Controller::check`]
    /// refuses `next`, and for a policy whose recover entry never opens.
    fn on_recovery_path(&self, kit: &Kit<'_>, next: &RecoveryPolicy) -> Result<Policy>;
}

impl RecoveryPolicyExt for Live<RecoveryPolicy> {
    fn on_spend_path(&self, kit: &Kit<'_>) -> Result<Policy> {
        self.check(kit)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            signature_script_after_caller_ref: self.state.signature_script_after_caller_ref(
                kit,
                RecoveryPolicy::SPEND,
                &[],
            )?,
            next_script_public_key: self.coin.utxo.script_public_key.clone(),
            changed: false,
            answers_change: false,
            asks_for: Some(self.state.spend),
            names: self.state.named(),
        })
    }

    fn on_recovery_path(&self, kit: &Kit<'_>, next: &RecoveryPolicy) -> Result<Policy> {
        self.check(kit)?;
        next.check(self.id)?;
        let recoverer = self.state.recoverer().ok_or(Error::NeverOpens)?;
        let next_script_public_key = next.script_public_key(kit)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            signature_script_after_caller_ref: self.state.signature_script_after_caller_ref(
                kit,
                RecoveryPolicy::RECOVER,
                &next.recover_arguments(),
            )?,
            changed: next_script_public_key != self.coin.utxo.script_public_key,
            next_script_public_key,
            answers_change: true,
            asks_for: Some(recoverer),
            names: next.named(),
        })
    }
}
