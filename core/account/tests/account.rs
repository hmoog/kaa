//! The account: what its one script enforces, whatever its controller is.
//!
//! Every controller here is an open controller, a test fixture that checks nothing. So each refusal
//! below is the account's own.

use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Close, Keep},
    Address, CallerRef,
};
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, P2sh};
use kaa_testing::{open::*, *};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutput},
};
use kaspa_txscript::{
    opcodes::codes::{OpData32, OpDrop, OpNop, OpPushData1},
    pay_to_script_hash_script,
};

#[test]
fn the_account_is_spent_beside_the_controller_it_names_and_comes_back() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x21);

    let (tx, entries) = spend(&kit, &account, &controller, Keep, &[], &[]);
    tx.assert_accepted(&entries);

    // Output 0 continues the account: same ID, same state, same value.
    let next = account.successor(&account.state, &tx).unwrap();
    assert_eq!(next.id, account.id);
    assert_eq!(next.coin.utxo.amount, account.coin.utxo.amount);
    assert_eq!(next.coin.utxo.script_public_key, account.coin.utxo.script_public_key);
    next.check().unwrap();

    // And again, from the successors.
    let (tx, entries) = spend(&kit, &next, &controller_after(&controller, &tx), Keep, &[], &[]);
    tx.assert_accepted(&entries);

    // The hand-built layout is the same transaction to the scripts.
    let (inputs, outputs) = honest(&kit, &account, &controller, &[], &[]);
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_accepted(&entries);
}

#[test]
fn the_account_is_not_spent_without_the_controller_it_names() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x31);
    let returned = account_output(&account, &account.state, RESERVE, 0);

    // Beside an ordinary coin.
    let fee = Input::ordinary(Coin::ordinary(0x32, KAS));
    let (tx, entries) = raw(
        &[Input::account(&account, Keep), fee],
        &[returned.clone(), TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary())],
    );
    assert_rejected(&tx, &entries, 0);

    // Beside another open controller that receives the reference to the account. A controller is
    // one output, known by its ID. Its script is not what the account names.
    let stranger = OpenController::open(&kit, 0x33);
    assert_eq!(
        stranger.coin.utxo.script_public_key == controller.coin.utxo.script_public_key,
        stranger.state.tag == controller.state.tag
    );
    let (tx, entries) = raw(
        &[Input::account(&account, Keep), Input::controller(&stranger)],
        &[returned, controller_output(&kit, &stranger, 1)],
    );
    assert_rejected(&tx, &entries, 0);
    tx.assert_passes(&entries, 1);
}

#[test]
fn the_controller_receives_the_reference_to_the_account() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x34);
    let elsewhere = OpenController::open(&kit, 0x35);
    let moved = Account::try_new(elsewhere.id).unwrap();
    // The account at input 0 beside `controller_input`, the input of its controller. The account
    // comes back naming `next`, or closes.
    let beside = |next: Option<&Account>, controller_input: Input| {
        let (spent, back) = match next {
            Some(next) => (
                Input::account(&account, ChangeController(next.controller)),
                vec![account_output(&account, next, RESERVE, 0)],
            ),
            None => (Input::account_pushing(&account, vec![0x00]), vec![]),
        };
        let outputs = [back, vec![controller_output(&kit, &controller, 1)]].concat();
        raw(&[spent, controller_input], &outputs)
    };
    let carrying = |index: usize, changed: bool| {
        Input::controller_asked(&controller, caller_at(index, changed))
    };

    // The account is only spent, and the caller reference says so.
    let (tx, entries) = beside(Some(&account.state), carrying(0, false));
    tx.assert_accepted(&entries);
    // The caller reference names another input, or says the account is changed.
    for controller_input in [carrying(1, false), carrying(0, true)] {
        let (tx, entries) = beside(Some(&account.state), controller_input);
        assert_rejected(&tx, &entries, 0);
        tx.assert_passes(&entries, 1);
    }

    // The account comes back naming another controller, or closes: it is changed, and only a
    // reference that says so is the one to the account. So a controller reads in its witness that
    // the account it is spent beside does not stay as it is.
    for next in [Some(&moved), None] {
        let (tx, entries) = beside(next, carrying(0, true));
        tx.assert_accepted(&entries);
        let (tx, entries) = beside(next, carrying(0, false));
        assert_rejected(&tx, &entries, 0);
        tx.assert_passes(&entries, 1);
    }

    // The engine takes a push in more than one form, and a controller's script sees the same two
    // bytes in each. The account reads the bytes of the witness, so it asks for the one form: the
    // opcode that pushes two bytes, then the two. Here the same caller reference is pushed by
    // `OpPushData1`. The controller passes, and the account refuses.
    let honest = controller.state.witness(caller_at(0, false));
    assert_eq!(honest[..3], [0x02, 0x01, 0x00]);
    let reworded = Input {
        signature_script: [&[OpPushData1, 0x02, 0x01, 0x00][..], &honest[3..]].concat(),
        coin: controller.coin.clone(),
    };
    let (tx, entries) = beside(Some(&account.state), reworded);
    assert_rejected(&tx, &entries, 0);
    tx.assert_passes(&entries, 1);

    // The library says which operation changes the account.
    assert!(!account.state.is_changed_by(Keep));
    assert!(!account.state.is_changed_by(ChangeController(account.state.controller)));
    assert!(account.state.is_changed_by(ChangeController(elsewhere.id)));
    assert!(account.state.is_changed_by(Close));
    // The last bit is set for a caller that is only spent.
    assert_eq!(caller_at(3, false).script(), [0x02, 0x07, 0x00]);
    assert_eq!(caller_at(3, true).script(), [0x02, 0x06, 0x00]);
    assert_eq!(caller_at(CallerRef::LAST_INDEX.into(), false).script(), [0x02, 0xff, 0x7f]);
    assert_eq!(CallerRef::new(CallerRef::LAST_INDEX + 1, false), None);
}

