//! Every controller answers the one caller its witness names: attempts to get around it.
//!
//! No script says where an input stands. The account finds the controller it names by its covenant
//! ID and requires that its witness start with the reference to the account: the input the account
//! stands at, and whether the account is changed or only spent. A recovery policy asks the
//! controller it names the same way. So each controller reads what its caller does, wherever the
//! two stand, and a controller's witness starts with one caller reference: it answers one caller in
//! a transaction.
//!
//! The tests below lay out the inputs of a payment in every order, with the outputs in each
//! rotation forwards and backwards, run the inputs, and compare which inputs refuse with what the
//! rules say: nothing refuses a payment, and a level on its spend path refuses whenever its caller
//! is changed. They do the same for a payment by the key chain of a second level. Then they show
//! what one caller reference per controller rules out: one key chain that two recovery policies
//! name does not act for both accounts in one transaction, whatever the second one would have it
//! do.
//!
//! The caller references are covered by no signature and read by no sigscheme, so each sweep writes
//! them as the library would, for where each caller stands. A reference that says less than its
//! caller does is refused by that caller (`the_key_chain_that_spends_cannot_move_the_account` in
//! `tests/signed_paths.rs`).
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node. Every key is a public test value.

mod keys;

use std::collections::BTreeMap;

use argent_runtime::ArtifactValue;
use kaa_core_account::{Account, AccountOperation::ChangeController};
use kaa_core_devkit::{
    AccountExt, Coin, Controller, Error as DevkitError, Live, P2sh, Policy, PolicyCall,
};
use kaa_examples_policy_recovery_contract::{Recovery, RecoveryPolicy};
use kaa_examples_policy_recovery_testing::*;
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput, UtxoEntry},
};
use keys::{Keys, Level, agreeing, repaired};

// ---------------------------------------------------------------------------
// Every order
// ---------------------------------------------------------------------------

/// The inputs whose own scripts refuse `tx`, of every input but `unrun`. Each refusal must be a
/// failed rule of that script, not a malformed transaction.
fn refusing_but(tx: &Transaction, entries: &[UtxoEntry], unrun: Option<usize>) -> Vec<usize> {
    tx.assert_well_bound(entries);
    let refusing: Vec<usize> = (0..entries.len())
        .filter(|index| Some(*index) != unrun && tx.run(entries, *index).is_err())
        .collect();
    for index in &refusing {
        tx.assert_rejected(entries, *index);
    }
    refusing
}

/// The inputs whose own scripts refuse `tx`.
fn refusing(tx: &Transaction, entries: &[UtxoEntry]) -> Vec<usize> {
    refusing_but(tx, entries, None)
}

/// What a sweep found: in how many layouts every input that ran passes, of how many.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    layouts: usize,
    accepted: usize,
}

/// Each rotation of `n` outputs, forwards and backwards: twice `n` orders, the builder's own among
/// them, in which each output stands at every index.
fn rotations(n: usize) -> Vec<Vec<usize>> {
    let mut all = vec![];
    for shift in 0..n {
        let rotated: Vec<usize> = (0..n).map(|at| (at + shift) % n).collect();
        all.push(rotated.iter().rev().copied().collect());
        all.push(rotated);
    }
    all
}

