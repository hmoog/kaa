//! One output of a controller.

use kaa_devkit_wallet::{AccountCoin, Coin, Result};
use kaspa_consensus_core::{Hash, tx::Transaction};

use crate::{Controller, Kit};

/// One output of a controller: its covenant ID, its coin and what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Live<C: Controller> {
    /// Its covenant ID: what an account, or a policy, names.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// What it holds.
    pub state: C,
}

impl<C: Controller> Live<C> {
    /// Whether this is the live output it claims to be: it carries its covenant ID and holds its
    /// script with its state.
    pub fn check(&self, kit: &Kit<'_>) -> Result<()> {
        self.coin.check_live(self.id, &self.state.script(kit)?, C::WHAT)
    }

    /// As [`Live::check`], and whether `account` names it.
    pub fn check_named_by(&self, kit: &Kit<'_>, account: &AccountCoin) -> Result<()> {
        self.check(kit)?;
        if account.account.controller != self.id {
            return Err("the account does not name this controller".into());
        }
        Ok(())
    }

    /// The controller after the transaction `tx` that spent it and leaves it holding `next`: its
    /// successor is the one output bound to its input under its covenant ID, wherever it stands.
    pub fn successor(&self, next: &C, tx: &Transaction) -> Result<Self> {
        let coin = self.coin.successor(tx, self.id, C::WHAT)?;
        Ok(Live { id: self.id, coin, state: next.clone() })
    }
}
