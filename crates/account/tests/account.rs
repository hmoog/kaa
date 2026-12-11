//! The account: what its one script enforces, whatever its controller is.
//!
//! Every controller here is an open controller, a test fixture that checks
//! nothing. So each refusal below is the account's own.

mod common;

use common::*;
use kaa_account::{Account, AccountState, Coin};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, TransactionOutput},
};

#[test]
fn genesis_creates_one_verified_account() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x11);

    // The account ID is the covenant ID consensus derived for the output.
    assert_eq!(account.coin.utxo.covenant_id, Some(account.id));
    assert_ne!(account.id, Hash::default());
    assert_ne!(account.id, controller.id);
    // Its state is the controller's ID and nothing else.
    assert_eq!(account.state, AccountState::naming(controller.id));
    assert_eq!(account.coin.utxo.amount, RESERVE);
    account.check(kit.framework()).unwrap();

    // The same funding with another outpoint is another account.
    let other = open_account_naming(&kit, 0x12, controller.id);
    assert_ne!(other.id, account.id);
    assert_eq!(other.state, account.state);
}

#[test]
fn genesis_verification_rejects_wrong_state_and_ambiguous_lineages() {
    let kit = kit();
    let controller = open_controller(&kit, 0x11);
    let opening = account_genesis(&kit, 0x11, controller.id);
    let account = Account::verify_genesis(&opening, kit.framework(), &AccountState::naming(controller.id)).unwrap();

    // The account names another controller than the verifier expects.
    let other = open_controller(&kit, 0x12);
    assert!(Account::verify_genesis(&opening, kit.framework(), &AccountState::naming(other.id)).is_err());
    // An account names an output. Zero is the covenant ID of every coin.
    assert!(Account::verify_genesis(&opening, kit.framework(), &AccountState::naming(Hash::default())).is_err());
    let zero = AccountState { controller: [0; 32] };
    assert!(Account::genesis(&kit, &funding(0x13, 3, RESERVE + FEE), ordinary_unlock(), &zero, RESERVE, &[]).is_err());

    // A second output under the same ID: the lineage would not be a
    // singleton, and "an input with the account's ID" would not be one
    // output.
    let mut twins = opening.clone();
    twins.outputs.push(twins.outputs[0].clone());
    twins.finalize();
    assert!(Account::verify_genesis(&twins, kit.framework(), &AccountState::naming(controller.id)).is_err());

    // The ID commits to the output it starts with.
    let mut richer = opening.clone();
    richer.outputs[0].value += 1;
    richer.finalize();
    assert!(Account::verify_genesis(&richer, kit.framework(), &AccountState::naming(controller.id)).is_err());

    // A controller's genesis is no account.
    let not_an_account =
        kit.launch(&funding(0x14, 1, RESERVE + FEE), ordinary_unlock(), OPEN, controller.state(), RESERVE, &[]).unwrap();
    assert!(Account::verify_genesis(&not_an_account, kit.framework(), &AccountState::naming(controller.id)).is_err());

    // Ordinary change beside the account is fine.
    let change = [pay(KAS)];
    let with_change = Account::genesis(
        &kit,
        &funding(0x15, 3, RESERVE + KAS + FEE),
        ordinary_unlock(),
        &AccountState::naming(controller.id),
        RESERVE,
        &change,
    )
    .unwrap();
    let second = Account::verify_genesis(&with_change, kit.framework(), &AccountState::naming(controller.id)).unwrap();
    assert_ne!(second.id, account.id);
}

#[test]
fn the_account_is_spent_beside_the_controller_it_names_and_comes_back() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x21);

    let (tx, entries) = spend(&kit, &account, &controller, None, &[], &[]);
    assert_accepted(&tx, &entries);

    // Output 0 continues the account: same ID, same state, same value.
    let next = account.successor(&account.state, &tx, 0).unwrap();
    assert_eq!(next.id, account.id);
    assert_eq!(next.coin.utxo.amount, account.coin.utxo.amount);
    assert_eq!(next.coin.utxo.script_public_key, account.coin.utxo.script_public_key);
    next.check(kit.framework()).unwrap();

    // And again, from the successors.
    let (tx, entries) = spend(&kit, &next, &controller.successor(&tx), None, &[], &[]);
    assert_accepted(&tx, &entries);

    // The hand-built layout is the same transaction to the scripts.
    let (inputs, outputs) = honest(&kit, &account, &controller, &[], &[]);
    let (tx, entries) = raw(&inputs, &outputs);
    assert_accepted(&tx, &entries);
}

