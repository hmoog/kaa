//! A further account in a spend.

use std::fmt::Debug;

use kaa_core_account::Account;
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::{AccountCoin, Coin, Result};

/// A further account the caller names for a spend. It stands in the transaction right before the
/// policy of the path it names, and the coins at its address follow the spend's own. The key that
/// signs signs for it as well: one signature covers the whole transaction.
///
/// Name one when one key signs for several accounts at once: two accounts whose controllers name
/// one sigscheme, or an account whose controller names the sigscheme for recovery and is repaired
/// in a spend of another account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beside {
    /// The further account.
    pub account: AccountCoin,
    /// The controller it names afterwards. `None` leaves it as it is.
    #[serde(default)]
    pub next_controller: Option<Hash>,
    /// The coins at its address the spend takes.
    #[serde(default)]
    pub coins: Vec<Coin>,
}

impl Beside {
    /// `account`, left as it is, with no coins.
    pub fn new(account: AccountCoin) -> Self {
        Self { account, next_controller: None, coins: vec![] }
    }

    /// The controller it names afterwards, if that changes.
    pub fn next_controller(mut self, next_controller: Option<Hash>) -> Self {
        self.next_controller = next_controller;
        self
    }

    /// The coins at its address the spend takes.
    pub fn coins(mut self, coins: Vec<Coin>) -> Self {
        self.coins = coins;
        self
    }

    /// What it holds after the spend.
    pub fn next_account(&self) -> Result<Account> {
        match self.next_controller {
            Some(controller) => self.account.next_account(controller),
            None => Ok(self.account.account),
        }
    }
}
