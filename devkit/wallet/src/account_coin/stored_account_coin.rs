//! How a spend stores an account.

use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::Coin;

/// An [`super::AccountCoin`] as a stored spend holds it: the account by the controller it names.
/// Only a standard account is stored, so the script follows from the controller.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredAccountCoin {
    /// The account ID.
    pub(super) id: Hash,
    /// The coin of its live output.
    pub(super) coin: Coin,
    /// The covenant ID of the controller it names.
    pub(super) controller: Hash,
}
