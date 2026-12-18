//! Transactions of an account beside the open controller it names.

use argent_runtime::TxContext;
use kaa_core_account::{
    Account,
    AccountOperation::{self, Keep},
};
use kaa_devkit_argent::{Controller, Kit, LiveExt, TxContextExt};
use kaa_devkit_wallet::{Coin, Live, P2sh, TransactionExt};
use kaspa_consensus_core::tx::{CovenantBinding, Transaction, TransactionOutput, UtxoEntry};
use kaspa_txscript_errors::TxScriptError;

use super::OpenController;
use crate::{Input, KitTestExt, TransactionTestExt, caller_at};

/// A kit over the open controller's app alone.
pub fn kit() -> Kit<'static> {
    Kit::new(&[OpenController::app().unwrap()]).unwrap()
}

/// Fund an open controller and the account that names it.
pub fn open_account(kit: &Kit<'_>, tag: u8) -> (Live<Account>, Live<OpenController>) {
    let controller = OpenController::open(kit, tag);
    (kit.open_account(tag, controller.id), controller)
}

/// A transaction of `account` beside `controller`, built through the Argent runtime: the account
/// and the controller as inputs 0 and 1, their successors as outputs 0 and 1, then `coins` and
/// `outputs`. The account comes back as `operation` leaves it.
pub fn spend(
    kit: &Kit<'_>,
    account: &Live<Account>,
    controller: &Live<OpenController>,
    operation: AccountOperation,
    coins: &[Coin],
    outputs: &[TransactionOutput],
) -> (Transaction, Vec<UtxoEntry>) {
    let mut context = TxContext::new()
        .account(account, operation)
        .unwrap()
        .actor_input(
            OpenController::ACTOR,
            controller.state.values(),
            OpenController::call(caller_at(0, account.state.is_changed_by(operation))),
            controller.coin.outpoint,
            controller.coin.utxo.clone(),
            0,
        )
        .actor_output(
            OpenController::ACTOR,
            controller.state.values(),
            CovenantBinding::new(1, controller.id),
            controller.coin.utxo.amount,
        );
    for coin in coins {
        context = context.coin(account.id, coin).unwrap();
    }
    for output in outputs {
        context = context.output(output.script_public_key.clone(), output.covenant, output.value);
    }
    let mut tx = kit.build(&context).unwrap();
    let entries: Vec<UtxoEntry> = [&account.coin, &controller.coin]
        .into_iter()
        .chain(coins)
        .map(|coin| coin.utxo.clone())
        .collect();
    tx.commit_storage_mass(&entries).unwrap();
    (tx, entries)
}

/// The honest layout by hand: the account and the controller, then `coins`; their successors, then
/// `outputs`. A test takes it apart.
pub fn honest(
    kit: &Kit<'_>,
    account: &Live<Account>,
    controller: &Live<OpenController>,
    coins: &[Coin],
    outputs: &[TransactionOutput],
) -> (Vec<Input>, Vec<TransactionOutput>) {
    let mut inputs = vec![Input::account(account, Keep), Input::controller(controller)];
    inputs.extend(coins.iter().map(|coin| Input::address(account.id, coin.clone())));
    let mut created = vec![
        account_output(account, &account.state, account.coin.utxo.amount, 0),
        controller_output(kit, controller, 1),
    ];
    created.extend(outputs.iter().cloned());
    (inputs, created)
}

/// The account's successor as an output: bound to input `input` under the account ID, holding
/// `next` and `value`.
pub fn account_output(
    account: &Live<Account>,
    next: &Account,
    value: u64,
    input: u16,
) -> TransactionOutput {
    TransactionOutput::with_covenant(
        value,
        next.script_public_key(),
        Some(CovenantBinding::new(input, account.id)),
    )
}

/// The controller's successor as an output, bound to input `input`.
pub fn controller_output(
    kit: &Kit<'_>,
    controller: &Live<OpenController>,
    input: usize,
) -> TransactionOutput {
    TransactionOutput::with_covenant(
        controller.coin.utxo.amount,
        controller.state.script_public_key(kit).unwrap(),
        Some(CovenantBinding::new(input as u16, controller.id)),
    )
}

/// `controller` after the transaction `tx` that spent it: an open controller comes back as it was,
/// as the one output bound to its input.
pub fn controller_after(
    controller: &Live<OpenController>,
    tx: &Transaction,
) -> Live<OpenController> {
    controller.successor(&controller.state, tx).unwrap()
}

/// Assert that input `index` is rejected by its own script: a failed `require`, a broken covenant
/// rule, or a read of an input or output the transaction does not have.
pub fn assert_rejected(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    match tx.run(entries, index) {
        Ok(_) => panic!("input {index} unexpectedly passed"),
        Err(error) => assert!(
            matches!(
                error,
                TxScriptError::VerifyError
                    | TxScriptError::EvalFalse
                    | TxScriptError::CovenantsError(_)
                    | TxScriptError::InvalidInputIndex(..)
                    | TxScriptError::InvalidOutputIndex(..)
            ),
            "input {index} failed for an unexpected reason: {error}"
        ),
    }
}