/// Lay out `parts` parts in every order. `part(which, place)` is part `which`, where `place` says
/// at which input each part stands: its successor is bound to its own input and stands at the
/// output of that index, and its witness starts with the reference to its caller where that one
/// stands. Part `sigscheme` is a key chain, and `sign` writes its witness over the finished
/// transaction. Every input runs, and the inputs that refuse must be where the parts of `refused`
/// stand.
///
/// Then the same inputs run with their outputs in each other order of `outputs`, each output still
/// bound to its input. There the key chain signs nothing anew and its input does not run: no other
/// script reads more of its witness than the caller reference it starts with, and what it checks is
/// its own signature over the whole transaction. Every other input runs, and the same inputs must
/// refuse.
fn sweep(
    parts: usize,
    sigscheme: usize,
    refused: &[usize],
    outputs: Vec<Vec<usize>>,
    part: impl Fn(usize, &[usize]) -> (Input, TransactionOutput),
    sign: impl Fn(&mut Transaction, &[UtxoEntry], &[usize]),
) -> Tally {
    let mut tally = Tally::default();
    let shuffles: Vec<Vec<usize>> = outputs
        .into_iter()
        .filter(|order| order.iter().enumerate().any(|(at, output)| at != *output))
        .collect();
    assert!(!refused.contains(&sigscheme));
    for order in orders(parts) {
        let mut place = vec![0; parts];
        for (at, which) in order.iter().enumerate() {
            place[*which] = at;
        }
        let layout = Layout::paired(order.iter().map(|which| part(*which, &place)).collect());
        let mut expected: Vec<usize> = refused.iter().map(|which| place[*which]).collect();
        expected.sort();

        let (mut tx, entries) = layout.build();
        sign(&mut tx, &entries, &place);
        assert_eq!(refusing(&tx, &entries), expected, "inputs in the order {order:?}");
        tally.layouts += 1;
        tally.accepted += usize::from(expected.is_empty());
        let signed = tx.inputs[place[sigscheme]].signature_script.clone();

        for shuffle in &shuffles {
            let outputs = shuffle.iter().map(|output| layout.outputs[*output].clone()).collect();
            let (mut tx, entries) = Layout { inputs: layout.inputs.clone(), outputs }.build();
            // The key chain keeps the witness signed above, which starts with the reference its
            // caller reads.
            tx.inputs[place[sigscheme]].signature_script = signed.clone();
            tx.finalize();
            let refused = refusing_but(&tx, &entries, Some(place[sigscheme]));
            assert_eq!(
                refused, expected,
                "inputs in the order {order:?}, outputs in the order {shuffle:?}"
            );
            tally.layouts += 1;
            tally.accepted += usize::from(refused.is_empty());
        }
    }
    tally
}

/// The account's input, and its successor at the output of input `at`: as it is, or naming
/// `elsewhere`.
fn account_at(
    account: &Live<Account>,
    elsewhere: Option<Hash>,
    at: usize,
) -> (Input, TransactionOutput) {
    let state = match elsewhere {
        Some(controller) => Account::try_new(controller).unwrap(),
        None => account.state,
    };
    (
        Input::account(account, ChangeController(state.controller)),
        account.successor_output(&state, at).unwrap(),
    )
}

/// The coin at the account's address, and its value less the fee back at the account's address.
fn coin_back(account: &Live<Account>, coin: &Coin) -> (Input, TransactionOutput) {
    let change = change_at(account.id, coin.utxo.amount - FEE);
    (Input::address(account.id, coin.clone()), change)
}

// ---------------------------------------------------------------------------
// Two levels with a key chain at each
// ---------------------------------------------------------------------------

/// An account behind two levels with a key chain at each, and a third key chain that the second
/// level names for recovery. The account holds one coin of 10 KAS. `theirs` is a key chain nobody
/// names: where a thief would move the account.
struct Chained {
    first: Level,
    second: Level,
    account: Live<Account>,
    coin: Coin,
    theirs: Keys,
}

fn chained(tag: u8) -> Chained {
    let last = Keys::open(tag + 0x20);
    let second = Level::open(tag + 0x10, Recovery::Controller(last.id()));
    let first = Level::open(tag, Recovery::Controller(second.controller.id));
    let account = fund_account(tag, first.controller.id);
    let coin = deposit(account.id, tag, 10 * KAS);
    let theirs = Keys::open(tag + 0x30);
    Chained { first, second, account, coin, theirs }
}

/// What a sweep changes beside the payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Nothing,
    /// The account comes back naming the thief's key chain.
    Account,
    /// The first level comes back naming the thief's key chain for spending.
    FirstLevel,
}

impl Chained {
    /// `level` on its spend path at input `at`, beside the caller that `caller_ref` names.
    fn agreeing(
        &self,
        level: &Level,
        at: usize,
        caller_ref: kaa_core_account::CallerRef,
    ) -> (Input, TransactionOutput) {
        (
            Input::spending_asked(&level.controller, caller_ref),
            level.controller.back(&level.controller.state, at),
        )
    }

