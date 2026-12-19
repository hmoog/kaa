//! What the library refuses before anything is signed.
//!
//! The account's script refuses a layout that does not pair it with its controller. The library
//! checks the same before a signer uses a key, and gives a reason instead of a failed execution:
//! [`Live::check_continued`] for a finished transaction, [`TxContextExt::account`] for the place an
//! account is appended at, and [`Policy::check_laid_in`] for a policy at its input with its one
//! successor. Each account layout the library refuses here is also run in the script engine, where
//! the account's script refuses it too.
//!
//! Every controller here is an open controller, a test fixture that checks nothing.

use argent_runtime::{BuilderError, InputSigScript, TxContext};
use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Close, Keep},
    CallerRef,
};
use kaa_devkit_argent::{Controller, TxContextExt};
use kaa_devkit_wallet::{Coin, Error, Live, Policy, TransactionExt};
use kaa_testing::{open::*, *};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};

fn coin(tag: u8) -> Input {
    Input::ordinary(Coin::ordinary(tag, KAS))
}

fn change() -> TransactionOutput {
    TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary())
}

#[track_caller]
fn refused(tx: &Transaction, entries: &[UtxoEntry], accounts: &[&Live<Account>], refusal: Error) {
    assert_eq!(Live::check_continued(tx, entries, accounts).unwrap_err(), refusal);
}

#[test]
fn the_library_refuses_an_account_without_the_controller_it_names() {
    let (account, controller) = open_account(0x91);
    let kept = |at: u16| account_output(&account, &account.state, RESERVE, at);
    let me = || Input::account(&account, Keep);
    // The controller beside the account at input `index`.
    let asked_by = |index: usize| Input::controller_asked(&controller, caller_at(index, false));

    // Behind a coin, with its controller right after it: the library finds it at input 1, and the
    // scripts accept.
    let (tx, entries) = raw(
        &[coin(0x92), me(), asked_by(1)],
        &[change(), kept(1), controller_output(&controller, 2)],
    );
    assert_eq!(Live::check_continued(&tx, &entries, &[&account]).unwrap(), vec![1]);
    tx.assert_accepted(&entries);

    // A coin between the account and its controller, and the controller in front of the account:
    // the controller has no place of its own.
    let (tx, entries) = raw(
        &[me(), coin(0x93), asked_by(0)],
        &[kept(0), change(), controller_output(&controller, 2)],
    );
    assert_eq!(Live::check_continued(&tx, &entries, &[&account]).unwrap(), vec![0]);
    tx.assert_accepted(&entries);
    let (tx, entries) = raw(&[asked_by(1), me()], &[controller_output(&controller, 0), kept(1)]);
    assert_eq!(Live::check_continued(&tx, &entries, &[&account]).unwrap(), vec![1]);
    tx.assert_accepted(&entries);

    // Another open controller in its place.
    let stranger = OpenController::open(0x94);
    let (tx, entries) =
        raw(&[me(), Input::controller(&stranger)], &[kept(0), controller_output(&stranger, 1)]);
    refused(
        &tx,
        &entries,
        &[&account],
        Error::ControllerNotSpent { controller: controller.id, input: 0 },
    );
    assert_rejected(&tx, &entries, 0);

    // Its successor at another output than its own index: it is the output bound to its input, and
    // the library finds it there.
    let (tx, entries) = raw(
        &[coin(0x95), me(), asked_by(1)],
        &[kept(1), change(), controller_output(&controller, 2)],
    );
    assert_eq!(Live::check_continued(&tx, &entries, &[&account]).unwrap(), vec![1]);
    tx.assert_accepted(&entries);

    // No successor, a successor bound to another input, and two.
    let (tx, entries) = raw(
        &[me(), Input::controller(&controller)],
        &[change(), controller_output(&controller, 1)],
    );
    refused(&tx, &entries, &[&account], Error::Successors { id: account.id, input: 0, count: 0 });
    assert_rejected(&tx, &entries, 0);
    let (tx, entries) =
        raw(&[me(), Input::controller(&controller)], &[kept(1), controller_output(&controller, 1)]);
    refused(
        &tx,
        &entries,
        &[&account],
        Error::SuccessorUnbound { id: account.id, output: 0, input: 0 },
    );
    assert_rejected(&tx, &entries, 0);
    let (tx, entries) = raw(
        &[me(), Input::controller(&controller)],
        &[kept(0), controller_output(&controller, 1), kept(0)],
    );
    refused(&tx, &entries, &[&account], Error::Successors { id: account.id, input: 0, count: 2 });
    assert_rejected(&tx, &entries, 0);

    // Not an input at all, and entries that do not match the inputs.
    let (tx, entries) = raw(&[coin(0x96)], &[change()]);
    refused(&tx, &entries, &[&account], Error::NotSpent(account.coin.outpoint));
    refused(&tx, &[], &[&account], Error::Entries);
}

