//! Every controller answers the one caller whose request it carries: attempts to get around it.
//!
//! No script says where an input stands. The account finds the controller it names by its covenant
//! ID and requires that its witness start with the account's request: the input the account stands
//! at, and whether the account is changed or only spent. A recovery policy asks the controller it
//! names the same way. So each controller reads what its caller does, wherever the two stand, and a
//! controller's witness starts with one request: it answers one caller in a transaction.
//!
//! The tests below lay out the inputs of a payment in every order, with the outputs in each
//! rotation forwards and backwards, run the inputs, and compare which inputs refuse with what the
//! rules say: nothing refuses a payment, and a level on its spend path refuses whenever its caller
//! is changed. They do the same for a payment by the key chain of a second level. Then they show
//! what one request per controller rules out: one key chain that two recovery policies name does
//! not act for both accounts in one transaction, whatever the second one would have it do.
//!
//! The requests are covered by no signature and read by no sigscheme, so each sweep writes them as
//! the library would, for where each caller stands. A request that says less than its caller does
//! is refused by that caller (`the_key_chain_that_spends_cannot_move_the_account` in
//! `tests/signed_paths.rs`).
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node. Every key is a public test value.

mod common;
mod keys;

use common::*;
use kaa_core_account::Account;
use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, Policy};
use kaa_examples_policy_recovery::{Recoverable, RecoverableState, Recovery};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};
use keys::{Keys, Kits, Plan, agreeing, paid_out, repaired};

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
/// output of that index, and its witness starts with the request of its caller where that one
/// stands. Part `signer` is a key chain, and `sign` writes its witness over the finished
/// transaction. Every input runs, and the inputs that refuse must be where the parts of `refused`
/// stand.
///
/// Then the same inputs run with their outputs in each other order of `outputs`, each output still
/// bound to its input. There the key chain signs nothing anew and its input does not run: no other
/// script reads more of its witness than the request it starts with, and what it checks is its own
/// signature over the whole transaction. Every other input runs, and the same inputs must refuse.
fn sweep(
    parts: usize,
    signer: usize,
    refused: &[usize],
    outputs: Vec<Vec<usize>>,
    part: impl Fn(usize, &[usize]) -> (Extra, TransactionOutput),
    sign: impl Fn(&mut Transaction, &[UtxoEntry], &[usize]),
) -> Tally {
    let mut tally = Tally::default();
    let shuffles: Vec<Vec<usize>> = outputs
        .into_iter()
        .filter(|order| order.iter().enumerate().any(|(at, output)| at != *output))
        .collect();
    assert!(!refused.contains(&signer));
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
        let signed = tx.inputs[place[signer]].signature_script.clone();

        for shuffle in &shuffles {
            let outputs = shuffle.iter().map(|output| layout.outputs[*output].clone()).collect();
            let (mut tx, entries) = Layout { inputs: layout.inputs.clone(), outputs }.build();
            // The key chain keeps the witness signed above, which starts with the request its
            // caller reads.
            tx.inputs[place[signer]].signature_script = signed.clone();
            tx.finalize();
            let refused = refusing_but(&tx, &entries, Some(place[signer]));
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
    kit: &Kit<'_>,
    account: &AccountCoin,
    elsewhere: Option<Hash>,
    at: usize,
) -> (Extra, TransactionOutput) {
    let state = match elsewhere {
        Some(controller) => kit.framework.account(controller).unwrap(),
        None => account.account,
    };
    (Extra::account(account, state.controller), account_output_at(account, &state, at))
}

/// The coin at the account's address, and its value less the fee back at the account's address.
fn coin_back(kit: &Kit<'_>, account: &AccountCoin, coin: &Coin) -> (Extra, TransactionOutput) {
    let change = TransactionOutput::new(
        coin.utxo.amount - FEE,
        kit.framework.address(account.id).unwrap().script_public_key(),
    );
    (Extra::address(kit, account.id, coin.clone()), change)
}

// ---------------------------------------------------------------------------
// Two levels with a key chain at each
// ---------------------------------------------------------------------------

/// One level of a chain: a key chain, and the recovery policy that names it for spending.
struct Level {
    keys: Keys,
    controller: Recoverable,
}

/// An account behind two levels with a key chain at each, and a third key chain that the second
/// level names for recovery. The account holds one coin of 10 KAS. `theirs` is a key chain nobody
/// names: where a thief would move the account.
struct Chained {
    kits: Kits,
    first: Level,
    second: Level,
    account: AccountCoin,
    coin: Coin,
    theirs: Keys,
}

fn chained(tag: u8) -> Chained {
    let kits = keys::kits();
    let level = |tag: u8, below: Recovery| {
        let keys = Keys::open(&kits, tag);
        let controller = keys::recoverable(&kits, tag, keys.id(), below);
        Level { keys, controller }
    };
    let last = Keys::open(&kits, tag + 0x20);
    let second = level(tag + 0x10, Recovery::Controller(last.id()));
    let first = level(tag, Recovery::Controller(second.controller.id));
    let account = open_account_naming(&kits.rec, tag, first.controller.id);
    let coin = kits.rec.deposit(account.id, tag, 10 * KAS);
    let theirs = Keys::open(&kits, tag + 0x30);
    Chained { kits, first, second, account, coin, theirs }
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
    /// `level` on its spend path at input `at`, asked `request`.
    fn agreeing(
        &self,
        level: &Level,
        at: usize,
        request: kaa_core_account::Request,
    ) -> (Extra, TransactionOutput) {
        let kit = &self.kits.rec;
        (
            Extra::spending_asked(kit, &level.controller, request),
            recoverable_output(kit, &level.controller, &level.controller.state, at),
        )
    }

    /// The first level on its recovery path at input `at`, asked `request`: coming back as it is,
    /// or naming `theirs` for spending.
    fn first_passing(
        &self,
        taken: bool,
        at: usize,
        request: kaa_core_account::Request,
    ) -> (Extra, TransactionOutput) {
        let kit = &self.kits.rec;
        let controller = &self.first.controller;
        let next = match taken {
            true => RecoverableState { spend: self.theirs.id(), ..controller.state },
            false => controller.state,
        };
        (
            Extra::recovering_asked(kit, controller, &next, request),
            recoverable_output(kit, controller, &next, at),
        )
    }

    fn account_at(&self, at: usize, moved: bool) -> (Extra, TransactionOutput) {
        account_at(&self.kits.rec, &self.account, moved.then(|| self.theirs.id()), at)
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
    // kaa-examples-sigscheme-schnorr-masked.)
    let scene = chained(0x10);
    let kits = &scene.kits;
    let run = |moved: bool| {
        let part = |which: usize, place: &[usize]| match which {
            0 => scene.account_at(place[0], moved),
            1 => scene.agreeing(&scene.first, place[1], asked(place[0], moved)),
            2 => scene.first.keys.by_hand(kits, place[2]),
            3 => payer(),
            _ => (
                Extra::address(&kits.rec, scene.account.id, scene.coin.clone()),
                pay(10 * KAS - FEE),
            ),
        };
        let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
            let request = asked(place[1], false);
            scene.first.keys.sign_exactly(kits, tx, entries, place[2], place[0], request);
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
    let kits = &scene.kits;
    let run = |change: Change| {
        let moved = change == Change::Account;
        let asks_change = change != Change::Nothing;
        let part = |which: usize, place: &[usize]| match which {
            0 => scene.account_at(place[0], moved),
            1 => {
                scene.first_passing(change == Change::FirstLevel, place[1], asked(place[0], moved))
            }
            2 => scene.agreeing(&scene.second, place[2], asked(place[1], asks_change)),
            3 => scene.second.keys.by_hand(kits, place[3]),
            _ => coin_back(&kits.rec, &scene.account, &scene.coin),
        };
        let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
            let request = asked(place[2], false);
            scene.second.keys.sign_exactly(kits, tx, entries, place[3], place[0], request);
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

/// `account` handed to a signing library as a policy, coming back holding `next`: what a caller who
/// does not name the account would do to put it in a transaction.
fn as_policy(account: &AccountCoin, next: &Account) -> Policy {
    let mut updated = account.account;
    Policy {
        id: account.id,
        coin: account.coin.clone(),
        unlock: updated.update_controller(next.controller).to_vec(),
        script: next.script_public_key(),
        changed: next.controller != account.account.controller,
        answers_change: true,
        asks_for: None,
        names: vec![],
    }
}

/// The refusal of `plan`'s signing library, as text.
fn refusal(kits: &Kits, plan: &Plan) -> String {
    plan.message(&kits.ots).unwrap_err().to_string()
}

#[test]
fn one_key_chain_answers_one_caller_in_a_transaction() {
    // Two accounts, each behind a recovery policy of its own, and both controllers name one key
    // chain for spending. Each controller asks the key chain with a request that names its own
    // input, and the key chain's witness starts with one request. So the key chain answers one of
    // the two, the other controller refuses, and nothing else does: one signature does not spend
    // from both accounts.
    let kits = keys::kits();
    let spending = Keys::open(&kits, 0x50);
    let rescue = Keys::open(&kits, 0x58);
    let first_controller =
        keys::recoverable(&kits, 0x50, spending.id(), Recovery::Controller(rescue.id()));
    let second_controller =
        keys::recoverable(&kits, 0x51, spending.id(), Recovery::Controller(rescue.id()));
    let first = open_account_naming(&kits.rec, 0x50, first_controller.id);
    let second = open_account_naming(&kits.rec, 0x51, second_controller.id);
    let first_coin = kits.rec.deposit(first.id, 0x50, 10 * KAS);
    let second_coin = kits.rec.deposit(second.id, 0x51, 10 * KAS);
    let kit = &kits.rec;
    let agreeing = |controller: &Recoverable, at: usize| {
        (
            Extra::spending_asked(kit, controller, asked(at - 1, false)),
            recoverable_output(kit, controller, &controller.state, at),
        )
    };
    let both = || {
        Layout::paired(vec![
            account_at(kit, &first, None, 0),
            agreeing(&first_controller, 1),
            account_at(kit, &second, None, 2),
            agreeing(&second_controller, 3),
            spending.by_hand(&kits, 4),
            (Extra::address(kit, first.id, first_coin.clone()), pay(10 * KAS - FEE)),
            (Extra::address(kit, second.id, second_coin.clone()), pay(10 * KAS - FEE)),
        ])
        .build()
    };
    for (answered, refusing) in [(1, 3), (3, 1)] {
        let (mut tx, entries) = both();
        spending.sign_exactly(&kits, &mut tx, &entries, 4, answered - 1, asked(answered, false));
        tx.assert_refused_by(&entries, &[refusing]);
    }

    // The signing library does not build it: a spend is of one account. Asked to pay from the first
    // account through both controllers, it refuses: the second controller is not on the account's
    // way to the key chain. The second account handed over as a policy is an account the spend does
    // not name.
    let first_path =
        vec![keys::agreeing(&kits, &first_controller), keys::agreeing(&kits, &second_controller)];
    let plan = spending.plan(&first, first_path, vec![first_coin], vec![paid_out(20 * KAS - FEE)]);
    assert_eq!(
        refusal(&kits, &plan),
        "policy 1 of the path is not on the account's way to the signing controller"
    );
    let smuggled = plan.clone().path(vec![
        plan.path[0].clone(),
        as_policy(&second, &second.account),
        plan.path[1].clone(),
    ]);
    assert_eq!(
        refusal(&kits, &smuggled),
        "policy 1 of the path is an account, and the spend does not name it"
    );
}

#[test]
fn a_key_chain_named_for_recovery_by_a_second_controller_moves_no_second_account_in_a_payment_of_the_first()
 {
    // One key chain is named for spending by the first account's controller and for recovery by the
    // second account's. It is a master key for the second account: by itself it moves that account
    // to a key chain of the signer's choosing. In one transaction with a payment of the first
    // account it does not: the first controller asks it about a spend and the second about a
    // change, each by its own input, and its witness starts with one request. Whichever it carries,
    // the other controller refuses.
    let kits = keys::kits();
    let kit = &kits.rec;
    let shared = Keys::open(&kits, 0x60);
    let (rescue, other, theirs) =
        (Keys::open(&kits, 0x61), Keys::open(&kits, 0x62), Keys::open(&kits, 0x63));
    let first_controller =
        keys::recoverable(&kits, 0x60, shared.id(), Recovery::Controller(rescue.id()));
    let second_controller =
        keys::recoverable(&kits, 0x61, other.id(), Recovery::Controller(shared.id()));
    let first = open_account_naming(kit, 0x60, first_controller.id);
    let second = open_account_naming(kit, 0x61, second_controller.id);
    let coin = kit.deposit(first.id, 0x60, 10 * KAS);
    let names = second_controller.state;
    let second_moved = |at: usize| {
        [
            account_at(kit, &second, Some(theirs.id()), at),
            (
                Extra::recovering_asked(kit, &second_controller, &names, asked(at, true)),
                recoverable_output(kit, &second_controller, &names, at + 1),
            ),
        ]
    };
    let [moved, recovering] = second_moved(2);
    let both = || {
        Layout::paired(vec![
            account_at(kit, &first, None, 0),
            (
                Extra::spending(kit, &first_controller),
                recoverable_output(kit, &first_controller, &first_controller.state, 1),
            ),
            moved.clone(),
            recovering.clone(),
            shared.by_hand(&kits, 4),
            (Extra::address(kit, first.id, coin.clone()), pay(10 * KAS - FEE)),
        ])
        .build()
    };
    for (request, account, refusing) in [(asked(1, false), 0, 3), (asked(3, true), 2, 1)] {
        let (mut tx, entries) = both();
        shared.sign_exactly(&kits, &mut tx, &entries, 4, account, request);
        tx.assert_refused_by(&entries, &[refusing]);
    }

    // By itself it moves the second account: that is what a key chain named for recovery is.
    let [moved, recovering] = second_moved(0);
    let (mut tx, entries) =
        Layout::paired(vec![moved, recovering, shared.by_hand(&kits, 2)]).build();
    shared.sign_exactly(&kits, &mut tx, &entries, 2, 0, asked(1, true));
    tx.assert_accepted(&entries);
    let moved = second.successor(&second.next_account(theirs.id()).unwrap(), &tx, 0).unwrap();
    assert_eq!(moved.account.controller, theirs.id());

    // The signing library builds neither: a spend is of one account. The second controller on its
    // recovery path is not on the account's way to the key chain. The second account handed over as
    // a policy, coming back naming the signer's choice, is an account the spend does not name.
    let first_path =
        vec![agreeing(&kits, &first_controller), repaired(&kits, &second_controller, &names)];
    let plan = shared.plan(&first, first_path, vec![coin], vec![paid_out(10 * KAS - FEE)]);
    assert_eq!(
        refusal(&kits, &plan),
        "policy 1 of the path is not on the account's way to the signing controller"
    );
    let taken = kit.framework.account(theirs.id()).unwrap();
    let smuggled = plan.clone().path(vec![
        plan.path[0].clone(),
        as_policy(&second, &taken),
        plan.path[1].clone(),
    ]);
    assert_eq!(
        refusal(&kits, &smuggled),
        "policy 1 of the path is an account, and the spend does not name it"
    );
}
