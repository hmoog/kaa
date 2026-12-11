//! The account and the controller it names stand together: attempts to
//! break it.
//!
//! The account stands at any input and asks for the controller it names
//! at the input right after it. Its successor is the one output bound to
//! its input, at any index. On its spend path a recovery policy requires
//! that the first output the input right before it authorizes holds the
//! script that input had. The engine counts no output for an input
//! outside every covenant, so the policy refuses to stand right behind
//! one. So the input that a recovery policy holds in place is the account
//! that names it, whenever that account is in the transaction: the
//! account must stand right before its controller, and a controller is
//! one output, so at most one account names it there.
//!
//! The tests below lay out the inputs of a payment and of the repairs of a
//! three-level chain in every order, with the outputs in each rotation
//! forwards and backwards, run the inputs, and compare which inputs refuse
//! with what the two rules say. They also show what the rules do not do: a
//! lower level on its spend path does not hold the account, so a repair
//! through a lower level moves the account in the same transaction. One
//! key chain that two recovery policies name for spending spends from both
//! accounts in one transaction, and one that a second controller names for
//! recovery moves the second account in a payment of the first. The
//! signing library builds either only when the caller names both accounts.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Every key is a public test
//! value.

mod common;
mod keys;

use common::*;
use kaa_account::Account;
use kaa_devkit_argent::{AccountCoin, Beside, Coin, Policy};
use kaa_policy_recovery::{Kit, Recoverable, RecoverableState, Recovery};
use kaa_sigscheme_ots::Spend;
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};
use keys::{Keys, Kits, agreeing, paid_out, repaired};

// ---------------------------------------------------------------------------
// Every order, and what the rules say about it
// ---------------------------------------------------------------------------

/// What an input of a sweep is, as far as the two rules care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The account, coming back naming another controller if `moved`.
    Account { moved: bool },
    /// The controller the account names: on its spend path, coming back
    /// as it was, or on its recovery path, coming back changed.
    First { spending: bool },
    /// A lower level on its spend path, coming back as it was.
    Agreeing,
    /// A lower level on its recovery path, coming back changed.
    Repaired,
    /// An input outside every covenant that asks for nothing the
    /// transaction lacks, and its change to the script it had: a coin of
    /// whoever pays the fee, or a coin at the account's address. The
    /// engine counts no output for it.
    Coin,
    /// An input that asks for nothing the transaction lacks and whose
    /// script comes back nowhere: a key chain's controller, whose guard
    /// moves on, or a coin paid out.
    Changed,
}

impl Kind {
    /// Whether the first output this input authorizes holds the input's
    /// script.
    fn comes_back_as_it_was(self) -> bool {
        match self {
            Kind::Account { moved } => !moved,
            Kind::First { spending } => spending,
            Kind::Agreeing => true,
            Kind::Repaired | Kind::Coin | Kind::Changed => false,
        }
    }

    /// Whether this is a recovery policy on its spend path.
    fn spending(self) -> bool {
        matches!(self, Kind::First { spending: true } | Kind::Agreeing)
    }
}

/// The inputs of a transaction laid out in `order` that refuse it, by the
/// two rules: the account refuses unless the controller it names stands
/// right after it, and a recovery policy on its spend path refuses
/// unless it stands at input 0 or the input right before it comes back
/// as it was. Every other input passes. Where the outputs stand plays no
/// part.
fn predicted(order: &[Kind]) -> Vec<usize> {
    let refuses = |at: usize, kind: Kind| match kind {
        Kind::Account { .. } => !matches!(order.get(at + 1), Some(Kind::First { .. })),
        kind if kind.spending() => at > 0 && !order[at - 1].comes_back_as_it_was(),
        _ => false,
    };
    order.iter().enumerate().filter(|(at, kind)| refuses(*at, **kind)).map(|(at, _)| at).collect()
}

/// The inputs whose own scripts refuse `tx`, of every input but `unrun`.
/// Each refusal must be a failed rule of that script, not a malformed
/// transaction.
fn refusing_but(tx: &Transaction, entries: &[UtxoEntry], unrun: Option<usize>) -> Vec<usize> {
    assert_well_bound(tx, entries);
    let refusing: Vec<usize> = (0..entries.len())
        .filter(|index| Some(*index) != unrun && run(tx, entries, *index).is_err())
        .collect();
    for index in &refusing {
        assert_rejected(tx, entries, *index);
    }
    refusing
}

