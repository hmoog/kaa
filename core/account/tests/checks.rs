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
use kaa_devkit_wallet::{AccountCoin, Coin, Policy, TransactionExt};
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
fn the_library_refuses_an_account_without_the_controller_it_names() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x91);
    let kept = |at: u16| account_output(&account, &account.account, RESERVE, at);
    let me = || Extra::account(&account, account.account.controller);
    // The controller beside the account at input `index`.
    let asked_by = |index: usize| Extra::controller_asked(&controller, asked(index, false));

    // Behind a coin, with its controller right after it: the library finds it at input 1, and the
    // scripts accept.
    let (tx, entries) = raw(
        &[coin(0x92), me(), asked_by(1)],
        &[change(), kept(1), controller_output(&kit, &controller, 2)],
    );
    assert_eq!(AccountCoin::check_paired(&tx, &entries, &[&account]).unwrap(), vec![1]);
    tx.assert_accepted(&entries);

    // A coin between the account and its controller, and the controller in front of the account:
    // the controller has no place of its own.
    let (tx, entries) = raw(
        &[me(), coin(0x93), asked_by(0)],
        &[kept(0), change(), controller_output(&kit, &controller, 2)],
    );
    assert_eq!(AccountCoin::check_paired(&tx, &entries, &[&account]).unwrap(), vec![0]);
    tx.assert_accepted(&entries);
    let (tx, entries) =
        raw(&[asked_by(1), me()], &[controller_output(&kit, &controller, 0), kept(1)]);
    assert_eq!(AccountCoin::check_paired(&tx, &entries, &[&account]).unwrap(), vec![1]);
    tx.assert_accepted(&entries);

    // Another open controller in its place.
    let stranger = open_controller(&kit, 0x94);
    let (tx, entries) = raw(
        &[me(), Extra::controller(&stranger)],
        &[kept(0), controller_output(&kit, &stranger, 1)],
    );
    refused(
        &tx,
        &entries,
        &[&account],
        "the controller the account at input 0 names is not among the inputs",
    );
    assert_rejected(&tx, &entries, 0);

    // Its successor at another output than its own index: it is the output bound to its input, and
    // the library finds it there.
    let (tx, entries) = raw(
        &[coin(0x95), me(), asked_by(1)],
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
    let second = kit.open_account(0xa2, controller.id);
    let one = |account: &AccountCoin| Extra::account(account, account.account.controller);

    // Both accounts beside the one controller, in either order. The library refuses before looking
    // at the layout, and the scripts refuse each: the controller carries one request, that of the
    // account at input 0 or that of the account at input 2, and the other account does not find its
    // own.
    for (a, b) in [(&first, &second), (&second, &first)] {
        for (answered, refusing) in [(0, 2), (2, 0)] {
            let (tx, entries) = raw(
                &[one(a), Extra::controller_asked(&controller, asked(answered, false)), one(b)],
                &[
                    account_output(a, &a.account, RESERVE, 0),
                    controller_output(&kit, &controller, 1),
                    account_output(b, &b.account, RESERVE, 2),
                ],
            );
            refused(&tx, &entries, &[a, b], "two accounts in one transaction name one controller");
            tx.assert_passes(&entries, answered);
            assert_rejected(&tx, &entries, refusing);
        }
    }

    // Two accounts with controllers of their own: the library finds both, and the scripts accept.
    let (other, own) = open_account(&kit, 0xa3);
    let (tx, entries) = raw(
        &[
            one(&first),
            Extra::controller(&controller),
            one(&other),
            Extra::controller_asked(&own, asked(2, false)),
        ],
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
        assert_eq!(tx.outputs[output], account.successor_output(&account.account, input).unwrap());
    }
    // A successor that names no controller is refused.
    assert!(account.enter(paid(), &zero_account(&kit)).is_err());
}

