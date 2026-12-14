//! Deposits to an account's address, and change back to it.

use argent_runtime::{InputSigScript, TxContext};
use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{Coin, P2sh, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

use crate::{CoinTestExt, FEE, InputSigScriptTestExt};

/// Deposits to an account's address from an ordinary wallet, and change back to it.
pub trait KitTestExt {
    /// Pay `value` to the address of the account `account_id` from the ordinary coin `tag`, and
    /// return the transaction and what it spent.
    fn deposit_tx(&self, account_id: Hash, tag: u8, value: u64) -> (Transaction, UtxoEntry);

    /// Pay `value` to the address of the account `account_id` from the ordinary coin `tag`, and
    /// return the coin it receives.
    fn deposit(&self, account_id: Hash, tag: u8, value: u64) -> Coin;

    /// `value` back at the address of the account `account_id`.
    fn change(&self, account_id: Hash, value: u64) -> TransactionOutput;
}

impl KitTestExt for Kit<'_> {
    fn deposit_tx(&self, account_id: Hash, tag: u8, value: u64) -> (Transaction, UtxoEntry) {
        let funding = Coin::ordinary(tag, value + FEE);
        let context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), InputSigScript::ordinary(), 0)
            .output(self.framework.address(account_id).unwrap().script_public_key(), None, value);
        let mut tx = self.build(&context).unwrap();
        tx.commit_storage_mass(std::slice::from_ref(&funding.utxo)).unwrap();
        (tx, funding.utxo)
    }

    fn deposit(&self, account_id: Hash, tag: u8, value: u64) -> Coin {
        Coin::from_output(&self.deposit_tx(account_id, tag, value).0, 0).unwrap()
    }

    fn change(&self, account_id: Hash, value: u64) -> TransactionOutput {
        TransactionOutput::new(
            value,
            self.framework.address(account_id).unwrap().script_public_key(),
        )
    }
}