/// The inputs whose own scripts refuse `tx`.
fn refusing(tx: &Transaction, entries: &[UtxoEntry]) -> Vec<usize> {
    refusing_but(tx, entries, None)
}

/// What a sweep found: in how many layouts every input that ran passes,
/// of how many.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    layouts: usize,
    accepted: usize,
}

/// Each rotation of `n` outputs, forwards and backwards: twice `n` orders,
/// the builder's own among them, in which each output stands at every
/// index.
fn rotations(n: usize) -> Vec<Vec<usize>> {
    let mut all = vec![];
    for shift in 0..n {
        let rotated: Vec<usize> = (0..n).map(|at| (at + shift) % n).collect();
        all.push(rotated.iter().rev().copied().collect());
        all.push(rotated);
    }
    all
}

/// Lay out the parts of `kinds` in every order, the account as it was and
/// moved. `part(which, at, moved)` is part `which` at input `at`, with its
/// successor bound to input `at` and standing at output `at`. Part
/// `signer` is a key chain, and `sign` writes its witness over the
/// finished transaction, given where each part stands. Every input runs,
/// and the inputs that refuse must be the ones [`predicted`] names.
///
/// Then the same inputs run with their outputs in each other order of
/// `outputs`, each output still bound to its input. There the key chain
/// signs nothing and its input does not run: no other script reads its
/// witness, and what it checks is its own signature over the whole
/// transaction. Every other input runs, and the inputs that refuse must
/// again be the ones [`predicted`] names.
///
/// Returns the tally with the account as it was and with the account
/// moved.
fn sweep(
    kinds: &[Kind],
    signer: usize,
    outputs: Vec<Vec<usize>>,
    part: impl Fn(usize, usize, bool) -> (Extra, TransactionOutput),
    sign: impl Fn(&mut Transaction, &[UtxoEntry], &[usize]),
) -> [Tally; 2] {
    let mut tallies = [Tally::default(), Tally::default()];
    let shuffles: Vec<Vec<usize>> = outputs
        .into_iter()
        .filter(|order| order.iter().enumerate().any(|(at, output)| at != *output))
        .collect();
    for (moved, tally) in [false, true].into_iter().zip(tallies.iter_mut()) {
        for order in orders(kinds.len()) {
            let mut place = vec![0; kinds.len()];
            for (at, which) in order.iter().enumerate() {
                place[*which] = at;
            }
            let layout = Layout::paired(
                order.iter().enumerate().map(|(at, which)| part(*which, at, moved)).collect(),
            );
            let laid: Vec<Kind> = order
                .iter()
                .map(|which| match kinds[*which] {
                    Kind::Account { .. } => Kind::Account { moved },
                    kind => kind,
                })
                .collect();
            let expected = predicted(&laid);
            assert!(!expected.contains(&place[signer]));

            let (mut tx, entries) = layout.build();
            sign(&mut tx, &entries, &place);
            let refused = refusing(&tx, &entries);
            assert_eq!(refused, expected, "inputs in the order {laid:?}");
            tally.layouts += 1;
            tally.accepted += usize::from(refused.is_empty());

            for shuffle in &shuffles {
                let outputs =
                    shuffle.iter().map(|output| layout.outputs[*output].clone()).collect();
                let (tx, entries) = Layout { inputs: layout.inputs.clone(), outputs }.build();
                let refused = refusing_but(&tx, &entries, Some(place[signer]));
                assert_eq!(
                    refused, expected,
                    "inputs in the order {laid:?}, outputs in the order {shuffle:?}"
                );
                tally.layouts += 1;
                tally.accepted += usize::from(refused.is_empty());
            }
        }
    }
    tallies
}

/// The account's input, and its successor at output `at`: as it is, or
/// naming `elsewhere`.
fn account_at(
    kit: &Kit<'_>,
    account: &AccountCoin,
    elsewhere: Hash,
    at: usize,
    moved: bool,
) -> (Extra, TransactionOutput) {
    let state = if moved { kit.account(elsewhere).unwrap() } else { account.account };
    (
        Extra::account(account, state.controller),
        back(&account.coin, state.script_public_key(), account.id, at),
    )
}