#[test]
fn the_account_is_not_spent_without_the_controller_it_names() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x31);
    let returned = account_output(&kit, &account, &account.state, RESERVE, 0);

    // Beside an ordinary coin.
    let fee = Extra::ordinary(ordinary_coin(0x32, KAS));
    let (tx, entries) = raw(
        &[Extra::account(&kit, &account, account.state.controller), fee.clone()],
        &[returned.clone(), TransactionOutput::new(KAS - FEE, ordinary_script())],
    );
    assert_rejected(&tx, &entries, 0);

    // Beside another open controller. A controller is one output, known by
    // its ID. Its script is not what the account names.
    let stranger = open_controller(&kit, 0x33);
    assert_eq!(stranger.script(&kit) == controller.script(&kit), stranger.tag == controller.tag);
    let (tx, entries) = raw(
        &[Extra::account(&kit, &account, account.state.controller), Extra::controller(&stranger)],
        &[returned.clone(), controller_output(&kit, &stranger, 1)],
    );
    assert_rejected(&tx, &entries, 0);
    assert_passes(&tx, &entries, 1);

    // With its controller in the transaction, but not right after it.
    let (tx, entries) = raw(
        &[Extra::account(&kit, &account, account.state.controller), fee, Extra::controller(&controller)],
        &[returned, TransactionOutput::new(KAS - FEE, ordinary_script()), controller_output(&kit, &controller, 2)],
    );
    assert_rejected(&tx, &entries, 0);

    // With its controller right before it.
    let (tx, entries) = raw(
        &[Extra::controller(&controller), Extra::account(&kit, &account, account.state.controller)],
        &[controller_output(&kit, &controller, 0), account_output(&kit, &account, &account.state, RESERVE, 1)],
    );
    assert_rejected(&tx, &entries, 1);
}

#[test]
fn the_account_stands_at_any_input_with_its_controller_right_after_it() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x41);
    let coin = |tag: u8| Extra::ordinary(ordinary_coin(tag, KAS));
    let change = || TransactionOutput::new(KAS - FEE, ordinary_script());

    // Behind one ordinary coin and behind two, with its controller right
    // after it and each successor at the output of its input's index.
    let (tx, entries) = raw(
        &[coin(0x42), Extra::account(&kit, &account, account.state.controller), Extra::controller(&controller)],
        &[change(), account_output(&kit, &account, &account.state, RESERVE, 1), controller_output(&kit, &controller, 2)],
    );
    assert_accepted(&tx, &entries);
    let (tx, entries) = raw(
        &[coin(0x43), coin(0x44), Extra::account(&kit, &account, account.state.controller), Extra::controller(&controller)],
        &[change(), change(), account_output(&kit, &account, &account.state, RESERVE, 2), controller_output(&kit, &controller, 3)],
    );
    assert_accepted(&tx, &entries);
    let next = account.successor(&account.state, &tx, 2).unwrap();
    next.check(kit.framework()).unwrap();

    // A coin between the account and its controller.
    let (tx, entries) = raw(
        &[coin(0x45), Extra::account(&kit, &account, account.state.controller), coin(0x46), Extra::controller(&controller)],
        &[change(), account_output(&kit, &account, &account.state, RESERVE, 1), change(), controller_output(&kit, &controller, 3)],
    );
    assert_rejected(&tx, &entries, 1);

    // The account as the last input: there is no input after it.
    let (tx, entries) = raw(
        &[Extra::controller(&controller), Extra::account(&kit, &account, account.state.controller)],
        &[controller_output(&kit, &controller, 0), account_output(&kit, &account, &account.state, RESERVE, 1)],
    );
    assert_rejected(&tx, &entries, 1);

    // At input 1, with its successor at output 0 and the coin's change at
    // output 1: the successor is bound to input 1, wherever it stands.
    let (tx, entries) = raw(
        &[coin(0x47), Extra::account(&kit, &account, account.state.controller), Extra::controller(&controller)],
        &[account_output(&kit, &account, &account.state, RESERVE, 1), change(), controller_output(&kit, &controller, 2)],
    );
    assert_accepted(&tx, &entries);
    assert_eq!(account.successor(&account.state, &tx, 1).unwrap().coin.outpoint.index, 0);
}