#[test]
fn the_library_refuses_two_accounts_that_name_one_controller() {
    let (first, controller) = open_account(0xa1);
    let second = fund_account(0xa2, controller.id);
    let one = |account: &Live<Account>| Input::account(account, Keep);

    // Both accounts beside the one controller, in either order. The library refuses before looking
    // at the layout, and the scripts refuse each: the controller receives one caller reference, to
    // the account at input 0 or to the account at input 2, and the other account does not find its
    // own.
    for (a, b) in [(&first, &second), (&second, &first)] {
        for (answered, refusing) in [(0, 2), (2, 0)] {
            let (tx, entries) = raw(
                &[one(a), Input::controller_asked(&controller, caller_at(answered, false)), one(b)],
                &[
                    account_output(a, &a.state, RESERVE, 0),
                    controller_output(&controller, 1),
                    account_output(b, &b.state, RESERVE, 2),
                ],
            );
            refused(&tx, &entries, &[a, b], Error::SharedController(controller.id));
            tx.assert_passes(&entries, answered);
            assert_rejected(&tx, &entries, refusing);
        }
    }

    // Two accounts with controllers of their own: the library finds both, and the scripts accept.
    let (other, own) = open_account(0xa3);
    let (tx, entries) = raw(
        &[
            one(&first),
            Input::controller(&controller),
            one(&other),
            Input::controller_asked(&own, caller_at(2, false)),
        ],
        &[
            account_output(&first, &first.state, RESERVE, 0),
            controller_output(&controller, 1),
            account_output(&other, &other.state, RESERVE, 2),
            controller_output(&own, 3),
        ],
    );
    assert_eq!(Live::check_continued(&tx, &entries, &[&first, &other]).unwrap(), vec![0, 2]);
    tx.assert_accepted(&entries);
}

#[test]
fn the_library_enters_an_account_at_the_next_input_and_binds_its_successor_to_it() {
    let (account, _) = open_account(0xb1);
    let payer = Coin::ordinary(0xb2, KAS);
    let paid = || {
        TxContext::new().input(payer.outpoint, payer.utxo.clone(), InputSigScript::ordinary(), 0)
    };

    // Into an empty transaction, behind a coin, and behind a coin and an output: the account is the
    // next input and its successor the next output, bound to that input.
    for (context, input, output) in [
        (TxContext::new(), 0, 0),
        (paid(), 1, 0),
        (paid().output(ScriptPublicKey::ordinary(), None, KAS - FEE), 1, 1),
    ] {
        let entered = context.account(&account, Keep).unwrap();
        assert_eq!((entered.inputs.len(), entered.outputs.len()), (input + 1, output + 1));
        let tx = entered.unsigned(&[OpenController::app().unwrap()]).unwrap();
        assert_eq!(tx.inputs[input].previous_outpoint, account.coin.outpoint);
        assert_eq!(tx.outputs[output], account.successor_output(&account.state, input).unwrap());
    }
    // An account that closes is the next input and has no successor.
    let closing = paid().account(&account, Close).unwrap();
    assert_eq!((closing.inputs.len(), closing.outputs.len()), (2, 0));
    // A successor that names no controller is refused, and one that names the account itself.
    let refusal = |named: Hash| paid().account(&account, ChangeController(named));
    assert_refused!(
        refusal(Hash::default()),
        kaa_devkit_argent::Error::Wallet(Error::ZeroController)
    );
    assert_refused!(refusal(account.id), kaa_devkit_argent::Error::Wallet(Error::NamesItself));
}