/// The coin at the account's address, and its value less the fee back at
/// the account's address.
fn coin_back(kit: &Kit<'_>, account: &AccountCoin, coin: &Coin) -> (Extra, TransactionOutput) {
    let change = TransactionOutput::new(
        coin.utxo.amount - FEE,
        kit.address(account.id).unwrap().script_public_key(),
    );
    (Extra::address(kit, account.id, coin.clone()), change)
}

// ---------------------------------------------------------------------------
// Three levels with a key chain at each
// ---------------------------------------------------------------------------

/// One level of a chain: a key chain, and the recovery policy that names
/// it for spending and the level below for recovery.
struct Level {
    keys: Keys,
    controller: Recoverable,
}

/// An account behind three levels with a key chain at each. The last
/// level names no recovery controller, ever. The account holds one coin of
/// 10 KAS. `theirs` is a key chain nobody names: where a thief would move
/// the account.
struct Chained {
    kits: Kits,
    first: Level,
    second: Level,
    third: Level,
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
    let third = level(tag + 0x20, Recovery::Never);
    let second = level(tag + 0x10, Recovery::Controller(third.controller.id));
    let first = level(tag, Recovery::Controller(second.controller.id));
    let account = open_account_naming(&kits.rec, tag, first.controller.id);
    let coin = deposit(&kits.rec, account.id, tag, 10 * KAS);
    let theirs = Keys::open(&kits, tag + 0x30);
    Chained { kits, first, second, third, account, coin, theirs }
}

impl Chained {
    /// `level` on its spend path at input `at`.
    fn agreeing(&self, level: &Level, at: usize) -> (Extra, TransactionOutput) {
        let kit = &self.kits.rec;
        (
            Extra::spending(kit, &level.controller),
            recoverable_output(kit, &level.controller, &level.controller.state, at),
        )
    }

    /// `level` on its recovery path at input `at`, coming back naming
    /// `theirs` for spending and its old recovery controller.
    fn taken(&self, level: &Level, at: usize) -> (Extra, TransactionOutput) {
        let kit = &self.kits.rec;
        let next = RecoverableState { spend: self.theirs.id(), ..level.controller.state };
        (
            Extra::recovering(kit, &level.controller, &next),
            recoverable_output(kit, &level.controller, &next, at),
        )
    }

    fn account_at(&self, at: usize, moved: bool) -> (Extra, TransactionOutput) {
        account_at(&self.kits.rec, &self.account, self.theirs.id(), at, moved)
    }
}

#[test]
fn wherever_the_inputs_of_a_payment_stand_the_key_chain_that_spends_does_not_move_the_account() {
    // The account, the first level on its spend path, its key chain, a
    // coin that pays the fee and comes back as change to its own script,
    // and the coin paid out in full. 120 orders of the inputs, each with
    // the outputs in the 10 orders of [`rotations`], with the account as
    // it was and moved to a key chain of the thief's. The key chain signs
    // exactly each transaction with the outputs in the builder's order,
    // for the account where it stands. In every layout the account and the
    // controller do not stand together, or they do and the controller
    // holds the account in place: with the account moved, an input other
    // than the key chain refuses every one of the 1,200 layouts. (All 120
    // orders of the outputs take ten minutes of a debug build here. That a
    // payment behind this controller passes in every order of its outputs
    // is `every_order_of_the_outputs_of_a_payment_and_of_a_repair_passes`
    // in kaa-sigscheme-schnorr-masked.)
    let scene = chained(0x10);
    let kits = &scene.kits;
    let kinds = [
        Kind::Account { moved: false },
        Kind::First { spending: true },
        Kind::Changed,
        Kind::Coin,
        Kind::Changed,
    ];
    let part = |which: usize, at: usize, moved: bool| match which {
        0 => scene.account_at(at, moved),
        1 => scene.agreeing(&scene.first, at),
        2 => scene.first.keys.by_hand(kits, at),
        3 => payer(),
        _ => (Extra::address(&kits.rec, scene.account.id, scene.coin.clone()), pay(10 * KAS - FEE)),
    };
    let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
        scene.first.keys.sign_exactly(kits, tx, entries, place[2], place[0]);
    };
    let [kept, moved] = sweep(&kinds, 2, rotations(kinds.len()), part, sign);
    // The account and the controller as one block among four: 24 orders
    // of the inputs, each in 10 orders of the outputs.
    assert_eq!(kept, Tally { layouts: 1_200, accepted: 24 * 10 });
    assert_eq!(moved, Tally { layouts: 1_200, accepted: 0 });
}