#[test]
fn the_account_comes_back_as_one_output_bound_to_it_with_its_value() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x51);
    let coin = deposit(&kit, account.id, 0x52, 5 * KAS);
    let build = |outputs: &[TransactionOutput]| {
        let (inputs, _) = honest(&kit, &account, &controller, std::slice::from_ref(&coin), &[]);
        raw(&inputs, outputs)
    };
    let returned = account_output(&kit, &account, &account.state, RESERVE, 0);
    let controller_back = controller_output(&kit, &controller, 1);
    let payment = TransactionOutput::new(5 * KAS - FEE, ordinary_script());

    let (tx, entries) = build(&[returned.clone(), controller_back.clone(), payment.clone()]);
    assert_accepted(&tx, &entries);

    // The successor at any output: it is the output bound to the account's
    // input, and a controller finds it there with `OpAuthOutputIdx`. In
    // every order of the three outputs every input passes, and the library
    // finds the successor where it stands.
    for (order, at) in [([0, 2, 1], 0), ([1, 0, 2], 1), ([1, 2, 0], 2), ([2, 0, 1], 1), ([2, 1, 0], 2)] {
        let parts = [&returned, &controller_back, &payment];
        let outputs: Vec<TransactionOutput> = order.iter().map(|part| parts[*part].clone()).collect();
        let (tx, entries) = build(&outputs);
        assert_accepted(&tx, &entries);
        assert_eq!(account.successor(&account.state, &tx, 0).unwrap().coin.outpoint.index, at);
    }

    // The reserve changed, in either direction.
    for value in [RESERVE - 1, RESERVE + 1, 1] {
        let changed = account_output(&kit, &account, &account.state, value, 0);
        let (tx, entries) = build(&[changed, controller_back.clone(), payment.clone()]);
        assert_rejected(&tx, &entries, 0);
    }

    // No successor: output 0 is an ordinary coin with the account's script.
    let unbound = TransactionOutput::new(RESERVE, returned.script_public_key.clone());
    let (tx, entries) = build(&[unbound, controller_back.clone(), payment.clone()]);
    assert_rejected(&tx, &entries, 0);

    // Two successors. The lineage holds one output, or "an input with the
    // account's ID" stops meaning the account.
    let (tx, entries) = build(&[returned.clone(), controller_back.clone(), payment.clone(), returned.clone()]);
    assert_rejected(&tx, &entries, 0);

    // A successor that is not an account: the ID on another script.
    for script in [controller.script(&kit), kit.framework().address_script(account.id).unwrap(), ordinary_script()] {
        let other = TransactionOutput::with_covenant(RESERVE, script, Some(CovenantBinding::new(0, account.id)));
        let (tx, entries) = build(&[other, controller_back.clone(), payment.clone()]);
        assert_rejected(&tx, &entries, 0);
    }
}

#[test]
fn the_account_holds_what_its_witness_names_and_never_zero() {
    let kit = kit();
    let (account, first) = open_account(&kit, 0x61);
    let second = open_controller(&kit, 0x62);

    // Beside its controller the account takes whatever ID its witness
    // gives. Whether that may happen is for the controller to say, and an
    // open controller says nothing.
    let (tx, entries) = spend(&kit, &account, &first, Some(second.id), &[], &[]);
    assert_accepted(&tx, &entries);
    let moved = account.successor(&AccountState::naming(second.id), &tx, 0).unwrap();
    moved.check(kit.framework()).unwrap();
    assert_eq!(moved.id, account.id);

    // From then on it follows the second controller, and not the first.
    let (tx, entries) = spend(&kit, &moved, &second, None, &[], &[]);
    assert_accepted(&tx, &entries);
    let left = first.successor(&spend(&kit, &account, &first, Some(second.id), &[], &[]).0);
    let (tx, entries) = raw(
        &[Extra::account(&kit, &moved, moved.state.controller), Extra::controller(&left)],
        &[account_output(&kit, &moved, &moved.state, RESERVE, 0), controller_output(&kit, &left, 1)],
    );
    assert_rejected(&tx, &entries, 0);

    // The witness and the output must agree: the script rebuilds its
    // successor from the argument.
    let (tx, entries) = raw(
        &[Extra::account(&kit, &account, first.id.as_bytes()), Extra::controller(&first)],
        &[account_output(&kit, &account, &AccountState::naming(second.id), RESERVE, 0), controller_output(&kit, &first, 1)],
    );
    assert_rejected(&tx, &entries, 0);

    // Zero is the covenant ID of every ordinary coin. An account that named
    // it would follow any coin at all.
    let zero = AccountState { controller: [0; 32] };
    let (tx, entries) = raw(
        &[Extra::account(&kit, &account, [0; 32]), Extra::controller(&first)],
        &[account_output(&kit, &account, &zero, RESERVE, 0), controller_output(&kit, &first, 1)],
    );
    assert_rejected(&tx, &entries, 0);
    assert!(account.next(Some(Hash::default())).is_err());
}

