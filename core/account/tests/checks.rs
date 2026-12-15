//! What the library refuses before anything is signed.
//!
//! The account's script refuses a layout that does not pair it with its controller. The library
//! checks the same before a signer uses a key, and gives a reason instead of a failed execution:
//! [`AccountCoin::check_paired`] for a finished transaction, [`AccountCoin::enter`] for the place
//! an account is appended at, and [`Policy::check_laid_in`] for a policy that asks the input before
//! it to come back as it was. Each account layout the library refuses here is also run in the
//! script engine, where the account's script refuses it too.
//!
//! Every controller here is an open controller, a test fixture that checks nothing.

mod common;

use argent_runtime::{InputSigScript, TxContext};
use common::*;
use kaa_devkit_wallet::{AccountCoin, Coin, Policy};
use kaspa_consensus_core::tx::{ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry};

fn coin(tag: u8) -> Extra {
    Extra::ordinary(Coin::ordinary(tag, KAS))
}

fn change() -> TransactionOutput {
    TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary())
}

fn refused(tx: &Transaction, entries: &[UtxoEntry], accounts: &[&AccountCoin], reason: &str) {
    let error = AccountCoin::check_paired(tx, entries, accounts).unwrap_err().to_string();
    assert!(error.contains(reason), "{error}");
}

#[test]
fn the_library_refuses_an_account_not_followed_by_the_controller_it_names() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x91);
    let kept = |at: u16| account_output(&account, &account.account, RESERVE, at);
    let at = |extra: Extra| extra;
    let me = || Extra::account(&account, account.account.controller);

    // Behind a coin, with its controller right after it: the library finds it at input 1, and the
    // scripts accept.
    let (tx, entries) = raw(
        &[coin(0x92), me(), at(Extra::controller(&controller))],
        &[change(), kept(1), controller_output(&kit, &controller, 2)],
    );
    assert_eq!(AccountCoin::check_paired(&tx, &entries, &[&account]).unwrap(), vec![1]);
    tx.assert_accepted(&entries);

    // A coin between the account and its controller.
    let (tx, entries) = raw(
        &[me(), coin(0x93), Extra::controller(&controller)],
        &[kept(0), change(), controller_output(&kit, &controller, 2)],
    );
    refused(
        &tx,
        &entries,
        &[&account],
        "the input right after the account at input 0 is not the controller it names",
    );
    assert_rejected(&tx, &entries, 0);

    // Its controller right before it, the account last.
    let (tx, entries) = raw(
        &[Extra::controller(&controller), me()],
        &[controller_output(&kit, &controller, 0), kept(1)],
    );
    refused(
        &tx,
        &entries,
        &[&account],
        "the input right after the account at input 1 is not the controller it names",
    );
    assert_rejected(&tx, &entries, 1);

    // Another open controller right after it.
    let stranger = open_controller(&kit, 0x94);
    let (tx, entries) = raw(
        &[me(), Extra::controller(&stranger)],
        &[kept(0), controller_output(&kit, &stranger, 1)],
    );
    refused(&tx, &entries, &[&account], "is not the controller it names");
    assert_rejected(&tx, &entries, 0);

    // Its successor at another output than its own index: it is the output bound to its input, and
    // the library finds it there.
    let (tx, entries) = raw(
        &[coin(0x95), me(), Extra::controller(&controller)],
        &[kept(1), change(), controller_output(&kit, &controller, 2)],
    );
    assert_eq!(AccountCoin::check_paired(&tx, &entries, &[&account]).unwrap(), vec![1]);
    tx.assert_accepted(&entries);

    // No successor, a successor bound to another input, and two.
    let (tx, entries) = raw(
        &[me(), Extra::controller(&controller)],
        &[change(), controller_output(&kit, &controller, 1)],
    );
    refused(&tx, &entries, &[&account], "no output continues the account spent at input 0");
    assert_rejected(&tx, &entries, 0);
    let (tx, entries) = raw(
        &[me(), Extra::controller(&controller)],
        &[kept(1), controller_output(&kit, &controller, 1)],
    );
    refused(
        &tx,
        &entries,
        &[&account],
        "output 0 continues the account, and is not bound to input 0, where it is spent",
    );
    assert_rejected(&tx, &entries, 0);
    let (tx, entries) = raw(
        &[me(), Extra::controller(&controller)],
        &[kept(0), controller_output(&kit, &controller, 1), kept(0)],
    );
    refused(
        &tx,
        &entries,
        &[&account],
        "2 outputs continue the account spent at input 0, and a lineage stays one output",
    );
    assert_rejected(&tx, &entries, 0);

    // Not an input at all, and entries that do not match the inputs.
    let (tx, entries) = raw(&[coin(0x96)], &[change()]);
    refused(&tx, &entries, &[&account], "the account is not an input of this transaction");
    refused(&tx, &[], &[&account], "every input needs its UTXO entry");
}