#[test]
fn wherever_the_inputs_of_a_repair_by_the_second_level_stand_the_two_rules_decide() {
    // The account, the first level on its recovery path coming back
    // naming the thief's key chain for spending, the second level on its
    // spend path, its key chain, and the coin with its change back at the
    // account's address. 120 orders of the inputs, each with the outputs
    // in the 10 orders of [`rotations`], with the account as it was and
    // moved. The second level's key chain signs exactly each transaction
    // with the outputs in the builder's order.
    //
    // The second level never holds the account: the account stands right
    // before the first level. So the account moves in the same
    // transaction, in every layout in which it passes as it was. The
    // second level passes only at input 0. It refuses behind the coin,
    // for which the engine counts no output, and behind the first level,
    // the key chain and the moved account, whose scripts change. Right behind the account as it was
    // it never passes: the account refuses unless the first level stands there.
    let scene = chained(0x20);
    let kits = &scene.kits;
    let kinds = [
        Kind::Account { moved: false },
        Kind::First { spending: false },
        Kind::Agreeing,
        Kind::Changed,
        Kind::Coin,
    ];
    let part = |which: usize, at: usize, moved: bool| match which {
        0 => scene.account_at(at, moved),
        1 => scene.taken(&scene.first, at),
        2 => scene.agreeing(&scene.second, at),
        3 => scene.second.keys.by_hand(kits, at),
        _ => coin_back(&kits.rec, &scene.account, &scene.coin),
    };
    let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
        scene.second.keys.sign_exactly(kits, tx, entries, place[3], place[0]);
    };
    let [kept, moved] = sweep(&kinds, 3, rotations(kinds.len()), part, sign);
    assert_eq!(kept, moved);
    // The second level first, then the other three with the account and
    // the first level as one block: 6 orders of the inputs, each in 10
    // orders of the outputs.
    assert_eq!(moved, Tally { layouts: 1_200, accepted: 6 * 10 });
}

#[test]
fn wherever_the_inputs_of_a_repair_by_the_third_level_stand_the_two_rules_decide() {
    // The account, the first and the second level on their recovery
    // paths, each coming back naming the thief's key chain for spending,
    // the third level on its spend path, its key chain, and the coin with
    // its change back at the account's address. 720 orders of the inputs,
    // each with the outputs in the 12 orders of [`rotations`], with the
    // account as it was and moved. The third level's key chain signs
    // exactly each transaction with the outputs in the builder's order.
    // The account moves in one transaction here too, and the third level
    // passes only at input 0.
    let scene = chained(0x30);
    let kits = &scene.kits;
    let kinds = [
        Kind::Account { moved: false },
        Kind::First { spending: false },
        Kind::Repaired,
        Kind::Agreeing,
        Kind::Changed,
        Kind::Coin,
    ];
    let part = |which: usize, at: usize, moved: bool| match which {
        0 => scene.account_at(at, moved),
        1 => scene.taken(&scene.first, at),
        2 => scene.taken(&scene.second, at),
        3 => scene.agreeing(&scene.third, at),
        4 => scene.third.keys.by_hand(kits, at),
        _ => coin_back(&kits.rec, &scene.account, &scene.coin),
    };
    let sign = |tx: &mut Transaction, entries: &[UtxoEntry], place: &[usize]| {
        scene.third.keys.sign_exactly(kits, tx, entries, place[4], place[0]);
    };
    let [kept, moved] = sweep(&kinds, 4, rotations(kinds.len()), part, sign);
    assert_eq!(kept, moved);
    // The third level first, then the other four with the account and the
    // first level as one block: 24 orders of the inputs, each in 12 orders
    // of the outputs.
    assert_eq!(moved, Tally { layouts: 8_640, accepted: 24 * 12 });
}