#[test]
fn a_policy_is_laid_in_at_its_input_with_one_successor_and_its_callers_request() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0xc1);
    let policy = Policy {
        id: controller.id,
        coin: controller.coin.clone(),
        unlock: controller.unlock(),
        script: controller.script(&kit),
        changed: false,
        answers_change: true,
        asks_for: None,
        names: vec![],
    };

    // Beside the account that names it.
    let (tx, entries) = raw(
        &[Extra::account(&account, account.account.controller), Extra::controller(&controller)],
        &[
            account_output(&account, &account.account, RESERVE, 0),
            controller_output(&kit, &controller, 1),
        ],
    );
    policy.check_laid_in(&tx, 1).unwrap();
    tx.assert_accepted(&entries);

    // The policy at another input than the library says.
    let error = policy.check_laid_in(&tx, 0).unwrap_err().to_string();
    assert!(error.contains("input 0 is not the policy laid in there"), "{error}");

    // Its successor at another output than its own index: the library finds it by its binding.
    let (tx, entries) = raw(
        &[coin(0xc4), Extra::controller(&controller)],
        &[change(), controller_output(&kit, &controller, 1)],
    );
    policy.check_laid_in(&tx, 1).unwrap();
    tx.assert_accepted(&entries);

    // The library writes the request of the policy's caller in the place of the one the witness
    // starts with, and refuses a witness that starts with none, as an account's does.
    let request = asked(7, true);
    let asking = policy.signature_script(&request).unwrap();
    assert_eq!(asking, controller.unlock_asked(request));
    assert_eq!(asking[..3], *request.script());
    let unasked = Policy {
        unlock: account.account.signature_script(account.account.controller).to_vec(),
        ..policy.clone()
    };
    let error = unasked.signature_script(&request).unwrap_err().to_string();
    assert!(error.contains("the witness of a policy starts with a request"), "{error}");

    // The policy's successor: none, bound to another input, or two.
    let (tx, _) = raw(&[coin(0xc5), Extra::controller(&controller)], &[change()]);
    let error = policy.check_laid_in(&tx, 1).unwrap_err().to_string();
    assert!(error.contains("no output continues the policy spent at input 1"), "{error}");
    let (tx, _) = raw(
        &[coin(0xc6), Extra::controller(&controller)],
        &[controller_output(&kit, &controller, 0)],
    );
    let error = policy.check_laid_in(&tx, 1).unwrap_err().to_string();
    assert!(
        error.contains(
            "output 0 continues the policy, and is not bound to input 1, where it is spent"
        ),
        "{error}"
    );
    let (tx, _) = raw(
        &[coin(0xc7), Extra::controller(&controller)],
        &[controller_output(&kit, &controller, 1), controller_output(&kit, &controller, 1)],
    );
    let error = policy.check_laid_in(&tx, 1).unwrap_err().to_string();
    assert!(error.contains("2 outputs continue the policy spent at input 1"), "{error}");
}

#[test]
fn the_library_counts_no_fee_and_no_mass_for_a_transaction_a_node_would_not_take() {
    // An outpoint spent twice would count its coin twice.
    let (tx, entries) = raw(&[coin(1), coin(1)], &[change()]);
    let error = tx.fee(&entries).unwrap_err().to_string();
    assert!(error.ends_with("is spent twice"), "{error}");

    // The storage mass divides by the number of inputs and by every amount.
    let no_mass = "storage mass needs an input and nonzero amounts";
    let (mut empty, entries) = raw(&[], &[change()]);
    assert_eq!(empty.commit_storage_mass(&entries).unwrap_err().to_string(), no_mass);
    let nothing = TransactionOutput::new(0, ScriptPublicKey::ordinary());
    let (mut paying_nothing, entries) = raw(&[coin(1)], &[nothing]);
    assert_eq!(paying_nothing.commit_storage_mass(&entries).unwrap_err().to_string(), no_mass);

    // The relay floor counts the committed storage mass, which is the transaction's to set: the
    // largest one gives the largest floor.
    let (heavy, _) = raw(&[coin(1)], &[change()]);
    heavy.set_storage_mass(u64::MAX);
    assert_eq!(heavy.relay_fee_floor(), u64::MAX);
}
