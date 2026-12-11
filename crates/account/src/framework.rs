//! The two scripts as one value, and the address derived from them.
//!
//! Nothing here talks to a node. Callers supply outpoints and UTXO entries
//! they have verified on their intended network.

use kaspa_addresses::{Address, Prefix};
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{EngineFlags, extract_script_pub_key_address, pay_to_script_hash_signature_script_with_flags};

#[cfg(feature = "test-hooks")]
use crate::scripts::{AccountRule, AddressRule};
use crate::{
    Coin, Result, Word,
    scripts::{self, Template},
};

/// The two scripts of the framework, written opcode by opcode
/// ([`crate::scripts`]). No controller is part of them, so writing or
/// replacing a controller changes neither.
///
/// [`Framework::standard`] is the only one a build without the feature
/// `test-hooks` can make, so every account and address it derives holds the
/// scripts of [`crate::scripts`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Framework {
    account: Template,
    address: Template,
}

impl Framework {
    /// The framework's two scripts.
    pub fn standard() -> Self {
        Self { account: scripts::account(), address: scripts::address() }
    }

    /// The framework with one rule of the account's script, of the address
    /// script, or of each taken out: for a test that shows what the rule
    /// stops. Only with the feature `test-hooks`.
    #[cfg(feature = "test-hooks")]
    pub fn weakened(account: Option<AccountRule>, address: Option<AddressRule>) -> Self {
        Self { account: scripts::account_without(account), address: scripts::address_without(address) }
    }

    /// The framework with each rule's block of the account's script passed
    /// through `edit`, and the standard address: for a test that puts
    /// another rule in place of one. Only with the feature `test-hooks`.
    #[cfg(feature = "test-hooks")]
    pub fn edited(edit: impl Fn(AccountRule, Vec<u8>) -> Vec<u8>) -> Self {
        Self { account: scripts::account_edited(edit), address: scripts::address() }
    }

    /// The account's script, with the slot for its controller.
    pub fn account(&self) -> &Template {
        &self.account
    }

    /// The address script, with the slot for the account ID.
    pub fn address(&self) -> &Template {
        &self.address
    }

    /// The size of each script in bytes, by name.
    pub fn script_bytes(&self) -> Vec<(String, usize)> {
        vec![("Account".into(), self.account.len()), ("Address".into(), self.address.len())]
    }

    /// The account's receive script. Pay it with an ordinary unbound output.
    ///
    /// Refused for zero: no account has that ID, and a coin paid there is
    /// released by nothing.
    pub fn address_script(&self, account_id: Hash) -> Result<ScriptPublicKey> {
        if account_id == Hash::default() {
            return Err("an address needs a nonzero account ID".into());
        }
        Ok(self.address.script(&account_id.as_bytes()))
    }

    /// The script hash inside the account's receive address: what a KCC-2
    /// `p2sh/v1` authority value holds for it.
    pub fn address_commitment(&self, account_id: Hash) -> Result<Word> {
        let script = self.address_script(account_id)?;
        let program = script.script();
        // Version 0, then: OP_BLAKE2B, push 32 bytes, the hash, OP_EQUAL.
        if script.version() != 0 || program.len() != 35 || program[..2] != [0xaa, 0x20] || program[34] != 0x87 {
            return Err("the account's receive script is not a pay-to-script-hash script".into());
        }
        Ok(program[2..34].try_into()?)
    }

    /// The account's receive address: the address of
    /// [`Framework::address_script`]. It depends on the account ID and on
    /// nothing else. This is the account ID in the form a KAS output can
    /// carry: the script behind it has one rule, that the account is among
    /// the inputs. The address is a hash, so the ID cannot be read back from
    /// it.
    pub fn receive_address(&self, account_id: Hash, prefix: Prefix) -> Result<Address> {
        Ok(extract_script_pub_key_address(&self.address_script(account_id)?, prefix)?)
    }

    /// The signature script that spends a coin at the address of
    /// `account_id`. It holds no secret: the address script only looks for
    /// the account.
    ///
    /// It is the push of the address script, and nothing else.
    pub fn address_unlock(&self, account_id: Hash) -> Result<Vec<u8>> {
        let redeem = self.address.redeem(&account_id.as_bytes());
        Ok(pay_to_script_hash_signature_script_with_flags(redeem, vec![], EngineFlags::default())?)
    }

    /// Whether every coin is an unbound KAS coin at the address of
    /// `account_id`.
    pub fn check_coins(&self, account_id: Hash, coins: &[Coin]) -> Result<()> {
        let script = self.address_script(account_id)?;
        for coin in coins {
            if coin.utxo.covenant_id.is_some() || coin.utxo.script_public_key != script {
                return Err(format!("input {} is not an unbound coin at this account's address", coin.outpoint).into());
            }
        }
        Ok(())
    }
}