#[test]
fn a_level_on_its_spend_path_keeps_itself_wherever_it_stands() {
    // A level needs nothing from the level below it. On its recovery path
    // it is meant to change, and on its spend path it keeps itself by its
    // own rules. Here the first level takes its spend path and comes back
    // holding the thief's key chain for spending, beside the second level
    // on its spend path and both key chains, which sign exactly. At every
    // place the first level refuses, and only for itself.
    let scene = chained(0x40);
    let kits = &scene.kits;
    let kit = &kits.rec;
    let changed = RecoverableState { spend: scene.theirs.id(), ..scene.first.controller.state };
    for at in 0..4 {
        let mut pairs = vec![
            scene.agreeing(&scene.second, 0),
            scene.first.keys.by_hand(kits, 1),
            scene.second.keys.by_hand(kits, 2),
            payer(),
        ];
        pairs.insert(
            at,
            (
                Extra::spending(kit, &scene.first.controller),
                recoverable_output(kit, &scene.first.controller, &changed, at),
            ),
        );
        // Each part's successor stands at the output of its new index.
        let mut layout = Layout::paired(pairs);
        for (index, output) in layout.outputs.iter_mut().enumerate() {
            if let Some(covenant) = output.covenant.as_mut() {
                covenant.authorizing_input = index as u16;
            }
        }
        let (mut tx, entries) = layout.build();
        let place =
            |id: Hash| entries.iter().position(|entry| entry.covenant_id == Some(id)).unwrap();
        let at_first_keys = place(scene.first.keys.id());
        let at_second_keys = place(scene.second.keys.id());
        scene.first.keys.sign_exactly(
            kits,
            &mut tx,
            &entries,
            at_first_keys,
            place(scene.first.controller.id),
        );
        scene.second.keys.sign_exactly(
            kits,
            &mut tx,
            &entries,
            at_second_keys,
            place(scene.first.controller.id),
        );
        let mut expected = vec![at];
        // Right after the first level, the second level holds it too.
        let second = place(scene.second.controller.id);
        if second == at + 1 {
            expected.push(second);
        }
        assert_eq!(refusing(&tx, &entries), expected, "the first level at input {at}");
    }
}

// ---------------------------------------------------------------------------
// One key chain behind two recovery policies
// ---------------------------------------------------------------------------

/// `account` handed to a signing library as a policy, coming back holding
/// `next`: what a caller who does not name the account would do to put
/// it in a transaction.
fn as_policy(account: &AccountCoin, next: &Account) -> Policy {
    let mut updated = account.account;
    Policy {
        id: account.id,
        coin: account.coin.clone(),
        unlock: updated.update_controller(next.controller),
        script: next.script_public_key(),
        holds_input_before: false,
        asks_for: None,
        names: vec![],
    }
}

/// The refusal of `plan`'s signing library, as text.
fn refusal(kits: &Kits, plan: &Spend) -> String {
    plan.message(&kits.ots).unwrap_err().to_string()
}

