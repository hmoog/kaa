//! The account: what its one script enforces, whatever its controller is.
//!
//! Every controller here is an open controller, a test fixture that checks nothing. So each refusal
//! below is the account's own.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Close, Keep},
    CallerRef,
};
use kaa_devkit_wallet::{AccountExt, Coin, Live, P2sh, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutput},
};
use kaspa_txscript::{
    opcodes::codes::{OpDrop, OpFalse, OpNop, OpPushData1},
    pay_to_script_hash_script,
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
    assert_eq!(account.state, kit.framework.account(controller.id).unwrap());
    assert_eq!(account.coin.utxo.amount, RESERVE);
    account.check().unwrap();

    // The same funding with another outpoint is another account.
    let other = kit.open_account(0x12, controller.id);
    assert_ne!(other.id, account.id);
    assert_eq!(other.state, account.state);
}

#[test]
fn genesis_verification_rejects_wrong_state_and_ambiguous_lineages() {
    let kit = kit();
    let controller = open_controller(&kit, 0x11);
    let opening = account_genesis(&kit, 0x11, controller.id);
    let account = kit.framework.account(controller.id).unwrap().verify_genesis(&opening).unwrap();

    // The account names another controller than the verifier expects.
    let other = open_controller(&kit, 0x12);
    assert!(kit.framework.account(other.id).unwrap().verify_genesis(&opening).is_err());
    // An account names an output. Zero is the covenant ID of every coin, and the library makes no
    // account that names it.
    assert!(kit.framework.account(Hash::default()).is_err());

    // A second output under the same ID: the lineage would not be a singleton, and "an input with
    // the account's ID" would not be one output.
    let mut twins = opening.clone();
    twins.outputs.push(twins.outputs[0].clone());
    twins.finalize();
    assert!(kit.framework.account(controller.id).unwrap().verify_genesis(&twins).is_err());

    // The ID commits to the output it starts with.
    let mut richer = opening.clone();
    richer.outputs[0].value += 1;
    richer.finalize();
    assert!(kit.framework.account(controller.id).unwrap().verify_genesis(&richer).is_err());

    // A controller's genesis is no account.
    let not_an_account = kit
        .launch(
            &Coin::funding(0x14, 1, RESERVE + FEE),
            InputSigScript::ordinary(),
            controller.script_public_key(&kit),
            RESERVE,
            &[],
        )
        .unwrap();
    assert!(kit.framework.account(controller.id).unwrap().verify_genesis(&not_an_account).is_err());

    // Ordinary change beside the account is fine.
    let change = [pay(KAS)];
    let with_change = kit
        .launch_account(
            &Coin::funding(0x15, 3, RESERVE + KAS + FEE),
            InputSigScript::ordinary(),
            &kit.framework.account(controller.id).unwrap(),
            RESERVE,
            &change,
        )
        .unwrap();
    let second =
        kit.framework.account(controller.id).unwrap().verify_genesis(&with_change).unwrap();
    assert_ne!(second.id, account.id);
}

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
    let (tx, entries) = spend(&kit, &next, &controller.successor(&tx), Keep, &[], &[]);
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
    let fee = Extra::ordinary(Coin::ordinary(0x32, KAS));
    let (tx, entries) = raw(
        &[Extra::account(&account, Keep), fee],
        &[returned.clone(), TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary())],
    );
    assert_rejected(&tx, &entries, 0);

    // Beside another open controller that receives the reference to the account. A controller is
    // one output, known by its ID. Its script is not what the account names.
    let stranger = open_controller(&kit, 0x33);
    assert_eq!(
        stranger.script_public_key(&kit) == controller.script_public_key(&kit),
        stranger.tag == controller.tag
    );
    let (tx, entries) = raw(
        &[Extra::account(&account, Keep), Extra::controller(&stranger)],
        &[returned, controller_output(&kit, &stranger, 1)],
    );
    assert_rejected(&tx, &entries, 0);
    tx.assert_passes(&entries, 1);
}

