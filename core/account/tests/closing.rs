//! Closing an account: what a close takes, the one form it has, and what never comes back.
//!
//! Every controller here is an open controller, a test fixture that checks nothing. Nobody signs
//! for an account below: whoever writes a transaction holds no key but the one to their own coins.
//! So each refusal is the account's own or the address's own.
//!
//! This runs the script engine locally with covenant rules on. It is not acceptance by a node.

mod common;

use common::*;
use kaa_core_account::AccountOperation::{ChangeController, Close};
use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{Coin, Live};
use kaspa_consensus_core::{
    Hash,
    hashing::covenant_id::covenant_id,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{opcodes::codes::Op1, pay_to_script_hash_script};

/// An output that pays `value` to whoever wrote the transaction.
fn taken(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::other())
}

/// `controller` beside an account at input 0 that names another controller next, or none.
fn asked_about_a_change(controller: &Controller) -> Extra {
    Extra::controller_asked(controller, caller_at(0, true))
}

#[test]
fn a_closed_account_does_not_come_back() {
    // The witness pushes nothing for the next controller, so the account closes, and yet an output
    // under its ID comes out of it. The first is one that anybody can spend: with it anybody would
    // take the coins at the address, which asks for nothing but an input that carries the ID. The
    // second holds the account's own script. The account refuses both.
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x81);
    let loose = TransactionOutput::with_covenant(
        RESERVE,
        pay_to_script_hash_script(&[Op1]),
        Some(CovenantBinding::new(0, account.id)),
    );
    for back in [loose, account_output(&account, &account.state, RESERVE, 0)] {
        let (tx, entries) = raw(
            &[Extra::account(&account, Close), asked_about_a_change(&controller)],
            &[back, controller_output(&kit, &controller, 1)],
        );
        assert_rejected(&tx, &entries, 0);
    }
}

#[test]
fn a_close_takes_the_account_and_its_coins_once_and_for_good() {
    // Beside its controller the account closes. Its reserve and the coin at its address go wherever
    // the transaction sends them, and no output carries its ID afterwards. A coin paid to the
    // address afterwards is released by nothing: no input carries the ID.
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x91);
    let coin = kit.deposit(account.id, 0x92, 5 * KAS);
    let closes = |signature_script: Vec<u8>| {
        raw(
            &[
                Extra { signature_script, coin: account.coin.clone() },
                asked_about_a_change(&controller),
                Extra::address(&kit, account.id, coin.clone()),
            ],
            &[controller_output(&kit, &controller, 1), taken(RESERVE + 5 * KAS - FEE)],
        )
    };
    let (tx, entries) = closes(account.state.signature_script(Close).to_vec());
    tx.assert_accepted(&entries);
    assert!(
        !tx.outputs
            .iter()
            .any(|output| output.covenant.is_some_and(|binding| binding.covenant_id == account.id))
    );
    account.check_closed(&tx, &entries, 0).unwrap();

    let late = kit.deposit(account.id, 0x93, 5 * KAS);
    let (tx, entries) = raw(&[Extra::address(&kit, account.id, late)], &[taken(5 * KAS - FEE)]);
    assert_rejected(&tx, &entries, 0);

    // The empty push is the one form it closes for. Zero in any other length reads as false too,
    // and is refused: 32 zero bytes, as `signature_script` pushes them when it is handed zero, two
    // zero bytes, one, and the zero with a sign.
    for signature_script in [
        account.state.signature_script(ChangeController(Hash::default())).to_vec(),
        account_pushing(&account, vec![0x02, 0x00, 0x00]).signature_script,
        account_pushing(&account, vec![0x01, 0x00]).signature_script,
        account_pushing(&account, vec![0x01, 0x80]).signature_script,
    ] {
        let (tx, entries) = closes(signature_script);
        assert_rejected(&tx, &entries, 0);
        tx.assert_passes(&entries, 1);
    }

    // Without its controller it does not close, nor beside its controller when the caller reference
    // says the account stays as it is.
    let (account, controller) = open_account(&kit, 0x94);
    let (tx, entries) = raw(
        &[Extra::account(&account, Close), Extra::ordinary(Coin::ordinary(0x95, KAS))],
        &[taken(RESERVE + KAS - FEE)],
    );
    assert_rejected(&tx, &entries, 0);
    let (tx, entries) = raw(
        &[Extra::account(&account, Close), Extra::controller(&controller)],
        &[taken(RESERVE - FEE), controller_output(&kit, &controller, 1)],
    );
    assert_rejected(&tx, &entries, 0);
}

#[test]
fn a_copy_of_the_account_outside_every_covenant_is_only_swept_by_its_controller() {
    // Anybody can pay to the account's script in an output that belongs to no covenant. Such a coin
    // is no account: no coin at the address sees it. It never comes back as one either. It
    // authorizes no output that the script engine counts, and the account asks for exactly one.
    //
    // The coin gets every chance here: it is input 0, the controller it names is beside it and
    // receives the reference to input 0, and output 0 holds its script and its value.
    let orphan = |kit: &Kit<'static>| {
        let (account, controller) = open_account(kit, 0xa1);
        let coin = Coin {
            outpoint: Coin::ordinary(0xa2, 0).outpoint,
            utxo: UtxoEntry::new(
                RESERVE,
                account.coin.utxo.script_public_key.clone(),
                0,
                false,
                None,
            ),
        };
        (Live { coin, ..account }, controller)
    };
    let kit = kit();

    // Output 0 belongs to no covenant either.
    let (copy, controller) = orphan(&kit);
    let (inputs, mut outputs) = honest(&kit, &copy, &controller, &[], &[]);
    outputs[0].covenant = None;
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_passes(&entries, 1);
    assert_rejected(&tx, &entries, 0);

    // Output 0 starts a lineage of its own, authorized by the coin. The binding is a valid one, and
    // the controller beside it passes. The engine does not count the first output of a lineage as
    // authorized the way a successor is.
    let started = covenant_id(copy.coin.outpoint, std::iter::once((0, &outputs[0])));
    outputs[0].covenant = Some(CovenantBinding::new(0, started));
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_passes(&entries, 1);
    assert_rejected(&tx, &entries, 0);

    // What it does pass is a close, which authorizes nothing: the controller it names sweeps it, as
    // it closes an account. Without that controller, nobody does.
    let (tx, entries) = raw(
        &[Extra::account(&copy, Close), asked_about_a_change(&controller)],
        &[taken(RESERVE - FEE), controller_output(&kit, &controller, 1)],
    );
    tx.assert_accepted(&entries);
    let (tx, entries) = raw(
        &[Extra::account(&copy, Close), Extra::ordinary(Coin::ordinary(0xa3, KAS))],
        &[taken(RESERVE + KAS - FEE)],
    );
    assert_rejected(&tx, &entries, 0);
}