#[test]
fn one_key_chain_named_by_two_controllers_spends_from_both_accounts_in_one_transaction() {
    // Two accounts, each behind a recovery policy of its own, and both
    // controllers name one key chain for spending. Each account stands
    // right before its own controller, and each controller holds its own
    // account in place. The key chain signs once, for the first account,
    // and the signature covers the whole transaction. Both coins leave.
    let kits = keys::kits();
    let spending = Keys::open(&kits, 0x50);
    let rescue = Keys::open(&kits, 0x58);
    let first_controller =
        keys::recoverable(&kits, 0x50, spending.id(), Recovery::Controller(rescue.id()));
    let second_controller =
        keys::recoverable(&kits, 0x51, spending.id(), Recovery::Controller(rescue.id()));
    let first = open_account_naming(&kits.rec, 0x50, first_controller.id);
    let second = open_account_naming(&kits.rec, 0x51, second_controller.id);
    let first_coin = deposit(&kits.rec, first.id, 0x50, 10 * KAS);
    let second_coin = deposit(&kits.rec, second.id, 0x51, 10 * KAS);
    let kit = &kits.rec;
    let agreeing = |controller: &Recoverable, at: usize| {
        (
            Extra::spending(kit, controller),
            recoverable_output(kit, controller, &controller.state, at),
        )
    };
    let both = |second_state: &Account| {
        Layout::paired(vec![
            account_at(kit, &first, first.id, 0, false),
            agreeing(&first_controller, 1),
            (
                Extra::account(&second, second_state.controller),
                back(&second.coin, second_state.script_public_key(), second.id, 2),
            ),
            agreeing(&second_controller, 3),
            spending.by_hand(&kits, 4),
            (Extra::address(kit, first.id, first_coin.clone()), pay(10 * KAS - FEE)),
            (Extra::address(kit, second.id, second_coin.clone()), pay(10 * KAS - FEE)),
        ])
        .build()
    };
    let (mut tx, entries) = both(&second.account);
    spending.sign_exactly(&kits, &mut tx, &entries, 4, 0);
    assert_accepted(&tx, &entries);

    // The second account does not move under that signature: its own
    // controller holds it.
    let (mut tx, entries) = both(&kit.account(rescue.id()).unwrap());
    spending.sign_exactly(&kits, &mut tx, &entries, 4, 0);
    assert_refused_by(&tx, &entries, &[3]);

    // The signing library builds it only when the caller names both
    // accounts. Asked to pay from the first account through both
    // controllers, it refuses: the second controller is on no way from an
    // account of the spend to the key chain. The second account handed
    // over as a policy is an account the spend does not name.
    let first_path =
        vec![keys::agreeing(&kits, &first_controller), keys::agreeing(&kits, &second_controller)];
    let plan = spending.plan(&first, first_path, vec![first_coin], vec![paid_out(20 * KAS - FEE)]);
    assert_eq!(
        refusal(&kits, &plan),
        "the policy at input 2 is on no account's way to the signing controller"
    );
    let smuggled = Spend {
        path: vec![plan.path[0].clone(), as_policy(&second, &second.account), plan.path[1].clone()],
        ..plan.clone()
    };
    assert_eq!(refusal(&kits, &smuggled), "input 2 is an account, and the spend does not name it");
    // Named, the second account stands right before its own controller,
    // as above, and both coins leave under one signature.
    let named =
        Spend { beside: vec![Beside::new(second.clone()).coins(vec![second_coin])], ..plan };
    assert_eq!(
        (
            named.account_index(),
            named.policy_indexes(),
            named.beside_indexes(),
            named.signer_index()
        ),
        (0, vec![1, 3], vec![2], 4)
    );
    let (tx, entries) = spending.signed(&kits, &named);
    assert_accepted(&tx, &entries);
    assert_eq!(named.beside_successors(&tx).unwrap()[0].account, second.account);
}

#[test]
fn a_key_chain_named_for_recovery_by_a_second_controller_moves_the_second_account_in_a_payment_of_the_first()
 {
    // One key chain is named for spending by the first account's
    // controller and for recovery by the second account's. One signature
    // pays from the first account and moves the second account to a key
    // chain of the signer's choosing, in the same transaction: each
    // account stands right before its own controller, the first
    // controller holds the first account, and the second controller, on
    // its recovery path, holds nothing. That is what a key chain named
    // for recovery is: a master key for every controller that names it.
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
    let coin = deposit(kit, first.id, 0x60, 10 * KAS);
    let (mut tx, entries) = Layout::paired(vec![
        account_at(kit, &first, first.id, 0, false),
        (
            Extra::spending(kit, &first_controller),
            recoverable_output(kit, &first_controller, &first_controller.state, 1),
        ),
        account_at(kit, &second, theirs.id(), 2, true),
        (
            Extra::recovering(kit, &second_controller, &second_controller.state),
            recoverable_output(kit, &second_controller, &second_controller.state, 3),
        ),
        shared.by_hand(&kits, 4),
        (Extra::address(kit, first.id, coin.clone()), pay(10 * KAS - FEE)),
    ])
    .build();
    shared.sign_exactly(&kits, &mut tx, &entries, 4, 0);
    assert_accepted(&tx, &entries);
    let moved = second.successor(&second.next_account(theirs.id()).unwrap(), &tx, 2).unwrap();
    assert_eq!(moved.account.controller, theirs.id());

    // The signing library builds it only when the caller names both
    // accounts. Without the second account, the second controller on its
    // recovery path is on no way from an account of the spend to the key
    // chain. The second account handed over as a policy, coming back naming
    // the signer's choice, is an account the spend does not name.
    let first_path = vec![
        agreeing(&kits, &first_controller),
        repaired(&kits, &second_controller, &second_controller.state),
    ];
    let plan = shared.plan(&first, first_path, vec![coin], vec![paid_out(10 * KAS - FEE)]);
    assert_eq!(
        refusal(&kits, &plan),
        "the policy at input 2 is on no account's way to the signing controller"
    );
    let taken = kit.account(theirs.id()).unwrap();
    let smuggled = Spend {
        path: vec![plan.path[0].clone(), as_policy(&second, &taken), plan.path[1].clone()],
        repair: true,
        ..plan.clone()
    };
    let at = smuggled.policy_indexes()[1];
    assert_eq!(
        refusal(&kits, &smuggled),
        format!("input {at} is an account, and the spend does not name it")
    );
    // Named, with the controller it names afterwards, the second account
    // stands right before its own controller, as above, and moves.
    let named = Spend {
        beside: vec![Beside::new(second.clone()).next_controller(Some(theirs.id()))],
        ..plan
    };
    assert_eq!(
        (
            named.account_index(),
            named.policy_indexes(),
            named.beside_indexes(),
            named.signer_index()
        ),
        (0, vec![1, 3], vec![2], 4)
    );
    let (tx, entries) = shared.signed(&kits, &named);
    assert_accepted(&tx, &entries);
    assert_eq!(named.beside_successors(&tx).unwrap()[0].account, taken);
}

