//! The account: what its one script enforces, whatever its controller is.
//!
//! Every controller here is an open controller, a test fixture that checks nothing. So each refusal
//! below is the account's own.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutput},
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
    assert_eq!(account.account, kit.framework.account(controller.id).unwrap());
    assert_eq!(account.coin.utxo.amount, RESERVE);
    account.check().unwrap();

    // The same funding with another outpoint is another account.
    let other = open_account_naming(&kit, 0x12, controller.id);
    assert_ne!(other.id, account.id);
    assert_eq!(other.account, account.account);
}

#[test]
fn genesis_verification_rejects_wrong_state_and_ambiguous_lineages() {
    let kit = kit();
    let controller = open_controller(&kit, 0x11);
    let opening = account_genesis(&kit, 0x11, controller.id);
    let account =
        AccountCoin::verify_genesis(&opening, &kit.framework.account(controller.id).unwrap())
            .unwrap();

    // The account names another controller than the verifier expects.
    let other = open_controller(&kit, 0x12);
    assert!(
        AccountCoin::verify_genesis(&opening, &kit.framework.account(other.id).unwrap()).is_err()
    );
    // An account names an output. Zero is the covenant ID of every coin, and the library makes no
    // account that names it.
    assert!(kit.framework.account(Hash::default()).is_err());

    // A second output under the same ID: the lineage would not be a singleton, and "an input with
    // the account's ID" would not be one output.
    let mut twins = opening.clone();
    twins.outputs.push(twins.outputs[0].clone());
    twins.finalize();
    assert!(
        AccountCoin::verify_genesis(&twins, &kit.framework.account(controller.id).unwrap())
            .is_err()
    );

    // The ID commits to the output it starts with.
    let mut richer = opening.clone();
    richer.outputs[0].value += 1;
    richer.finalize();
    assert!(
        AccountCoin::verify_genesis(&richer, &kit.framework.account(controller.id).unwrap())
            .is_err()
    );

    // A controller's genesis is no account.
    let not_an_account = kit
        .launch(
            &Coin::funding(0x14, 1, RESERVE + FEE),
            InputSigScript::ordinary(),
            OPEN,
            controller.state(),
            RESERVE,
            &[],
        )
        .unwrap();
    assert!(
        AccountCoin::verify_genesis(
            &not_an_account,
            &kit.framework.account(controller.id).unwrap()
        )
        .is_err()
    );

    // Ordinary change beside the account is fine.
    let change = [pay(KAS)];
    let with_change = AccountCoin::genesis(
        &kit,
        &Coin::funding(0x15, 3, RESERVE + KAS + FEE),
        InputSigScript::ordinary(),
        &kit.framework.account(controller.id).unwrap(),
        RESERVE,
        &change,
    )
    .unwrap();
    let second =
        AccountCoin::verify_genesis(&with_change, &kit.framework.account(controller.id).unwrap())
            .unwrap();
    assert_ne!(second.id, account.id);
}

#[test]
fn the_account_is_spent_beside_the_controller_it_names_and_comes_back() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x21);

    let (tx, entries) = spend(&kit, &account, &controller, None, &[], &[]);
    tx.assert_accepted(&entries);

    // Output 0 continues the account: same ID, same state, same value.
    let next = account.successor(&account.account, &tx, 0).unwrap();
    assert_eq!(next.id, account.id);
    assert_eq!(next.coin.utxo.amount, account.coin.utxo.amount);
    assert_eq!(next.coin.utxo.script_public_key, account.coin.utxo.script_public_key);
    next.check().unwrap();

    // And again, from the successors.
    let (tx, entries) = spend(&kit, &next, &controller.successor(&tx), None, &[], &[]);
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
    let returned = account_output(&account, &account.account, RESERVE, 0);

    // Beside an ordinary coin.
    let fee = Extra::ordinary(Coin::ordinary(0x32, KAS));
    let (tx, entries) = raw(
        &[Extra::account(&account, account.account.controller), fee.clone()],
        &[returned.clone(), TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary())],
    );
    assert_rejected(&tx, &entries, 0);

    // Beside another open controller. A controller is one output, known by its ID. Its script is
    // not what the account names.
    let stranger = open_controller(&kit, 0x33);
    assert_eq!(stranger.script(&kit) == controller.script(&kit), stranger.tag == controller.tag);
    let (tx, entries) = raw(
        &[Extra::account(&account, account.account.controller), Extra::controller(&stranger)],
        &[returned.clone(), controller_output(&kit, &stranger, 1)],
    );
    assert_rejected(&tx, &entries, 0);
    tx.assert_passes(&entries, 1);

    // With its controller in the transaction, but not right after it.
    let (tx, entries) = raw(
        &[
            Extra::account(&account, account.account.controller),
            fee,
            Extra::controller(&controller),
        ],
        &[
            returned,
            TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
            controller_output(&kit, &controller, 2),
        ],
    );
    assert_rejected(&tx, &entries, 0);

    // With its controller right before it.
    let (tx, entries) = raw(
        &[Extra::controller(&controller), Extra::account(&account, account.account.controller)],
        &[
            controller_output(&kit, &controller, 0),
            account_output(&account, &account.account, RESERVE, 1),
        ],
    );
    assert_rejected(&tx, &entries, 1);
}

