//! The guards a wallet puts around the framework's account and address.

use kaa_core_account::{Account, Address};
use kaspa_consensus_core::Hash;

use crate::{AccountExt, Coin, P2sh, Result};

/// The account and the address a wallet opens, pays and spends: an account only for a nonzero
/// controller, an address only for a nonzero account ID, and the check of the coins at an address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Framework;

impl Framework {
    /// The account naming `controller`. Refused for zero.
    pub fn account(&self, controller: Hash) -> Result<Account> {
        let account = Account::new(controller);
        account.check_names_a_controller()?;
        Ok(account)
    }

    /// The address of `account_id`. Refused for zero.
    pub fn address(&self, account_id: Hash) -> Result<Address> {
        if account_id == Hash::default() {
            return Err("an address needs a nonzero account ID".into());
        }
        Ok(Address::new(account_id))
    }

    /// Whether every coin is an unbound KAS coin at the address of `account_id`.
    pub fn check_coins(&self, account_id: Hash, coins: &[Coin]) -> Result<()> {
        let script = self.address(account_id)?.script_public_key();
        for coin in coins {
            if coin.utxo.covenant_id.is_some() || coin.utxo.script_public_key != script {
                return Err(format!(
                    "input {} is not an unbound coin at this account's address",
                    coin.outpoint
                )
                .into());
            }
        }
        Ok(())
    }
}