#[test]
fn a_policy_is_laid_in_at_its_input_with_one_successor_and_its_caller_reference() {
    let (account, controller) = open_account(0xc1);
    let policy = Policy {
        id: controller.id,
        coin: controller.coin.clone(),
        signature_script_after_caller_ref: controller.state.witness(caller_at(0, false))
            [size_of::<CallerRef>()..]
            .to_vec(),
        next_script_public_key: controller.coin.utxo.script_public_key.clone(),
        changed: false,
        answers_change: true,
        asks_for: None,
        names: vec![],
    };

    // Beside the account that names it.
    let (tx, entries) = raw(
        &[Input::account(&account, Keep), Input::controller(&controller)],
        &[account_output(&account, &account.state, RESERVE, 0), controller_output(&controller, 1)],
    );
    policy.check_laid_in(&tx, 1).unwrap();
    tx.assert_accepted(&entries);

    // The policy at another input than the library says.
    assert_eq!(
        policy.check_laid_in(&tx, 0).unwrap_err(),
        Error::NotSpentAt { outpoint: policy.coin.outpoint, input: 0 }
    );

    // Its successor at another output than its own index: the library finds it by its binding.
    let (tx, entries) = raw(
        &[coin(0xc4), Input::controller(&controller)],
        &[change(), controller_output(&controller, 1)],
    );
    policy.check_laid_in(&tx, 1).unwrap();
    tx.assert_accepted(&entries);

    // The library writes the reference to the policy's caller before the rest of its witness.
    let caller_ref = caller_at(7, true);
    let asking = policy.signature_script(&caller_ref);
    assert_eq!(asking, controller.state.witness(caller_ref));
    assert_eq!(asking[..3], *caller_ref.script());

    // The policy's successor: none, bound to another input, or two.
    let (tx, _) = raw(&[coin(0xc5), Input::controller(&controller)], &[change()]);
    assert_eq!(
        policy.check_laid_in(&tx, 1).unwrap_err(),
        Error::Successors { id: policy.id, input: 1, count: 0 }
    );
    let (tx, _) =
        raw(&[coin(0xc6), Input::controller(&controller)], &[controller_output(&controller, 0)]);
    assert_eq!(
        policy.check_laid_in(&tx, 1).unwrap_err(),
        Error::SuccessorUnbound { id: policy.id, output: 0, input: 1 }
    );
    let (tx, _) = raw(
        &[coin(0xc7), Input::controller(&controller)],
        &[controller_output(&controller, 1), controller_output(&controller, 1)],
    );
    assert_eq!(
        policy.check_laid_in(&tx, 1).unwrap_err(),
        Error::Successors { id: policy.id, input: 1, count: 2 }
    );
}

#[test]
fn a_transaction_laid_out_by_hand_is_built_over_the_apps_of_its_actors() {
    // Shows: what builds a transaction the caller lays out. An account beside the open controller
    // it names is laid out by hand and built over the open controller's app, given once or twice,
    // and every input passes. Over no app, nothing is built, and two different artifacts of one app
    // are refused.
    let (account, controller) = open_account(0x97);
    let context = TxContext::new()
        .account(&account, Keep)
        .unwrap()
        .actor_input(
            OpenController::ACTOR,
            controller.state.values(),
            OpenController::call(ONLY_SPENT),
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
    let app = OpenController::app().unwrap();
    let tx = context.assemble(&[app]).unwrap();
    tx.assert_accepted(&context.entries());
    assert_eq!(context.assemble(&[app, app]).unwrap().id(), tx.id());

    // The transaction to sign holds the same inputs and outputs, and no witness.
    let unsigned = context.unsigned(&[app]).unwrap();
    assert_eq!(unsigned.outputs, tx.outputs);
    for (bare, built) in unsigned.inputs.iter().zip(&tx.inputs) {
        assert_eq!(bare.previous_outpoint, built.previous_outpoint);
        assert!(bare.signature_script.is_empty());
    }
    assert!(!tx.inputs[1].signature_script.is_empty());

    // Over no app, nothing is built.
    assert_refused!(context.assemble(&[]), kaa_devkit_argent::Error::NoApp);
    assert_refused!(context.unsigned(&[]), kaa_devkit_argent::Error::NoApp);

    // Another artifact under the same app's name is not the same app.
    let mut other = app.clone();
    other.id.push('0');
    assert_refused!(
        context.assemble(&[app, &other]),
        kaa_devkit_argent::Error::Builder(BuilderError::DuplicateAppAlias(_))
    );
}

#[test]
fn the_library_counts_no_fee_and_no_mass_for_a_transaction_a_node_would_not_take() {
    // An outpoint spent twice would count its coin twice.
    let (tx, entries) = raw(&[coin(1), coin(1)], &[change()]);
    assert_eq!(tx.fee(&entries).unwrap_err(), Error::SpentTwice(tx.inputs[0].previous_outpoint));

    // The storage mass divides by the number of inputs and by every amount.
    let (mut empty, entries) = raw(&[], &[change()]);
    assert_eq!(empty.commit_storage_mass(&entries).unwrap_err(), Error::NoStorageMass);
    let nothing = TransactionOutput::new(0, ScriptPublicKey::ordinary());
    let (mut paying_nothing, entries) = raw(&[coin(1)], &[nothing]);
    assert_eq!(paying_nothing.commit_storage_mass(&entries).unwrap_err(), Error::NoStorageMass);

    // The relay floor counts the committed storage mass, which is the transaction's to set: the
    // largest one gives the largest floor.
    let (heavy, _) = raw(&[coin(1)], &[change()]);
    heavy.set_storage_mass(u64::MAX);
    assert_eq!(heavy.relay_fee_floor(), u64::MAX);
}
