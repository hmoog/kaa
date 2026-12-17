//! What a test asks of a live controller.

use kaa_core_account::Account;
use kaa_devkit_argent::{Controller, Kit, LiveExt};
use kaa_devkit_wallet::{Live, Result};
use kaspa_consensus_core::tx::TransactionOutput;

use crate::CoinTestExt;

/// What a test asks of a live controller: what comes back for it in a transaction built by hand,
/// and whether an account names it.
pub trait LiveTestExt<C: Controller> {
    /// The controller's successor holding `state`: its value under the script of `state`, in its
    /// lineage, admitted by input `input`.
    fn back(&self, kit: &Kit<'_>, state: &C, input: usize) -> TransactionOutput;

    /// Whether this is the live output it claims to be ([`LiveExt::check`]) and `account` names it.
    fn check_named_by(&self, kit: &Kit<'_>, account: &Live<Account>) -> Result<()>;
}

impl<C: Controller> LiveTestExt<C> for Live<C> {
    fn back(&self, kit: &Kit<'_>, state: &C, input: usize) -> TransactionOutput {
        self.coin.back(state.script_public_key(kit).unwrap(), self.id, input)
    }

    fn check_named_by(&self, kit: &Kit<'_>, account: &Live<Account>) -> Result<()> {
        self.check(kit)?;
        if account.state.controller != self.id {
            return Err("the account does not name this controller".into());
        }
        Ok(())
    }
}
