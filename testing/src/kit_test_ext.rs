//! Openings of controllers and accounts, deposits to an account's address, and change back to it.

use argent_runtime::{InputSigScript, TxContext};
use kaa_core_account::Account;
use kaa_devkit_argent::{Controller, Kit};
use kaa_devkit_wallet::{AccountExt, Coin, Live, P2sh, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

use crate::{CoinTestExt, FEE, InputSigScriptTestExt, RESERVE};

/// Openings of controllers and accounts, deposits to an account's address from an ordinary wallet,
/// and change back to it.
pub trait KitTestExt {
    /// Fund a controller holding `state` with [`RESERVE`] from output `index` of the pretended
    /// transaction `tag`, and return it verified.
    fn open<C: Controller>(&self, tag: u8, index: u32, state: C) -> Live<C>;

    /// Fund an account that names `controller` with [`RESERVE`] from output 3 of the pretended
    /// transaction `tag`, and return it verified.
    fn open_account(&self, tag: u8, controller: Hash) -> Live<Account>;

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
    fn open<C: Controller>(&self, tag: u8, index: u32, state: C) -> Live<C> {
        let funding = Coin::funding(tag, index, RESERVE + FEE);
        let tx = state.genesis(self, &funding, InputSigScript::ordinary(), RESERVE, &[]).unwrap();
        state.verify_genesis(self, &tx).unwrap()
    }

    fn open_account(&self, tag: u8, controller: Hash) -> Live<Account> {
        let account = self.framework.account(controller).unwrap();
        let funding = Coin::funding(tag, 3, RESERVE + FEE);
        let signature_script = InputSigScript::ordinary();
        let tx = self.launch_account(&funding, signature_script, &account, RESERVE, &[]).unwrap();
        account.verify_genesis(&tx).unwrap()
    }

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