#[test]
fn the_library_refuses_two_accounts_that_name_one_controller() {
    let kit = kit();
    let (first, controller) = open_account(&kit, 0xa1);
    let second = open_account_naming(&kit, 0xa2, controller.id);
    let one = |account: &AccountCoin| Extra::account(account, account.account.controller);

    // Each account right before the one controller, in turn. The library refuses both orders before
    // looking at the layout, and the scripts refuse each: one of the two accounts does not have the
    // controller right after it.
    for (a, b) in [(&first, &second), (&second, &first)] {
        let (tx, entries) = raw(
            &[one(a), Extra::controller(&controller), one(b)],
            &[
                account_output(a, &a.account, RESERVE, 0),
                controller_output(&kit, &controller, 1),
                account_output(b, &b.account, RESERVE, 2),
            ],
        );
        refused(&tx, &entries, &[a, b], "two accounts in one transaction name one controller");
        assert_rejected(&tx, &entries, 2);
    }

    // Two accounts with controllers of their own: the library finds both, and the scripts accept.
    let (other, own) = open_account(&kit, 0xa3);
    let (tx, entries) = raw(
        &[one(&first), Extra::controller(&controller), one(&other), Extra::controller(&own)],
        &[
            account_output(&first, &first.account, RESERVE, 0),
            controller_output(&kit, &controller, 1),
            account_output(&other, &other.account, RESERVE, 2),
            controller_output(&kit, &own, 3),
        ],
    );
    assert_eq!(AccountCoin::check_paired(&tx, &entries, &[&first, &other]).unwrap(), vec![0, 2]);
    tx.assert_accepted(&entries);
}

#[test]
fn the_library_enters_an_account_at_the_next_input_and_binds_its_successor_to_it() {
    let kit = kit();
    let (account, _) = open_account(&kit, 0xb1);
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
        let entered = account.enter(context, &account.account).unwrap();
        assert_eq!((entered.inputs.len(), entered.outputs.len()), (input + 1, output + 1));
        let tx = kit.build_unsigned(&entered).unwrap().tx;
        assert_eq!(tx.inputs[input].previous_outpoint, account.coin.outpoint);
        assert_eq!(tx.outputs[output], account.successor_output(&account.account, input));
    }
    // A successor that names no controller is refused.
    assert!(account.enter(paid(), &zero_account(&kit)).is_err());
}

