//! The framework's account and address as a wallet uses them, and the guards around them.

use kaa_core_account::{Account, Address, RedeemScript};
use kaspa_consensus_core::Hash;

use crate::{AccountExt, Coin, P2sh, Result, Word};

/// The account script and the address script a wallet opens, pays and spends, each as a template
/// whose slot is still to be filled: the standard ones by default. It gives an account only for a
/// nonzero controller and an address only for a nonzero account ID, and checks the coins at an
/// address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Framework {
    /// The account every account is made from, by replacing its `controller`.
    pub account_template: Account,
    /// The address every address is made from, by replacing its `account_id`.
    pub address_template: Address,
}

impl Framework {
    /// The account naming `controller`: [`Framework::account_template`] with `controller` in its
    /// slot. Refused for zero.
    pub fn account(&self, controller: Hash) -> Result<Account> {
        let account = Account { controller, ..self.account_template };
        account.check_names_a_controller()?;
        Ok(account)
    }

    /// The address of `account_id`: [`Framework::address_template`] with `account_id` in its slot.
    /// Refused for zero.
    pub fn address(&self, account_id: Hash) -> Result<Address> {
        if account_id == Hash::default() {
            return Err("an address needs a nonzero account ID".into());
        }
        Ok(Address { account_id, ..self.address_template })
    }

    /// The script hash inside the address of `account_id`: what a KCC-2 `p2sh/v1` authority value
    /// holds for it.
    pub fn address_commitment(&self, account_id: Hash) -> Result<Word> {
        // `OpBlake2b`, the push of 32 bytes, the hash, `OpEqual`.
        Ok(self.address(account_id)?.pay_to_script_hash_script()[2..34].try_into()?)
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
