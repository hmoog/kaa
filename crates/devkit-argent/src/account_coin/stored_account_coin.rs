//! How a spend stores an account.

use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::Coin;

/// An [`super::AccountCoin`] as a stored spend holds it: the account by the
/// controller it names. Only a standard account is stored, so the script
/// follows from the controller.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredAccountCoin {
    pub(super) id: Hash,
    pub(super) coin: Coin,
    pub(super) controller: Hash,
}