#[test]
fn a_further_account_is_signed_for_only_as_the_spend_names_it() {
    // Shows: what the signing library asks of an account named beside
    // the spend's own. It stands in the spend once, it names a policy of
    // the path, no other account of the spend names that policy, and its
    // coins are its own.
    let kits = keys::kits();
    let kit = &kits.rec;
    let spending = Keys::open(&kits, 0x70);
    let rescue = Keys::open(&kits, 0x71);
    let first_controller =
        keys::recoverable(&kits, 0x70, spending.id(), Recovery::Controller(rescue.id()));
    let second_controller =
        keys::recoverable(&kits, 0x71, spending.id(), Recovery::Controller(rescue.id()));
    let first = open_account_naming(kit, 0x70, first_controller.id);
    let second = open_account_naming(kit, 0x71, second_controller.id);
    let coin = deposit(kit, first.id, 0x70, 10 * KAS);
    let path = vec![agreeing(&kits, &first_controller), agreeing(&kits, &second_controller)];
    let plan = spending.plan(&first, path, vec![coin.clone()], vec![paid_out(10 * KAS - FEE)]);
    let with = |beside: Vec<Beside>| Spend { beside, ..plan.clone() };

    // The spend's own account again, and the second account twice.
    assert_eq!(
        refusal(&kits, &with(vec![Beside::new(first.clone())])),
        "an account stands in the spend once"
    );
    let twice = vec![Beside::new(second.clone()), Beside::new(second.clone())];
    assert_eq!(refusal(&kits, &with(twice)), "an account stands in the spend once");
    // An account that names no policy of the path.
    let elsewhere = open_account_naming(kit, 0x72, rescue.id());
    assert_eq!(
        refusal(&kits, &with(vec![Beside::new(elsewhere)])),
        "a further account names no policy of the path"
    );
    // An account that names the policy the spend's own account names.
    let sharing = open_account_naming(kit, 0x73, first_controller.id);
    assert_eq!(
        refusal(&kits, &with(vec![Beside::new(sharing)])),
        "two accounts in one transaction name one controller"
    );
    // The spend's own account coming back naming the second, which would
    // then ask for an account where only a controller can stand.
    let naming =
        Spend { next_controller: Some(second.id), ..with(vec![Beside::new(second.clone())]) };
    assert_eq!(refusal(&kits, &naming), "an account comes back naming an account of the spend");
    // A coin of the spend's own account, handed over as the second's.
    let theirs = Beside::new(second.clone()).coins(vec![coin]);
    assert!(
        refusal(&kits, &with(vec![theirs]))
            .contains("is not an unbound coin at this account's address")
    );
    // Named as it is, the second account is signed for.
    with(vec![Beside::new(second)]).message(&kits.ots).unwrap();
}