    /// The first level on its recovery path at input `at`, beside the caller that `caller_ref`
    /// names: coming back as it is, or naming `theirs` for spending.
    fn first_passing(
        &self,
        taken: bool,
        at: usize,
        caller_ref: kaa_core_account::CallerRef,
    ) -> (Input, TransactionOutput) {
        let controller = &self.first.controller;
        let next = match taken {
            true => RecoveryPolicy { spend: self.theirs.id(), ..controller.state },
            false => controller.state,
        };
        (Input::recovering_asked(controller, &next, caller_ref), controller.back(&next, at))
    }

    fn account_at(&self, at: usize, moved: bool) -> (Input, TransactionOutput) {
        account_at(&self.account, moved.then(|| self.theirs.id()), at)
    }
}

#[test]
fn wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account() {
    // The account, the first level on its spend path, its key chain, a coin that pays the fee and
    // comes back as change to its own script, and the coin paid out in full. 120 orders of the
    // inputs, each with the outputs in the 10 orders of [`rotations`], with the account as it was
    // and moved to a key chain of the thief's. The key chain signs exactly each transaction with
    // the outputs in the builder's order, for the account where it stands.
    //
    // With the account as it was, every one of the 1,200 layouts passes: no input cares where
    // another stands. With the account moved, the account asks its controller about a change, and
    // the first level's spend path refuses in every one of them. (All 120 orders of the outputs
    // take ten minutes of a debug build here. That a payment behind this controller passes in every
    // order of its outputs is `every_order_of_the_outputs_of_a_payment_and_of_a_repair_passes` in
    // kaa-examples-sigscheme-schnorr-masked-contract.)
    let scene = chained(0x10);
    let run = |moved: bool| {
        let part = |which: usize, place: &[usize]| match which {
            0 => scene.account_at(place[0], moved),
            1 => scene.agreeing(&scene.first, place[1], caller_at(place[0], moved)),
            2 => scene.first.keys.by_hand(place[2]),
            3 => payer(),
            _ => (Input::address(scene.account.id, scene.coin.clone()), pay(10 * KAS - FEE)),
        };
        let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
            let caller_ref = caller_at(place[1], false);
            scene.first.keys.sign_exactly(tx, entries, place[2], caller_ref);
        };
        let refused: &[usize] = if moved { &[1] } else { &[] };
        sweep(5, 2, refused, rotations(5), part, sign)
    };
    assert_eq!(run(false), Tally { layouts: 1_200, accepted: 1_200 });
    assert_eq!(run(true), Tally { layouts: 1_200, accepted: 0 });
}

#[test]
fn wherever_the_inputs_stand_the_key_chain_of_a_lower_level_pays_and_changes_nothing() {
    // The account, the first level on its recovery path, the second level on its spend path, its
    // key chain, and the coin with its change back at the account's address. 120 orders of the
    // inputs, each with the outputs in the 10 orders of [`rotations`]. The second level's key chain
    // signs exactly each transaction with the outputs in the builder's order.
    //
    // With nothing changed, every layout passes: the key chain of a lower level pays. With the
    // account moved, or with the first level coming back naming the thief's key chain, the first
    // level asks the second about a change, and the second level's spend path refuses in every
    // layout.
    let scene = chained(0x20);
    let run = |change: Change| {
        let moved = change == Change::Account;
        let asks_change = change != Change::Nothing;
        let part = |which: usize, place: &[usize]| match which {
            0 => scene.account_at(place[0], moved),
            1 => scene.first_passing(
                change == Change::FirstLevel,
                place[1],
                caller_at(place[0], moved),
            ),
            2 => scene.agreeing(&scene.second, place[2], caller_at(place[1], asks_change)),
            3 => scene.second.keys.by_hand(place[3]),
            _ => coin_back(&scene.account, &scene.coin),
        };
        let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
            let caller_ref = caller_at(place[2], false);
            scene.second.keys.sign_exactly(tx, entries, place[3], caller_ref);
        };
        let refused: &[usize] = if asks_change { &[2] } else { &[] };
        sweep(5, 3, refused, rotations(5), part, sign)
    };
    assert_eq!(run(Change::Nothing), Tally { layouts: 1_200, accepted: 1_200 });
    assert_eq!(run(Change::Account), Tally { layouts: 1_200, accepted: 0 });
    assert_eq!(run(Change::FirstLevel), Tally { layouts: 1_200, accepted: 0 });
}