#[test]
fn a_policy_that_holds_the_input_before_it_is_refused_behind_an_input_that_changes() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0xc1);
    let elsewhere = open_controller(&kit, 0xc2);
    let policy = |holds: bool| Policy {
        id: controller.id,
        coin: controller.coin.clone(),
        unlock: controller.unlock(),
        script: controller.script(&kit),
        holds_input_before: holds,
        asks_for: None,
        names: vec![],
    };
    let moved = kit.framework.account(elsewhere.id).unwrap();

    // The account comes back as it was: the policy may hold it.
    let (tx, entries) = raw(
        &[Extra::account(&account, account.account.controller), Extra::controller(&controller)],
        &[
            account_output(&account, &account.account, RESERVE, 0),
            controller_output(&kit, &controller, 1),
        ],
    );
    policy(true).check_laid_in(&tx, &entries, 1).unwrap();

    // The account moves: a policy that holds it is refused, one that does not is laid in. The open
    // controller asks nothing, so the scripts accept this transaction. The spend path of a recovery
    // policy is the script that asks, and its tests show the refusal there.
    let (tx, entries) = raw(
        &[Extra::account(&account, moved.controller), Extra::controller(&controller)],
        &[account_output(&account, &moved, RESERVE, 0), controller_output(&kit, &controller, 1)],
    );
    let error = policy(true).check_laid_in(&tx, &entries, 1).unwrap_err().to_string();
    assert!(error.contains("the policy at input 1 holds the input before it"), "{error}");
    policy(false).check_laid_in(&tx, &entries, 1).unwrap();
    tx.assert_accepted(&entries);

    // At input 0 there is no input before it, and the script asks nothing.
    let (tx, entries) = raw(
        &[Extra::controller(&controller), coin(0xc3)],
        &[controller_output(&kit, &controller, 0), change()],
    );
    policy(true).check_laid_in(&tx, &entries, 0).unwrap();

    // The policy at another input than the library says.
    let error = policy(true).check_laid_in(&tx, &entries, 1).unwrap_err().to_string();
    assert!(error.contains("input 1 is not the policy laid in there"), "{error}");

    // Its successor at another output than its own index: the library finds it by its binding. A
    // policy that holds the input before it is refused behind an input outside every covenant,
    // which authorizes no output; the spend path of a recovery policy refuses it too, and its tests
    // show that.
    let (tx, entries) = raw(
        &[coin(0xc4), Extra::controller(&controller)],
        &[controller_output(&kit, &controller, 1), change()],
    );
    policy(false).check_laid_in(&tx, &entries, 1).unwrap();
    let error = policy(true).check_laid_in(&tx, &entries, 1).unwrap_err().to_string();
    assert!(
        error.contains("that input belongs to no covenant, so it authorizes no output"),
        "{error}"
    );
    tx.assert_accepted(&entries);

    // Behind the account with no successor of the account, or with the account's successor bound to
    // the policy's input.
    let (tx, entries) = raw(
        &[Extra::account(&account, account.account.controller), Extra::controller(&controller)],
        &[change(), controller_output(&kit, &controller, 1)],
    );
    let error = policy(true).check_laid_in(&tx, &entries, 1).unwrap_err().to_string();
    assert!(
        error.contains(
            "the policy at input 1 holds the input before it, and that input authorizes no output"
        ),
        "{error}"
    );
    let (tx, entries) = raw(
        &[Extra::account(&account, account.account.controller), Extra::controller(&controller)],
        &[
            account_output(&account, &account.account, RESERVE, 1),
            controller_output(&kit, &controller, 1),
        ],
    );
    let error = policy(true).check_laid_in(&tx, &entries, 1).unwrap_err().to_string();
    assert!(error.contains("that input authorizes no output"), "{error}");

    // The policy's successor: none, bound to another input, or two.
    let (tx, entries) = raw(&[coin(0xc5), Extra::controller(&controller)], &[change()]);
    let error = policy(false).check_laid_in(&tx, &entries, 1).unwrap_err().to_string();
    assert!(error.contains("no output continues the policy spent at input 1"), "{error}");
    let (tx, entries) = raw(
        &[coin(0xc6), Extra::controller(&controller)],
        &[controller_output(&kit, &controller, 0)],
    );
    let error = policy(false).check_laid_in(&tx, &entries, 1).unwrap_err().to_string();
    assert!(
        error.contains(
            "output 0 continues the policy, and is not bound to input 1, where it is spent"
        ),
        "{error}"
    );
    let (tx, entries) = raw(
        &[coin(0xc7), Extra::controller(&controller)],
        &[controller_output(&kit, &controller, 1), controller_output(&kit, &controller, 1)],
    );
    let error = policy(false).check_laid_in(&tx, &entries, 1).unwrap_err().to_string();
    assert!(error.contains("2 outputs continue the policy spent at input 1"), "{error}");
}