#[test]
fn the_account_and_its_controller_stand_at_any_input() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x41);
    let coin = |tag: u8| Input::ordinary(Coin::ordinary(tag, KAS));
    let change = || TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary());
    // The controller beside an account at input `index` that is only spent.
    let asked_by = |index: usize| Input::controller_asked(&controller, caller_at(index, false));

    // Behind one ordinary coin and behind two, with its controller right after it and each
    // successor at the output of its input's index.
    let (tx, entries) = raw(
        &[coin(0x42), Input::account(&account, Keep), asked_by(1)],
        &[
            change(),
            account_output(&account, &account.state, RESERVE, 1),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_accepted(&entries);
    let (tx, entries) = raw(
        &[coin(0x43), coin(0x44), Input::account(&account, Keep), asked_by(2)],
        &[
            change(),
            change(),
            account_output(&account, &account.state, RESERVE, 2),
            controller_output(&kit, &controller, 3),
        ],
    );
    tx.assert_accepted(&entries);
    let next = account.successor(&account.state, &tx).unwrap();
    next.check().unwrap();

    // A coin between the account and its controller: the account finds its controller by covenant
    // ID, wherever it stands.
    let (tx, entries) = raw(
        &[coin(0x45), Input::account(&account, Keep), coin(0x46), asked_by(1)],
        &[
            change(),
            account_output(&account, &account.state, RESERVE, 1),
            change(),
            controller_output(&kit, &controller, 3),
        ],
    );
    tx.assert_accepted(&entries);

    // The controller in front of the account.
    let (tx, entries) = raw(
        &[asked_by(1), Input::account(&account, Keep)],
        &[
            controller_output(&kit, &controller, 0),
            account_output(&account, &account.state, RESERVE, 1),
        ],
    );
    tx.assert_accepted(&entries);

    // The same inputs with a caller reference that names input 0, where the controller stands
    // itself.
    let (tx, entries) = raw(
        &[asked_by(0), Input::account(&account, Keep)],
        &[
            controller_output(&kit, &controller, 0),
            account_output(&account, &account.state, RESERVE, 1),
        ],
    );
    assert_rejected(&tx, &entries, 1);

    // At input 1, with its successor at output 0 and the coin's change at output 1: the successor
    // is bound to input 1, wherever it stands.
    let (tx, entries) = raw(
        &[coin(0x47), Input::account(&account, Keep), asked_by(1)],
        &[
            account_output(&account, &account.state, RESERVE, 1),
            change(),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_accepted(&entries);
    assert_eq!(account.successor(&account.state, &tx).unwrap().coin.outpoint.index, 0);
}

#[test]
fn the_account_comes_back_as_one_output_bound_to_it() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x51);
    let coin = kit.deposit(account.id, 0x52, 5 * KAS);
    let build = |outputs: &[TransactionOutput]| {
        let (inputs, _) = honest(&kit, &account, &controller, std::slice::from_ref(&coin), &[]);
        raw(&inputs, outputs)
    };
    let returned = account_output(&account, &account.state, RESERVE, 0);
    let controller_back = controller_output(&kit, &controller, 1);
    let payment = TransactionOutput::new(5 * KAS - FEE, ScriptPublicKey::ordinary());

    let (tx, entries) = build(&[returned.clone(), controller_back.clone(), payment.clone()]);
    tx.assert_accepted(&entries);

    // The successor at any output: it is the output bound to the account's input, and a controller
    // finds it there with `OpAuthOutputIdx`. In every order of the three outputs every input
    // passes, and the library finds the successor where it stands.
    for (order, at) in
        [([0, 2, 1], 0), ([1, 0, 2], 1), ([1, 2, 0], 2), ([2, 0, 1], 1), ([2, 1, 0], 2)]
    {
        let parts = [&returned, &controller_back, &payment];
        let outputs: Vec<TransactionOutput> =
            order.iter().map(|part| parts[*part].clone()).collect();
        let (tx, entries) = build(&outputs);
        tx.assert_accepted(&entries);
        assert_eq!(account.successor(&account.state, &tx).unwrap().coin.outpoint.index, at);
    }

    // No successor: output 0 is an ordinary coin with the account's script.
    let unbound = TransactionOutput::new(RESERVE, returned.script_public_key.clone());
    let (tx, entries) = build(&[unbound, controller_back.clone(), payment.clone()]);
    assert_rejected(&tx, &entries, 0);

    // Two successors. The lineage holds one output, or "an input with the account's ID" stops
    // meaning the account.
    let (tx, entries) =
        build(&[returned.clone(), controller_back.clone(), payment.clone(), returned.clone()]);
    assert_rejected(&tx, &entries, 0);

    // A successor that is not an account: the ID on another script.
    for script in [
        controller.coin.utxo.script_public_key.clone(),
        Address::try_new(account.id).unwrap().script_public_key(),
        ScriptPublicKey::ordinary(),
    ] {
        let other = TransactionOutput::with_covenant(
            RESERVE,
            script,
            Some(CovenantBinding::new(0, account.id)),
        );
        let (tx, entries) = build(&[other, controller_back.clone(), payment.clone()]);
        assert_rejected(&tx, &entries, 0);
    }
}

#[test]
fn the_account_holds_what_its_witness_names_and_never_zero() {
    let kit = kit();
    let (account, first) = open_account(&kit, 0x61);
    let second = OpenController::open(&kit, 0x62);

    // Beside its controller the account takes whatever ID its witness gives. Whether that may
    // happen is for the controller to say, and an open controller says nothing.
    let (tx, entries) = spend(&kit, &account, &first, ChangeController(second.id), &[], &[]);
    tx.assert_accepted(&entries);
    let next = account.next_account(ChangeController(second.id)).unwrap().unwrap();
    let moved = account.successor(&next, &tx).unwrap();
    moved.check().unwrap();
    assert_eq!(moved.id, account.id);

    // From then on it follows the second controller, and not the first.
    let (tx, entries) = spend(&kit, &moved, &second, Keep, &[], &[]);
    tx.assert_accepted(&entries);
    let leaving = spend(&kit, &account, &first, ChangeController(second.id), &[], &[]).0;
    let left = controller_after(&first, &leaving);
    let (tx, entries) = raw(
        &[Input::account(&moved, Keep), Input::controller(&left)],
        &[account_output(&moved, &moved.state, RESERVE, 0), controller_output(&kit, &left, 1)],
    );
    assert_rejected(&tx, &entries, 0);

    // The witness and the output must agree: the script rebuilds its successor from the argument.
    let (tx, entries) = raw(
        &[Input::account(&account, ChangeController(first.id)), Input::controller(&first)],
        &[
            account_output(&account, &Account::try_new(second.id).unwrap(), RESERVE, 0),
            controller_output(&kit, &first, 1),
        ],
    );
    assert_rejected(&tx, &entries, 0);

    // No input carries covenant ID zero, so an account that named it would be frozen. Naming zero
    // next closes the account instead, and a closed account has no successor.
    let (tx, entries) = raw(
        &[
            Input::account_pushing(&account, [&[OpData32][..], &[0; 32]].concat()),
            Input::controller_asked(&first, caller_at(0, true)),
        ],
        &[
            TransactionOutput::with_covenant(
                RESERVE,
                Account::default().script_public_key(),
                Some(CovenantBinding::new(0, account.id)),
            ),
            controller_output(&kit, &first, 1),
        ],
    );
    assert_rejected(&tx, &entries, 0);
    assert!(account.next_account(ChangeController(Hash::default())).is_err());
}

#[test]
fn the_controller_named_next_is_32_bytes() {
    // The account's successor pushes the next controller with the opcode its length makes, then
    // holds the account's own code. Each case hands the account a next controller of another
    // length, beside a successor that holds exactly the script that name would make. A name of 31
    // or 33 bytes is pushed as data and names no controller: it would freeze the account. A name of
    // 97 bytes makes `OpNop`, no push, and its bytes run as code: the successor would be a script
    // anybody can spend, and the coins at the address would go with it. The account refuses each.
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x31);
    for next in [vec![0x77; 31], vec![0x77; 33], runs_as_code()] {
        let len = u8::try_from(next.len()).unwrap();
        let script = pay_to_script_hash_script(&[&[len][..], &next, &Account::CODE].concat());
        let push = if len <= 75 { vec![len] } else { vec![OpPushData1, len] };
        let (tx, entries) = raw(
            &[
                Input::account_pushing(&account, [push, next].concat()),
                Input::controller_asked(&controller, caller_at(0, true)),
            ],
            &[
                TransactionOutput::with_covenant(
                    RESERVE,
                    script,
                    Some(CovenantBinding::new(0, account.id)),
                ),
                controller_output(&kit, &controller, 1),
            ],
        );
        assert_rejected(&tx, &entries, 0);
    }
}

/// A next controller of 97 bytes for the account's script, whose length makes `OpNop`, so that its
/// bytes run as code: a push of filler, which it drops, then the push of the account's code that
/// follows, as data.
fn runs_as_code() -> Vec<u8> {
    let len = usize::from(OpNop);
    let filler = len - 4;
    let code = u8::try_from(Account::CODE_LEN).unwrap();
    [&[OpPushData1, u8::try_from(filler).unwrap()][..], &vec![0x77; filler], &[OpDrop, code]]
        .concat()
}