// ---------------------------------------------------------------------------
// One key chain behind two recovery policies
// ---------------------------------------------------------------------------

/// An account dressed up as a policy: what a caller who does not name an account would write to put
/// it in a transaction. Its script is the account's, and its one way through is the account's own
/// witness, which leaves it holding another account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Disguised(Account);

impl Controller for Disguised {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        BTreeMap::new()
    }

    fn script_public_key(&self) -> kaa_core_devkit::Result<ScriptPublicKey> {
        Ok(self.0.script_public_key())
    }

    fn signature_script_after_caller_ref(
        &self,
        _entry: &str,
        args: &[ArtifactValue],
    ) -> kaa_core_devkit::Result<Vec<u8>> {
        // An account's witness starts with no caller reference: all of it is the rest.
        match args {
            [ArtifactValue::Bytes(witness)] => Ok(witness.clone()),
            _ => unreachable!("the disguise hands over the account's witness"),
        }
    }

    const ACTOR: &'static str = "";
    const ARTIFACT: &'static str = "";
}

impl Policy for Disguised {
    fn entry(_next: &Account) -> &'static str {
        ""
    }

    fn arguments(&self, next: &Account) -> kaa_core_devkit::Result<Vec<ArtifactValue>> {
        let witness = self.0.signature_script(ChangeController(next.controller));
        Ok(vec![ArtifactValue::Bytes(witness.to_vec())])
    }

    fn next_state(&self, next: &Account) -> Self {
        Self(*next)
    }

    fn asks(&self, next: &Account) -> kaa_core_devkit::Result<Hash> {
        Ok(next.controller)
    }

    fn answers_change(_next: &Account) -> bool {
        true
    }

    fn names(&self) -> Vec<Hash> {
        vec![]
    }

    type Call = Account;
}

/// `account` handed to a signing library as a policy, coming back holding `next`.
fn as_policy(account: &Live<Account>, next: &Account) -> PolicyCall {
    let disguised =
        Live { id: account.id, coin: account.coin.clone(), state: Disguised(account.state) };
    disguised.call(*next).unwrap()
}

#[test]
fn one_key_chain_answers_one_caller_in_a_transaction() {
    // Two accounts, each behind a recovery policy of its own, and both controllers name one key
    // chain for spending. Each controller requires that the key chain's witness start with the
    // reference to its own input, and that witness starts with one caller reference. So the key
    // chain answers one of the two, the other controller refuses, and nothing else does: one
    // signature does not spend from both accounts.
    let spending = Keys::open(0x50);
    let rescue = Keys::open(0x58);
    let first_controller = open_policy(0x50, spending.id(), Recovery::Controller(rescue.id()));
    let second_controller = open_policy(0x51, spending.id(), Recovery::Controller(rescue.id()));
    let first = fund_account(0x50, first_controller.id);
    let second = fund_account(0x51, second_controller.id);
    let first_coin = deposit(first.id, 0x50, 10 * KAS);
    let second_coin = deposit(second.id, 0x51, 10 * KAS);
    let agreeing = |controller: &Live<RecoveryPolicy>, at: usize| {
        (
            Input::spending_asked(controller, caller_at(at - 1, false)),
            controller.back(&controller.state, at),
        )
    };
    let both = || {
        Layout::paired(vec![
            account_at(&first, None, 0),
            agreeing(&first_controller, 1),
            account_at(&second, None, 2),
            agreeing(&second_controller, 3),
            spending.by_hand(4),
            (Input::address(first.id, first_coin.clone()), pay(10 * KAS - FEE)),
            (Input::address(second.id, second_coin.clone()), pay(10 * KAS - FEE)),
        ])
        .build()
    };
    for (answered, refusing) in [(1, 3), (3, 1)] {
        let (mut tx, entries) = both();
        spending.sign_exactly(&mut tx, &entries, 4, caller_at(answered, false));
        tx.assert_refused_by(&entries, &[refusing]);
    }

    // The signing library does not build it: a spend is of one account. Asked to pay from the first
    // account through both controllers, it refuses: the first controller asks for the key chain,
    // and the second stands after it. The second account handed over as a policy is an account the
    // spend does not name.
    let first_path = vec![keys::agreeing(&first_controller), keys::agreeing(&second_controller)];
    let plan = spending.plan(&first, first_path, vec![first_coin], vec![pay(20 * KAS - FEE)]);
    assert_refused!(plan.message(), DevkitError::PolicyAsksElsewhere(0));
    let smuggled = plan.clone().path(vec![
        plan.path[0].clone(),
        as_policy(&second, &second.state),
        plan.path[1].clone(),
    ]);
    assert_refused!(smuggled.message(), DevkitError::PolicyIsAccount(1));
}

