//! What a wallet asks of an account's address.

use kaa_core_account::Address;
use kaspa_consensus_core::Hash;

use crate::wallet::{Coin, Error, P2sh, Result};

/// What a wallet asks of an [`Address`].
pub trait AddressExt: Sized {
    /// The address of `account_id` ([`Address::new`]). Refused for zero, which is no account's ID.
    fn try_new(account_id: Hash) -> Result<Self>;

    /// Whether every coin is an unbound KAS coin at the address.
    fn check_coins(&self, coins: &[Coin]) -> Result<()>;
}

impl AddressExt for Address {
    fn try_new(account_id: Hash) -> Result<Self> {
        if account_id == Hash::default() {
            return Err(Error::ZeroAccountId);
        }
        Ok(Address::new(account_id))
    }

    fn check_coins(&self, coins: &[Coin]) -> Result<()> {
        let script = self.script_public_key();
        for coin in coins {
            if coin.utxo.covenant_id.is_some() || coin.utxo.script_public_key != script {
                return Err(Error::NotAtAddress(coin.outpoint));
            }
        }
        Ok(())
    }
}
