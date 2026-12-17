//! What a live recovery policy hands to a spend.

use kaa_devkit_argent::{Controller, Kit, Live};
use kaa_devkit_wallet::{Policy, Result};

use crate::Recoverable;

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