#[test]
fn an_account_that_names_itself_is_frozen() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x71);
    let coin = deposit(&kit, account.id, 0x72, 5 * KAS);

    // The library refuses to build it.
    assert_eq!(account.next(Some(account.id)).unwrap_err().to_string(), "an account does not name itself");

    // The script does not: the account's own ID is a nonzero ID like any
    // other.
    let own = AccountState::naming(account.id);
    let (tx, entries) = raw(
        &[Extra::account(&kit, &account, account.id.as_bytes()), Extra::controller(&controller)],
        &[account_output(&kit, &account, &own, RESERVE, 0), controller_output(&kit, &controller, 1)],
    );
    assert_accepted(&tx, &entries);
    let frozen = kaa_account::Account { id: account.id, coin: Coin::from_output(&tx, 0).unwrap(), state: own };
    let left = controller.successor(&tx);

    // It asks for itself at the input right after it. No transaction has
    // one output twice, so nothing spends it again: not its old
    // controller, not an ordinary coin, at input 0 or behind another
    // input.
    for beside in [Extra::controller(&left), Extra::ordinary(ordinary_coin(0x73, KAS))] {
        let (tx, entries) = raw(
            &[Extra::account(&kit, &frozen, frozen.state.controller), beside.clone(), Extra::address(&kit, account.id, coin.clone())],
            &[account_output(&kit, &frozen, &frozen.state, RESERVE, 0), TransactionOutput::new(5 * KAS, ordinary_script())],
        );
        assert_rejected(&tx, &entries, 0);
        let (tx, entries) = raw(
            &[
                Extra::ordinary(ordinary_coin(0x75, KAS)),
                Extra::account(&kit, &frozen, frozen.state.controller),
                beside,
                Extra::address(&kit, account.id, coin.clone()),
            ],
            &[
                TransactionOutput::new(KAS - FEE, ordinary_script()),
                account_output(&kit, &frozen, &frozen.state, RESERVE, 1),
                TransactionOutput::new(5 * KAS, ordinary_script()),
            ],
        );
        assert_rejected(&tx, &entries, 1);
    }

    // A stranger opens a controller, which anybody can, puts it right
    // after the account and writes its ID into the account's witness.
    // The account never named it, and still asks for its own ID.
    let front = open_controller(&kit, 0x76);
    let (tx, entries) = raw(
        &[
            Extra::account(&kit, &frozen, front.id.as_bytes()),
            Extra::controller(&front),
            Extra::address(&kit, account.id, coin.clone()),
        ],
        &[
            account_output(&kit, &frozen, &AccountState::naming(front.id), RESERVE, 0),
            controller_output(&kit, &front, 1),
            TransactionOutput::new(5 * KAS - FEE, ordinary_script()),
        ],
    );
    assert_rejected(&tx, &entries, 0);

    // Frozen is not open. The coin stays where it is.
    let (tx, entries) = raw(
        &[Extra::ordinary(ordinary_coin(0x74, KAS)), Extra::address(&kit, account.id, coin)],
        &[TransactionOutput::new(6 * KAS - FEE, ordinary_script())],
    );
    assert_rejected(&tx, &entries, 1);
}
