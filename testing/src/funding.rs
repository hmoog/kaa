//! Controllers and accounts funded for a test, deposits to an account's address, and change back to
//! it.

use argent_runtime::{InputSigScript, TxContext};
use kaa_core_account::{Account, Address};
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, Live, P2sh, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

use crate::{CoinTestExt, FEE, InputSigScriptTestExt, RESERVE, build, open::OpenController};

/// Fund a controller holding `state` with [`RESERVE`] from output `index` of the pretended
/// transaction `tag`, and return it verified.
pub fn fund<C: Controller>(tag: u8, index: u32, state: C) -> Live<C> {
    let funding = Coin::funding(tag, index, RESERVE + FEE);
    let tx = state.genesis(&funding, InputSigScript::ordinary(), RESERVE, &[]).unwrap();
    state.verify_genesis(&tx).unwrap()
}

/// Fund an account that names `controller` with [`RESERVE`] from output 3 of the pretended
/// transaction `tag`, and return it verified.
pub fn fund_account(tag: u8, controller: Hash) -> Live<Account> {
    let account = Account::try_new(controller).unwrap();
    let funding = Coin::funding(tag, 3, RESERVE + FEE);
    let signature_script = InputSigScript::ordinary();
    let tx = OpenController::account_genesis(&funding, signature_script, &account, RESERVE, &[]);
    account.verify_genesis(&tx.unwrap()).unwrap()
}

/// Pay `value` to the address of the account `account_id` from the ordinary coin `tag`, and return
/// the transaction and what it spent.
pub fn deposit_tx(account_id: Hash, tag: u8, value: u64) -> (Transaction, UtxoEntry) {
    let funding = Coin::ordinary(tag, value + FEE);
    let context = TxContext::new()
        .input(funding.outpoint, funding.utxo.clone(), InputSigScript::ordinary(), 0)
        .output(Address::try_new(account_id).unwrap().script_public_key(), None, value);
    let mut tx = build(&[], &context).unwrap();
    tx.commit_storage_mass(std::slice::from_ref(&funding.utxo)).unwrap();
    (tx, funding.utxo)
}

/// Pay `value` to the address of the account `account_id` from the ordinary coin `tag`, and return
/// the coin it receives.
pub fn deposit(account_id: Hash, tag: u8, value: u64) -> Coin {
    Coin::from_output(&deposit_tx(account_id, tag, value).0, 0).unwrap()
}

/// `value` back at the address of the account `account_id`.
pub fn change_at(account_id: Hash, value: u64) -> TransactionOutput {
    TransactionOutput::new(value, Address::try_new(account_id).unwrap().script_public_key())
}