#[test]
fn a_key_chain_named_for_recovery_by_a_second_controller_moves_no_second_account_in_a_payment_of_the_first()
 {
    // One key chain is named for spending by the first account's controller and for recovery by the
    // second account's. It is a master key for the second account: by itself it moves that account
    // to a key chain of the signer's choosing. In one transaction with a payment of the first
    // account it does not: the first controller asks it about a spend and the second about a
    // change, each by its own input, and its witness starts with one caller reference. Whichever it
    // carries, the other controller refuses.
    let shared = Keys::open(0x60);
    let (rescue, other, theirs) = (Keys::open(0x61), Keys::open(0x62), Keys::open(0x63));
    let first_controller = open_policy(0x60, shared.id(), Recovery::Controller(rescue.id()));
    let second_controller = open_policy(0x61, other.id(), Recovery::Controller(shared.id()));
    let first = fund_account(0x60, first_controller.id);
    let second = fund_account(0x61, second_controller.id);
    let coin = deposit(first.id, 0x60, 10 * KAS);
    let names = second_controller.state;
    let second_moved = |at: usize| {
        [
            account_at(&second, Some(theirs.id()), at),
            (
                Input::recovering_asked(&second_controller, &names, caller_at(at, true)),
                second_controller.back(&names, at + 1),
            ),
        ]
    };
    let [moved, recovering] = second_moved(2);
    let both = || {
        Layout::paired(vec![
            account_at(&first, None, 0),
            (Input::spending(&first_controller), first_controller.back(&first_controller.state, 1)),
            moved.clone(),
            recovering.clone(),
            shared.by_hand(4),
            (Input::address(first.id, coin.clone()), pay(10 * KAS - FEE)),
        ])
        .build()
    };
    for (caller_ref, refusing) in [(caller_at(1, false), 3), (caller_at(3, true), 1)] {
        let (mut tx, entries) = both();
        shared.sign_exactly(&mut tx, &entries, 4, caller_ref);
        tx.assert_refused_by(&entries, &[refusing]);
    }

    // By itself it moves the second account: that is what a key chain named for recovery is.
    let [moved, recovering] = second_moved(0);
    let (mut tx, entries) = Layout::paired(vec![moved, recovering, shared.by_hand(2)]).build();
    shared.sign_exactly(&mut tx, &entries, 2, caller_at(1, true));
    tx.assert_accepted(&entries);
    let next = second.next_account(ChangeController(theirs.id())).unwrap().unwrap();
    let moved = second.successor(&next, &tx).unwrap();
    assert_eq!(moved.state.controller, theirs.id());

    // The signing library builds neither: a spend is of one account. The first controller asks for
    // the key chain, and the second controller on its recovery path stands after it. The second
    // account handed over as a policy, coming back naming the signer's choice, is an account the
    // spend does not name.
    let first_path = vec![agreeing(&first_controller), repaired(&second_controller, &names)];
    let plan = shared.plan(&first, first_path, vec![coin], vec![pay(10 * KAS - FEE)]);
    assert_refused!(plan.message(), DevkitError::PolicyAsksElsewhere(0));
    let taken = Account::try_new(theirs.id()).unwrap();
    let smuggled = plan.clone().path(vec![
        plan.path[0].clone(),
        as_policy(&second, &taken),
        plan.path[1].clone(),
    ]);
    assert_refused!(smuggled.message(), DevkitError::PolicyIsAccount(1));
}