#[test]
fn the_controller_receives_the_reference_to_the_account() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x34);
    let elsewhere = open_controller(&kit, 0x35);
    let moved = kit.framework.account(elsewhere.id).unwrap();
    // The account at input 0 beside `controller_input`, the input of its controller. The account
    // comes back naming `next`, or closes.
    let beside = |next: Option<&Account>, controller_input: Extra| {
        let (spent, back) = match next {
            Some(next) => (
                Extra::account(&account, ChangeController(next.controller)),
                vec![account_output(&account, next, RESERVE, 0)],
            ),
            None => (account_pushing(&account, vec![0x00]), vec![]),
        };
        let outputs = [back, vec![controller_output(&kit, &controller, 1)]].concat();
        raw(&[spent, controller_input], &outputs)
    };
    let carrying = |index: usize, changed: bool| {
        Extra::controller_asked(&controller, caller_at(index, changed))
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
    let honest = controller.signature_script_asked(caller_at(0, false));
    assert_eq!(honest[..3], [0x02, 0x01, 0x00]);
    let reworded = Extra {
        signature_script: [&[OpPushData1, 0x02, 0x01, 0x00][..], &honest[3..]].concat(),
        coin: controller.coin.clone(),
    };
    let (tx, entries) = beside(Some(&account.state), reworded);
    assert_rejected(&tx, &entries, 0);
    tx.assert_passes(&entries, 1);

    // The library says what the account asks.
    assert_eq!(account.state.caller_ref(0, Keep), Some(caller_at(0, false)));
    let same = ChangeController(account.state.controller);
    assert_eq!(account.state.caller_ref(0, same), Some(caller_at(0, false)));
    assert_eq!(
        account.state.caller_ref(3, ChangeController(elsewhere.id)),
        Some(caller_at(3, true))
    );
    assert_eq!(account.state.caller_ref(3, Close), Some(caller_at(3, true)));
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
    let coin = |tag: u8| Extra::ordinary(Coin::ordinary(tag, KAS));
    let change = || TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary());
    // The controller beside an account at input `index` that is only spent.
    let asked_by = |index: usize| Extra::controller_asked(&controller, caller_at(index, false));

    // Behind one ordinary coin and behind two, with its controller right after it and each
    // successor at the output of its input's index.
    let (tx, entries) = raw(
        &[coin(0x42), Extra::account(&account, Keep), asked_by(1)],
        &[
            change(),
            account_output(&account, &account.state, RESERVE, 1),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_accepted(&entries);
    let (tx, entries) = raw(
        &[coin(0x43), coin(0x44), Extra::account(&account, Keep), asked_by(2)],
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
        &[coin(0x45), Extra::account(&account, Keep), coin(0x46), asked_by(1)],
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
        &[asked_by(1), Extra::account(&account, Keep)],
        &[
            controller_output(&kit, &controller, 0),
            account_output(&account, &account.state, RESERVE, 1),
        ],
    );
    tx.assert_accepted(&entries);

    // The same inputs with a caller reference that names input 0, where the controller stands
    // itself.
    let (tx, entries) = raw(
        &[asked_by(0), Extra::account(&account, Keep)],
        &[
            controller_output(&kit, &controller, 0),
            account_output(&account, &account.state, RESERVE, 1),
        ],
    );
    assert_rejected(&tx, &entries, 1);

    // At input 1, with its successor at output 0 and the coin's change at output 1: the successor
    // is bound to input 1, wherever it stands.
    let (tx, entries) = raw(
        &[coin(0x47), Extra::account(&account, Keep), asked_by(1)],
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
        controller.script_public_key(&kit),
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
fn the_accounts_value_is_its_controllers_to_decide() {
    // The account's script says nothing about the value of its successor. Like the coins at the
    // address, that value goes where the controller lets it, and the controller here is an open
    // one: every input of each transaction below passes.
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x56);
    let coin = kit.deposit(account.id, 0x57, 5 * KAS);
    let (inputs, _) = honest(&kit, &account, &controller, std::slice::from_ref(&coin), &[]);
    let controller_back = controller_output(&kit, &controller, 1);

    // Less in the successor, down to one sompi: the rest leaves with the payment.
    for kept in [RESERVE - 1, 1] {
        let outputs = [
            account_output(&account, &account.state, kept, 0),
            controller_back.clone(),
            TransactionOutput::new(RESERVE - kept + 5 * KAS - FEE, ScriptPublicKey::ordinary()),
        ];
        let (tx, entries) = raw(&inputs, &outputs);
        tx.assert_accepted(&entries);
        assert_eq!(account.successor(&account.state, &tx).unwrap().coin.utxo.amount, kept);
    }

    // More in the successor: the coin's value is folded into the account's output.
    let folded = RESERVE + 5 * KAS - FEE;
    let outputs = [account_output(&account, &account.state, folded, 0), controller_back];
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_accepted(&entries);
    assert_eq!(account.successor(&account.state, &tx).unwrap().coin.utxo.amount, folded);
}

#[test]
fn the_account_holds_what_its_witness_names_and_never_zero() {
    let kit = kit();
    let (account, first) = open_account(&kit, 0x61);
    let second = open_controller(&kit, 0x62);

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
    let left =
        first.successor(&spend(&kit, &account, &first, ChangeController(second.id), &[], &[]).0);
    let (tx, entries) = raw(
        &[Extra::account(&moved, Keep), Extra::controller(&left)],
        &[account_output(&moved, &moved.state, RESERVE, 0), controller_output(&kit, &left, 1)],
    );
    assert_rejected(&tx, &entries, 0);

    // The witness and the output must agree: the script rebuilds its successor from the argument.
    let (tx, entries) = raw(
        &[Extra::account(&account, ChangeController(first.id)), Extra::controller(&first)],
        &[
            account_output(&account, &kit.framework.account(second.id).unwrap(), RESERVE, 0),
            controller_output(&kit, &first, 1),
        ],
    );
    assert_rejected(&tx, &entries, 0);

    // No input carries covenant ID zero, so an account that named it would be frozen. Naming zero
    // next closes the account instead, and a closed account has no successor.
    let (tx, entries) = raw(
        &[
            account_pushing(&account, naming(Hash::default())),
            Extra::controller_asked(&first, caller_at(0, true)),
        ],
        &[zero_output(account.id, 0), controller_output(&kit, &first, 1)],
    );
    assert_rejected(&tx, &entries, 0);
    assert!(account.next_account(ChangeController(Hash::default())).is_err());
}

#[test]
fn an_account_opened_naming_zero_is_frozen() {
    // The account's script guards every spend of an account and cannot guard the start: a script
    // does not run when its output is funded. Anybody can fund an account that names zero, and it
    // is frozen from its first transaction on. Zero is the covenant ID of no output, so it is spent
    // neither beside an ordinary coin nor beside a controller that receives the reference to it.
    // Nobody is robbed by that. Whoever relies on an account checks how it began, and the library
    // cannot even name this one: it refuses an account that names zero.
    let kit = kit();
    assert!(kit.framework.account(Hash::default()).is_err());
    let script = zero_output(Hash::from_bytes([1; 32]), 0).script_public_key;
    let funded = kit
        .launch(
            &Coin::funding(0x55, 3, RESERVE + FEE),
            InputSigScript::ordinary(),
            script.clone(),
            RESERVE,
            &[],
        )
        .unwrap();
    let (id, coin) = funded.verify_singleton_genesis(&script, "account").unwrap();
    let theirs = open_controller(&kit, 0x56);
    for beside in [
        Extra::ordinary(Coin::ordinary(0x57, KAS)),
        Extra::controller_asked(&theirs, caller_at(0, true)),
    ] {
        let (tx, entries) = raw(
            &[zero_pushing(coin.clone(), naming(theirs.id)), beside],
            &[
                TransactionOutput::with_covenant(
                    RESERVE,
                    kit.framework.account(theirs.id).unwrap().script_public_key(),
                    Some(CovenantBinding::new(0, id)),
                ),
                TransactionOutput::new(KAS - FEE, ScriptPublicKey::other()),
            ],
        );
        assert_rejected(&tx, &entries, 0);
    }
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
                account_pushing(&account, [push, next].concat()),
                Extra::controller_asked(&controller, caller_at(0, true)),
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

#[test]
fn an_account_that_names_itself_is_frozen() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x71);
    let coin = kit.deposit(account.id, 0x72, 5 * KAS);

    // The library refuses to build it.
    assert_eq!(
        account.next_account(ChangeController(account.id)).unwrap_err().to_string(),
        "an account does not name itself"
    );

    // The script does not: the account's own ID is a nonzero ID like any other.
    let own = kit.framework.account(account.id).unwrap();
    let (tx, entries) = raw(
        &[
            Extra::account(&account, ChangeController(account.id)),
            Extra::controller_asked(&controller, caller_at(0, true)),
        ],
        &[account_output(&account, &own, RESERVE, 0), controller_output(&kit, &controller, 1)],
    );
    tx.assert_accepted(&entries);
    let frozen = Live { id: account.id, coin: Coin::from_output(&tx, 0).unwrap(), state: own };
    let left = controller.successor(&tx);

    // It asks itself for the reference to it. Its own witness starts with the push of the
    // controller it names next, and a caller reference is the push of two bytes. So nothing spends
    // it again: not beside its old controller, not beside an ordinary coin, at input 0 or behind
    // another input.
    for beside in [Extra::controller(&left), Extra::ordinary(Coin::ordinary(0x73, KAS))] {
        let (tx, entries) = raw(
            &[
                Extra::account(&frozen, Keep),
                beside.clone(),
                Extra::address(&kit, account.id, coin.clone()),
            ],
            &[
                account_output(&frozen, &frozen.state, RESERVE, 0),
                TransactionOutput::new(5 * KAS, ScriptPublicKey::ordinary()),
            ],
        );
        assert_rejected(&tx, &entries, 0);
        let (tx, entries) = raw(
            &[
                Extra::ordinary(Coin::ordinary(0x75, KAS)),
                Extra::account(&frozen, Keep),
                beside,
                Extra::address(&kit, account.id, coin.clone()),
            ],
            &[
                TransactionOutput::new(KAS - FEE, ScriptPublicKey::ordinary()),
                account_output(&frozen, &frozen.state, RESERVE, 1),
                TransactionOutput::new(5 * KAS, ScriptPublicKey::ordinary()),
            ],
        );
        assert_rejected(&tx, &entries, 1);
    }

    // Its witness cannot start with the reference it asks for. Two bytes pushed in the place of the
    // next controller pass as the reference to input 0, changed, and are no covenant ID.
    let (tx, entries) = raw(
        &[
            account_pushing(&frozen, caller_at(0, true).script().to_vec()),
            Extra::address(&kit, account.id, coin.clone()),
        ],
        &[TransactionOutput::new(5 * KAS, ScriptPublicKey::ordinary())],
    );
    assert_rejected(&tx, &entries, 0);

    // A stranger opens a controller, which anybody can, spends it beside the account with the
    // reference to the account and writes its ID into the account's witness. The account never
    // named it, and still asks its own ID.
    let front = open_controller(&kit, 0x76);
    let (tx, entries) = raw(
        &[
            Extra::account(&frozen, ChangeController(front.id)),
            Extra::controller_asked(&front, caller_at(0, true)),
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

#[test]
fn an_account_answers_no_caller() {
    // An account is no controller. A caller reference is the push of two bytes. An account's
    // witness starts with the push of the controller it names next, 33 bytes, or with the empty
    // push that closes it, one byte. Two bytes in that place neither name a controller nor close,
    // whatever they hold. So an account whose name is the ID of an account finds nobody to ask.
    let kit = kit();
    let (named, controller) = open_account(&kit, 0x81);
    let namer = kit.open_account(0x82, named.id);
    let coin = kit.deposit(namer.id, 0x83, 5 * KAS);
    let kept = account_output(&namer, &namer.state, RESERVE, 0);
    let paid = TransactionOutput::new(5 * KAS - FEE, ScriptPublicKey::ordinary());

    // Beside the account it names, which is only spent beside its own controller. The naming
    // account is the one input that refuses.
    let (tx, entries) = raw(
        &[
            Extra::account(&namer, ChangeController(named.id)),
            Extra::account(&named, ChangeController(controller.id)),
            Extra::controller_asked(&controller, caller_at(1, false)),
            Extra::address(&kit, namer.id, coin.clone()),
        ],
        &[
            kept.clone(),
            account_output(&named, &named.state, RESERVE, 1),
            controller_output(&kit, &controller, 2),
            paid.clone(),
        ],
    );
    assert_rejected(&tx, &entries, 0);
    tx.assert_passes(&entries, 1);

    // Beside the account it names as that one closes. Its witness starts with the empty push, which
    // is no caller reference.
    let beside = |namer_spent: Extra, named_pushes: Vec<u8>, back: TransactionOutput| {
        raw(
            &[
                namer_spent,
                account_pushing(&named, named_pushes),
                Extra::controller_asked(&controller, caller_at(1, true)),
                Extra::address(&kit, namer.id, coin.clone()),
            ],
            &[back, controller_output(&kit, &controller, 2), paid.clone()],
        )
    };
    let (tx, entries) =
        beside(Extra::account(&namer, ChangeController(named.id)), vec![OpFalse], kept.clone());
    assert_rejected(&tx, &entries, 0);
    tx.assert_passes(&entries, 1);

    // The only way an account could answer: the two bytes of the reference to the namer where its
    // next controller stands. Then the naming account passes, since it reads the bytes it asks for,
    // and the account that is made to answer refuses. The reference to a namer that is only spent
    // reads as true, so it is taken for a controller, and is not 32 bytes. The reference to a namer
    // at input 0 that is changed is zero in two bytes. It reads as false and goes to the branch
    // that closes, which takes the empty push alone.
    let moved = kit.framework.account(controller.id).unwrap();
    for (changed, next, back) in [
        (false, named.id, kept.clone()),
        (true, controller.id, account_output(&namer, &moved, RESERVE, 0)),
    ] {
        let caller_ref = caller_at(0, changed).script().to_vec();
        let (tx, entries) =
            beside(Extra::account(&namer, ChangeController(next)), caller_ref, back);
        tx.assert_passes(&entries, 0);
        assert_rejected(&tx, &entries, 1);
    }
    assert_eq!(caller_at(0, true).script(), [0x02, 0x00, 0x00]);
}
