//! The framework's account and address as a wallet uses them, and the guards around them.

use kaa_core_account::{Account, Address};
use kaspa_consensus_core::Hash;
use kaspa_txscript::script_class::ScriptClass;

use crate::{Coin, P2sh, Result, Word, check_names_a_controller};

/// The account and the address a wallet opens, pays and spends, but for what stands in their slots:
/// the standard ones, unless a test that shows what a rule stops puts other code in place of the
/// rule. It gives an account or an address only for something nonzero in the slot, and checks the
/// coins at an address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Framework {
    /// What every account is, but for the controller in its slot.
    pub account_template: Account,
    /// What every address is, but for the account ID in its slot.
    pub address_template: Address,
}

impl Framework {
    /// The account naming `controller`: [`Framework::account_template`] with `controller` in its
    /// slot. Refused for zero.
    pub fn account(&self, controller: Hash) -> Result<Account> {
        let account = Account { controller, ..self.account_template };
        check_names_a_controller(&account)?;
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
        let script = self.address(account_id)?.script_public_key();
        if ScriptClass::from_script(&script) != ScriptClass::ScriptHash {
            return Err("the account's receive script is not a pay-to-script-hash script".into());
        }
        // Version 0, then: OP_BLAKE2B, push 32 bytes, the hash, OP_EQUAL.
        Ok(script.script()[2..34].try_into()?)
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