#[test]
fn the_account_stands_at_any_input_with_its_controller_right_after_it() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x41);
    let coin = |tag: u8| Extra::ordinary(Coin::ordinary(tag, KAS));
    let change = || TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary());

    // Behind one ordinary coin and behind two, with its controller right after it and each
    // successor at the output of its input's index.
    let (tx, entries) = raw(
        &[
            coin(0x42),
            Extra::account(&account, account.account.controller),
            Extra::controller(&controller),
        ],
        &[
            change(),
            account_output(&account, &account.account, RESERVE, 1),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_accepted(&entries);
    let (tx, entries) = raw(
        &[
            coin(0x43),
            coin(0x44),
            Extra::account(&account, account.account.controller),
            Extra::controller(&controller),
        ],
        &[
            change(),
            change(),
            account_output(&account, &account.account, RESERVE, 2),
            controller_output(&kit, &controller, 3),
        ],
    );
    tx.assert_accepted(&entries);
    let next = account.successor(&account.account, &tx, 2).unwrap();
    next.check().unwrap();

    // A coin between the account and its controller.
    let (tx, entries) = raw(
        &[
            coin(0x45),
            Extra::account(&account, account.account.controller),
            coin(0x46),
            Extra::controller(&controller),
        ],
        &[
            change(),
            account_output(&account, &account.account, RESERVE, 1),
            change(),
            controller_output(&kit, &controller, 3),
        ],
    );
    assert_rejected(&tx, &entries, 1);

    // The account as the last input: there is no input after it.
    let (tx, entries) = raw(
        &[Extra::controller(&controller), Extra::account(&account, account.account.controller)],
        &[
            controller_output(&kit, &controller, 0),
            account_output(&account, &account.account, RESERVE, 1),
        ],
    );
    assert_rejected(&tx, &entries, 1);

    // At input 1, with its successor at output 0 and the coin's change at output 1: the successor
    // is bound to input 1, wherever it stands.
    let (tx, entries) = raw(
        &[
            coin(0x47),
            Extra::account(&account, account.account.controller),
            Extra::controller(&controller),
        ],
        &[
            account_output(&account, &account.account, RESERVE, 1),
            change(),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_accepted(&entries);
    assert_eq!(account.successor(&account.account, &tx, 1).unwrap().coin.outpoint.index, 0);
}

#[test]
fn the_account_comes_back_as_one_output_bound_to_it_with_its_value() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x51);
    let coin = kit.deposit(account.id, 0x52, 5 * KAS);
    let build = |outputs: &[TransactionOutput]| {
        let (inputs, _) = honest(&kit, &account, &controller, std::slice::from_ref(&coin), &[]);
        raw(&inputs, outputs)
    };
    let returned = account_output(&account, &account.account, RESERVE, 0);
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
        assert_eq!(account.successor(&account.account, &tx, 0).unwrap().coin.outpoint.index, at);
    }

    // The reserve changed, in either direction.
    for value in [RESERVE - 1, RESERVE + 1, 1] {
        let changed = account_output(&account, &account.account, value, 0);
        let (tx, entries) = build(&[changed, controller_back.clone(), payment.clone()]);
        assert_rejected(&tx, &entries, 0);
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
        controller.script(&kit),
        kit.framework.address(account.id).unwrap().script_public_key(),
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
    let second = open_controller(&kit, 0x62);

    // Beside its controller the account takes whatever ID its witness gives. Whether that may
    // happen is for the controller to say, and an open controller says nothing.
    let (tx, entries) = spend(&kit, &account, &first, Some(second.id), &[], &[]);
    tx.assert_accepted(&entries);
    let moved = account.successor(&account.next_account(second.id).unwrap(), &tx, 0).unwrap();
    moved.check().unwrap();
    assert_eq!(moved.id, account.id);

    // From then on it follows the second controller, and not the first.
    let (tx, entries) = spend(&kit, &moved, &second, None, &[], &[]);
    tx.assert_accepted(&entries);
    let left = first.successor(&spend(&kit, &account, &first, Some(second.id), &[], &[]).0);
    let (tx, entries) = raw(
        &[Extra::account(&moved, moved.account.controller), Extra::controller(&left)],
        &[account_output(&moved, &moved.account, RESERVE, 0), controller_output(&kit, &left, 1)],
    );
    assert_rejected(&tx, &entries, 0);

    // The witness and the output must agree: the script rebuilds its successor from the argument.
    let (tx, entries) = raw(
        &[Extra::account(&account, first.id), Extra::controller(&first)],
        &[
            account_output(&account, &kit.framework.account(second.id).unwrap(), RESERVE, 0),
            controller_output(&kit, &first, 1),
        ],
    );
    assert_rejected(&tx, &entries, 0);

    // Zero is the covenant ID of every ordinary coin. An account that named it would follow any
    // coin at all.
    let (tx, entries) = raw(
        &[account_pushing(&account, naming(Hash::default())), Extra::controller(&first)],
        &[zero_output(&kit, account.id, 0), controller_output(&kit, &first, 1)],
    );
    assert_rejected(&tx, &entries, 0);
    assert!(account.next_account(Hash::default()).is_err());
}

#[test]
fn an_account_that_names_itself_is_frozen() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x71);
    let coin = kit.deposit(account.id, 0x72, 5 * KAS);

    // The library refuses to build it.
    assert_eq!(
        account.next_account(account.id).unwrap_err().to_string(),
        "an account does not name itself"
    );

    // The script does not: the account's own ID is a nonzero ID like any other.
    let own = kit.framework.account(account.id).unwrap();
    let (tx, entries) = raw(
        &[Extra::account(&account, account.id), Extra::controller(&controller)],
        &[account_output(&account, &own, RESERVE, 0), controller_output(&kit, &controller, 1)],
    );
    tx.assert_accepted(&entries);
    let frozen =
        AccountCoin { id: account.id, coin: Coin::from_output(&tx, 0).unwrap(), account: own };
    let left = controller.successor(&tx);

    // It asks for itself at the input right after it. No transaction has one output twice, so
    // nothing spends it again: not its old controller, not an ordinary coin, at input 0 or behind
    // another input.
    for beside in [Extra::controller(&left), Extra::ordinary(Coin::ordinary(0x73, KAS))] {
        let (tx, entries) = raw(
            &[
                Extra::account(&frozen, frozen.account.controller),
                beside.clone(),
                Extra::address(&kit, account.id, coin.clone()),
            ],
            &[
                account_output(&frozen, &frozen.account, RESERVE, 0),
                TransactionOutput::new(5 * KAS, ScriptPublicKey::ordinary()),
            ],
        );
        assert_rejected(&tx, &entries, 0);
        let (tx, entries) = raw(
            &[
                Extra::ordinary(Coin::ordinary(0x75, KAS)),
                Extra::account(&frozen, frozen.account.controller),
                beside,
                Extra::address(&kit, account.id, coin.clone()),
            ],
            &[
                TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
                account_output(&frozen, &frozen.account, RESERVE, 1),
                TransactionOutput::new(5 * KAS, ScriptPublicKey::ordinary()),
            ],
        );
        assert_rejected(&tx, &entries, 1);
    }

    // A stranger opens a controller, which anybody can, puts it right after the account and writes
    // its ID into the account's witness. The account never named it, and still asks for its own ID.
    let front = open_controller(&kit, 0x76);
    let (tx, entries) = raw(
        &[
            Extra::account(&frozen, front.id),
            Extra::controller(&front),
            Extra::address(&kit, account.id, coin.clone()),
        ],
        &[
            account_output(&frozen, &kit.framework.account(front.id).unwrap(), RESERVE, 0),
            controller_output(&kit, &front, 1),
            TransactionOutput::new(5 * KAS - FEE, ScriptPublicKey::ordinary()),
        ],
    );
    assert_rejected(&tx, &entries, 0);

    // Frozen is not open. The coin stays where it is.
    let (tx, entries) = raw(
        &[Extra::ordinary(Coin::ordinary(0x74, KAS)), Extra::address(&kit, account.id, coin)],
        &[TransactionOutput::new(6 * KAS - FEE, ScriptPublicKey::ordinary())],
    );
    assert_rejected(&tx, &entries, 1);
}
