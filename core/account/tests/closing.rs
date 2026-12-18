//! Closing an account: what a close takes, the one form it has, and what never comes back.
//!
//! Every controller here is an open controller, a test fixture that checks nothing. Nobody signs
//! for an account below: whoever writes a transaction holds no key but the one to their own coins.
//! So each refusal is the account's own or the address's own.
//!
//! This runs the script engine locally with covenant rules on. It is not acceptance by a node.

use kaa_core_account::AccountOperation::{ChangeController, Close};
use kaa_devkit_wallet::{Coin, Live};
use kaa_testing::{open::*, *};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutput},
};
use kaspa_txscript::{opcodes::codes::Op1, pay_to_script_hash_script};

/// An output that pays `value` to whoever wrote the transaction.
fn taken(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::other())
}

/// `controller` beside an account at input 0 that names another controller next, or none.
fn asked_about_a_change(controller: &Live<OpenController>) -> Input {
    Input::controller_asked(controller, caller_at(0, true))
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
            &[Input::account(&account, Close), asked_about_a_change(&controller)],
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
                Input { signature_script, coin: account.coin.clone() },
                asked_about_a_change(&controller),
                Input::address(account.id, coin.clone()),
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
    let (tx, entries) = raw(&[Input::address(account.id, late)], &[taken(5 * KAS - FEE)]);
    assert_rejected(&tx, &entries, 0);

    // The empty push is the one form it closes for. Zero in any other length reads as false too,
    // and is refused: 32 zero bytes, as `signature_script` pushes them when it is handed zero, two
    // zero bytes, one, and the zero with a sign.
    for signature_script in [
        account.state.signature_script(ChangeController(Hash::default())).to_vec(),
        Input::account_pushing(&account, vec![0x02, 0x00, 0x00]).signature_script,
        Input::account_pushing(&account, vec![0x01, 0x00]).signature_script,
        Input::account_pushing(&account, vec![0x01, 0x80]).signature_script,
    ] {
        let (tx, entries) = closes(signature_script);
        assert_rejected(&tx, &entries, 0);
        tx.assert_passes(&entries, 1);
    }

    // Without its controller it does not close, nor beside its controller when the caller reference
    // says the account stays as it is.
    let (account, controller) = open_account(&kit, 0x94);
    let (tx, entries) = raw(
        &[Input::account(&account, Close), Input::ordinary(Coin::ordinary(0x95, KAS))],
        &[taken(RESERVE + KAS - FEE)],
    );
    assert_rejected(&tx, &entries, 0);
    let (tx, entries) = raw(
        &[Input::account(&account, Close), Input::controller(&controller)],
        &[taken(RESERVE - FEE), controller_output(&kit, &controller, 1)],
    );
    assert_rejected(&tx, &entries, 0);
}
