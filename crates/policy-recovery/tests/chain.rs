//! A recovery controller that is itself a recovery policy: a chain of
//! recoveries.
//!
//! A recovery policy names its recovery controller by covenant ID and
//! asks for nothing more than an input of that covenant. Another controller
//! of the same script can stand there. It names a spend controller and a
//! recovery controller of its own. Three levels are chained here, and the
//! last one names no recovery controller, ever: `Recovery::Never`.
//!
//! When a lower level repairs the level above it, two controllers of this
//! script stand in one transaction: the upper one on its recovery path,
//! and the lower one on its spend path. The script fixes no input index
//! and no output index. On the spend path it asks that the input right
//! before the controller comes back with the script it had: the first
//! output that input authorizes holds that script. So the lower level
//! stands at input 0, or right after a covenant input that comes back as
//! it was: here its spend controller, which the fixture returns
//! unchanged.
//!
//! **The spend controller of each level is a fixture that checks nothing
//! here** (`tests/contracts/open.ag`), where a real chain has a controller
//! that verifies a signature. Anybody can build every transaction below,
//! so whatever still holds is enforced by the recovery policy's script
//! alone. `tests/signed_chain.rs` has a chain with a key chain at every
//! level.
//!
//! The last test prints what the controller costs. Run it with
//! `--nocapture`.
//!
//! Every result is an execution in Rusty Kaspa's script engine with
//! covenant rules on. That is not acceptance by a node. Nothing is
//! submitted anywhere.

mod common;

use common::*;
use kaa_devkit_argent::{AccountCoin, Coin, Controller};
use kaa_policy_recovery::{Kit, Recoverable, RecoverableState, Recovery};
use kaspa_consensus_core::{
    Hash,
    mass::transaction_estimated_serialized_size,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

// ---------------------------------------------------------------------------
// Three levels
// ---------------------------------------------------------------------------

/// One level of a chain: a recovery policy and its spend controller.
struct Level {
    /// The output the controller names for spending. A fixture here.
    spend_controller: Fixture,
    /// It names `spend_controller` for spending and the controller of the
    /// level below for recovery.
    controller: Recoverable,
}

impl Level {
    fn open(kit: &Kit<'_>, tag: u8, below: Recovery) -> Self {
        let spend_controller = Fixture::open(kit, tag);
        let controller = open_recoverable(kit, tag, spend_controller.id, below);
        Self { spend_controller, controller }
    }

    /// The controller on its spend path at input `input`, and what comes
    /// back for it: itself, unchanged.
    fn agreeing(&self, kit: &Kit<'_>, input: usize) -> (Extra, TransactionOutput) {
        (
            Extra::spending(kit, &self.controller),
            recoverable_output(kit, &self.controller, &self.controller.state, input),
        )
    }

    /// The controller on its recovery path at input `input`, coming back
    /// holding `next`.
    fn repaired(
        &self,
        kit: &Kit<'_>,
        next: &RecoverableState,
        input: usize,
    ) -> (Extra, TransactionOutput) {
        (
            Extra::recovering(kit, &self.controller, next),
            recoverable_output(kit, &self.controller, next, input),
        )
    }

    /// The level's spend controller at input `input`.
    fn spending(&self, input: usize) -> (Extra, TransactionOutput) {
        (self.spend_controller.input(), self.spend_controller.output(input))
    }
}

/// An account behind three levels. The account names the first level's
/// controller. Each level names the next as its recovery controller, and
/// the last names no recovery controller, ever.
struct Chained {
    kit: Kit<'static>,
    first: Level,
    second: Level,
    third: Level,
    account: AccountCoin,
    coin: Coin,
}

fn chained() -> Chained {
    let kit = kit();
    let third = Level::open(&kit, 0x13, Recovery::Never);
    let second = Level::open(&kit, 0x12, Recovery::Controller(third.controller.id));
    let first = Level::open(&kit, 0x11, Recovery::Controller(second.controller.id));
    let account = open_account_naming(&kit, 0x41, first.controller.id);
    let coin = deposit(&kit, account.id, 0x51, 10 * KAS);
    Chained { kit, first, second, third, account, coin }
}

/// `account` at input 0, coming back as it is.
fn staying(account: &AccountCoin) -> (Extra, TransactionOutput) {
    (Extra::account(account, account.account.controller), account_output(account, &account.account))
}

/// `coin` of `account` as an input, and its value back at the account's
/// address less the fee.
fn paying_the_fee(kit: &Kit<'_>, account: &AccountCoin, coin: &Coin) -> (Extra, TransactionOutput) {
    let change = TransactionOutput::new(
        coin.utxo.amount - FEE,
        kit.address(account.id).unwrap().script_public_key(),
    );
    (Extra::address(kit, account.id, coin.clone()), change)
}

impl Chained {
    /// The second level repairs the first beside the account. The account
    /// is input 0, the first level's controller takes its recovery path at
    /// input 1 and comes back holding `next`, `beside` stands at input 2,
    /// and the second level's controller takes its spend path at input 3.
    /// A coin at the account's address pays the fee. `beside` is the second
    /// level's spend controller, unless a test puts another output there.
    /// With `with_controller` false the second level's controller is left
    /// out.
    fn second_repairs_first(
        &self,
        next: &RecoverableState,
        beside: &Fixture,
        with_controller: bool,
    ) -> Layout {
        let kit = &self.kit;
        let mut pairs = vec![
            staying(&self.account),
            self.first.repaired(kit, next, 1),
            (beside.input(), beside.output(2)),
        ];
        if with_controller {
            pairs.push(self.second.agreeing(kit, 3));
        }
        pairs.push(paying_the_fee(kit, &self.account, &self.coin));
        Layout::paired(pairs)
    }
}

#[test]
fn the_second_level_repairs_the_first() {
    // Shows: a recovery controller that is itself a recovery
    // policy repairs the level above it. The second level's spend
    // controller stands at input 2, the second level's controller takes
    // its spend path at input 3 and comes back unchanged, and the first
    // level's controller takes its recovery path at input 1 and comes back
    // naming a fresh spend controller. Two controllers of one script
    // stand in one transaction.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState {
        spend: fresh.id,
        recovery: Recovery::Controller(scene.second.controller.id),
    };
    let (tx, entries) =
        scene.second_repairs_first(&next, &scene.second.spend_controller, true).build();
    assert_eq!(entries.len(), 5);
    assert_accepted(&tx, &entries);
    let script = |index: usize| &entries[index].script_public_key;
    assert_eq!(script(1), &scene.first.controller.coin.utxo.script_public_key);
    assert_eq!(script(3), &scene.second.controller.coin.utxo.script_public_key);

    // The fresh spend controller pays from the same account, and the
    // first level still names the second for the next repair.
    let account = scene.account.successor(&scene.account.account, &tx, 0).unwrap();
    let first = scene.first.controller.successor(&next, &tx, 1).unwrap();
    first.check_named_by(kit, &account).unwrap();
    assert_eq!(first.state.recovery, Recovery::Controller(scene.second.controller.id));
    let change = Coin::from_output(&tx, 4).unwrap();
    let (paid, entries) = payment(kit, &account, &first, Some(&fresh), &change).build();
    assert_accepted(&paid, &entries);

    // The spend controller that was replaced opens nothing afterwards.
    let (stale, entries) =
        payment(kit, &account, &first, Some(&scene.first.spend_controller), &change).build();
    assert_refused_by(&stale, &entries, &[AT_CONTROLLER]);
}

#[test]
fn a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_beside_the_output_it_names()
{
    // Shows: the first level's recovery path asks for the second level's
    // controller, not for the second level's spend controller. And the
    // second level's controller agrees only beside the output it names.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState {
        spend: fresh.id,
        recovery: Recovery::Controller(scene.second.controller.id),
    };

    // The second level's spend controller, without the second level's
    // controller. The first level's controller refuses.
    let (tx, entries) =
        scene.second_repairs_first(&next, &scene.second.spend_controller, false).build();
    assert_refused_by(&tx, &entries, &[1]);

    // The second level's controller beside an output it does not name:
    // the third level's spend controller. The first level's controller
    // sees the second among the inputs and passes. The second refuses,
    // and one refused input makes the transaction invalid.
    let (tx, entries) =
        scene.second_repairs_first(&next, &scene.third.spend_controller, true).build();
    assert_refused_by(&tx, &entries, &[3]);

    // The third level in the second's place, complete and willing: its
    // controller on its spend path beside its spend controller. The first
    // level names the second. A controller of the same script further
    // down is not it.
    let layout = Layout::paired(vec![
        staying(&scene.account),
        scene.first.repaired(kit, &next, 1),
        scene.third.spending(2),
        scene.third.agreeing(kit, 3),
        paying_the_fee(kit, &scene.account, &scene.coin),
    ]);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[1]);
}

/// The third level repairs the second and the first beside the account.
/// The account is input 0, the first level's controller takes its recovery
/// path at input 1 and the second level's at input 2. The third level's
/// spend controller stands at input 3, and the third level's controller
/// takes its spend path right after it, at input 4. A coin of the account
/// pays the fee.
fn third_repairs_both(
    scene: &Chained,
    first_next: &RecoverableState,
    second_next: &RecoverableState,
) -> Layout {
    let kit = &scene.kit;
    Layout::paired(vec![
        staying(&scene.account),
        scene.first.repaired(kit, first_next, 1),
        scene.second.repaired(kit, second_next, 2),
        scene.third.spending(3),
        scene.third.agreeing(kit, 4),
        paying_the_fee(kit, &scene.account, &scene.coin),
    ])
}

#[test]
fn the_last_level_repairs_every_level_above_it_in_one_transaction() {
    // Shows: the second level's controller takes its recovery path at
    // input 2, beside the third level's controller on its spend path. That
    // puts the second level among the inputs, which is all the first
    // level's recovery path asks for, so the first is repaired in the same
    // transaction.
    let scene = chained();
    let kit = &scene.kit;
    let (fresh_first, fresh_second) = (Fixture::open(kit, 0x61), Fixture::open(kit, 0x62));
    let first_next = RecoverableState {
        spend: fresh_first.id,
        recovery: Recovery::Controller(scene.second.controller.id),
    };
    let second_next = RecoverableState {
        spend: fresh_second.id,
        recovery: Recovery::Controller(scene.third.controller.id),
    };
    let (tx, entries) = third_repairs_both(&scene, &first_next, &second_next).build();
    assert_eq!(entries.len(), 6);
    assert_accepted(&tx, &entries);

    // The first level works again with its fresh spend controller.
    let account = scene.account.successor(&scene.account.account, &tx, 0).unwrap();
    let first = scene.first.controller.successor(&first_next, &tx, 1).unwrap();
    let change = Coin::from_output(&tx, 5).unwrap();
    let (paid, entries) = payment(kit, &account, &first, Some(&fresh_first), &change).build();
    assert_accepted(&paid, &entries);

    // So does the second: beside its fresh spend controller it repairs
    // the first once more.
    let second = Level {
        spend_controller: fresh_second,
        controller: scene.second.controller.successor(&second_next, &tx, 2).unwrap(),
    };
    let again = Fixture::open(kit, 0x63);
    let next =
        RecoverableState { spend: again.id, recovery: Recovery::Controller(second.controller.id) };
    let layout = Layout::paired(vec![
        staying(&account),
        (Extra::recovering(kit, &first, &next), recoverable_output(kit, &first, &next, 1)),
        second.spending(2),
        second.agreeing(kit, 3),
        paying_the_fee(kit, &account, &change),
    ]);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);
}

/// The third level repairs the second, and nothing of the first level is
/// in the transaction: the third level's controller on its spend path at
/// input 0, the second level's controller on its recovery path at input 1,
/// the third level's spend controller at input 2, and a coin of whoever
/// builds it, which pays the fee.
fn third_repairs_second(scene: &Chained, next: &RecoverableState) -> Layout {
    let kit = &scene.kit;
    Layout::paired(vec![
        scene.third.agreeing(kit, 0),
        scene.second.repaired(kit, next, 1),
        scene.third.spending(2),
        payer(),
    ])
}

#[test]
fn a_lower_level_is_repaired_without_the_account() {
    // Shows: a repair further down the chain holds neither the account
    // nor the first level's controller. The first level names the second
    // by its covenant ID, which a repair does not change, so the repaired
    // second level serves the first as before.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState {
        spend: fresh.id,
        recovery: Recovery::Controller(scene.third.controller.id),
    };
    let (tx, entries) = third_repairs_second(&scene, &next).build();
    assert_eq!(entries.len(), 4);
    assert_accepted(&tx, &entries);
    for absent in [&scene.account.coin, &scene.first.controller.coin, &scene.coin] {
        assert!(tx.inputs.iter().all(|input| input.previous_outpoint != absent.outpoint));
    }

    // The second level, beside its fresh spend controller, repairs the
    // first. The account and the first level's controller are the outputs
    // they were before.
    let second = Level {
        spend_controller: fresh,
        controller: scene.second.controller.successor(&next, &tx, 1).unwrap(),
    };
    assert_eq!(Recovery::Controller(second.controller.id), scene.first.controller.state.recovery);
    let renewed = Fixture::open(kit, 0x62);
    let first_next = RecoverableState {
        spend: renewed.id,
        recovery: Recovery::Controller(second.controller.id),
    };
    let layout = Layout::paired(vec![
        staying(&scene.account),
        scene.first.repaired(kit, &first_next, 1),
        second.spending(2),
        second.agreeing(kit, 3),
        paying_the_fee(kit, &scene.account, &scene.coin),
    ]);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);
}

#[test]
fn the_last_level_names_no_recovery_controller_and_nothing_repairs_it() {
    // Shows: the chain ends. The third level names `Recovery::Never`, so
    // its recovery slot holds zero, and no input carries covenant ID zero.
    // The library refuses the path. Past the library, the script refuses
    // it beside an ordinary coin, beside the level's own spend controller
    // and beside the whole second level.
    let scene = chained();
    let kit = &scene.kit;
    assert_eq!(scene.third.controller.state.recovery, Recovery::Never);
    assert_eq!(scene.third.controller.state.recovery_id(), Hash::default());
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState { spend: fresh.id, recovery: Recovery::Never };
    let refusal = scene.third.controller.recovery_policy(kit, &next).unwrap_err().to_string();
    assert_eq!(refusal, "the recovery path of this recovery policy never opens");

    // Beside an ordinary coin, its own spend controller and the whole
    // second level, the third level's controller refuses.
    let layout = Layout::paired(vec![
        payer(),
        scene.third.repaired(kit, &next, 1),
        scene.third.spending(2),
        scene.second.agreeing(kit, 3),
        scene.second.spending(4),
    ]);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[1]);
}

// ---------------------------------------------------------------------------
// Where a controller stands
// ---------------------------------------------------------------------------

#[test]
fn the_controller_stands_at_any_input_and_its_successor_at_any_output() {
    // Shows: the script fixes no input index and no output index. The
    // third level repairs the second with the four inputs in four orders.
    // The controller on its spend path stands at each of the four inputs,
    // and the controller on its recovery path at inputs 1, 2 and 3. In
    // each of the four, every one of the 24 orders of the outputs passes:
    // each successor is bound to its input wherever it stands, and the
    // library finds both controllers' successors there. The next test says
    // what holds for the input right before the controller on its spend
    // path: in each order here that is nothing or the fixture.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState {
        spend: fresh.id,
        recovery: Recovery::Controller(scene.third.controller.id),
    };
    let (agreeing, repaired, spending, paying) = (0, 1, 2, 3);
    let part = |which: usize, at: usize| match which {
        0 => scene.third.agreeing(kit, at),
        1 => scene.second.repaired(kit, &next, at),
        2 => scene.third.spending(at),
        _ => payer(),
    };
    let laid_out = |order: [usize; 4]| {
        Layout::paired(order.iter().enumerate().map(|(at, which)| part(*which, at)).collect())
    };
    let mut passed = 0;
    for order in [
        [agreeing, repaired, spending, paying],
        [spending, agreeing, repaired, paying],
        [paying, spending, agreeing, repaired],
        [paying, repaired, spending, agreeing],
    ] {
        let layout = laid_out(order);
        let at = |which: usize| order.iter().position(|part| *part == which).unwrap();
        for outputs in orders(4) {
            let shuffled = Layout {
                inputs: layout.inputs.clone(),
                outputs: outputs.iter().map(|o| layout.outputs[*o].clone()).collect(),
            };
            let (tx, entries) = shuffled.build();
            assert_accepted(&tx, &entries);
            let found = |controller: &Recoverable, state: &RecoverableState, input: usize| {
                controller.successor(state, &tx, input).unwrap().coin.outpoint.index as usize
            };
            let third = &scene.third.controller;
            assert_eq!(
                found(third, &third.state, at(agreeing)),
                outputs.iter().position(|o| *o == at(agreeing)).unwrap()
            );
            assert_eq!(
                found(&scene.second.controller, &next, at(repaired)),
                outputs.iter().position(|o| *o == at(repaired)).unwrap()
            );
            passed += 1;
        }
    }
    assert_eq!(passed, 96);
}

#[test]
fn beside_a_controller_on_its_spend_path_the_input_right_before_it_comes_back_with_the_script_it_had()
 {
    // Shows: the spend path's rule about the input right before the
    // controller holds for whatever stands there, not only for an account.
    // It limits where the other inputs of a repair may stand: what stands
    // right before the level that agrees must authorize an output, and
    // the first it authorizes must hold the script it had. At input 0
    // nothing stands before the controller, and the rule asks for
    // nothing.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState {
        spend: fresh.id,
        recovery: Recovery::Controller(scene.third.controller.id),
    };

    // The controller that is repaired stands right before the level that
    // agrees. Its script changes with its names. The level below it
    // refuses, at input 1 and behind a coin at input 2.
    let right_before = |next: &RecoverableState| {
        Layout::paired(vec![
            scene.second.repaired(kit, next, 0),
            scene.third.agreeing(kit, 1),
            scene.third.spending(2),
            payer(),
        ])
    };
    let (tx, entries) = right_before(&next).build();
    assert_refused_by(&tx, &entries, &[1]);
    let behind_a_coin = Layout::paired(vec![
        payer(),
        scene.second.repaired(kit, &next, 1),
        scene.third.agreeing(kit, 2),
        scene.third.spending(3),
    ]);
    let (tx, entries) = behind_a_coin.build();
    assert_refused_by(&tx, &entries, &[2]);
    // A recovery that installs the names the controller holds leaves the
    // script as it was, and passes.
    let (tx, entries) = right_before(&scene.second.controller.state).build();
    assert_accepted(&tx, &entries);

    // The level that agrees at input 0, right before the controller that
    // is repaired: nothing stands before it.
    let (tx, entries) = Layout::paired(vec![
        scene.third.agreeing(kit, 0),
        scene.second.repaired(kit, &next, 1),
        scene.third.spending(2),
        payer(),
    ])
    .build();
    assert_accepted(&tx, &entries);

    // An ordinary coin right before the level that agrees. It belongs to
    // no covenant, so the engine counts no output for it, and the level on
    // its spend path refuses, even with the coin's change paid to the
    // script it had.
    // Its spend controller right before it instead, whose successor stands
    // at another output than its index, and the repair passes.
    let coin_before = || {
        Layout::paired(vec![
            scene.second.repaired(kit, &next, 0),
            scene.third.spending(1),
            payer(),
            scene.third.agreeing(kit, 3),
        ])
    };
    let (tx, entries) = coin_before().build();
    assert_eq!(tx.outputs[2].script_public_key, entries[2].script_public_key);
    assert_refused_by(&tx, &entries, &[3]);
    let mut layout = Layout::paired(vec![
        scene.second.repaired(kit, &next, 0),
        payer(),
        scene.third.spending(2),
        scene.third.agreeing(kit, 3),
    ]);
    layout.outputs.swap(0, 2);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);
}

#[test]
fn a_repair_by_a_level_of_this_script_moves_the_account_in_the_same_transaction() {
    // Shows: neither the recovery path of the first level nor the level
    // below it holds the account in place. The level below agrees through
    // its spend path, which holds the input right before it. The account
    // stands right before the first level, which takes its recovery path,
    // so the level below never stands right after the account. One
    // transaction passes through a lower level of this script and moves
    // the account.
    let scene = chained();
    let kit = &scene.kit;
    let away = Fixture::open(kit, 0x61);
    let elsewhere = kit.account(away.id).unwrap();
    let names = scene.first.controller.state;
    let moved = |at: usize| {
        (
            Extra::account(&scene.account, elsewhere.controller),
            back(&scene.account.coin, elsewhere.script_public_key(), scene.account.id, at),
        )
    };

    // The second level's controller right after its spend controller, and
    // at input 0 in front of the account. Every input passes, and the
    // account names `away`.
    let layouts = [
        Layout::paired(vec![
            moved(0),
            scene.first.repaired(kit, &names, 1),
            scene.second.spending(2),
            scene.second.agreeing(kit, 3),
            paying_the_fee(kit, &scene.account, &scene.coin),
        ]),
        Layout::paired(vec![
            scene.second.agreeing(kit, 0),
            moved(1),
            scene.first.repaired(kit, &names, 2),
            scene.second.spending(3),
            paying_the_fee(kit, &scene.account, &scene.coin),
        ]),
    ];
    for (layout, at) in layouts.iter().zip([0, 1]) {
        let (tx, entries) = layout.build();
        assert_accepted(&tx, &entries);
        let moved = scene.account.successor(&elsewhere, &tx, at).unwrap();
        assert_eq!(moved.account.controller, away.id);
    }

    // What the account holds is not held in place either. The same
    // transaction with the account as it was passes, and the coin leaves to
    // whoever built it. The spend controller of a lower level spends what
    // the account holds.
    let layout = Layout::paired(vec![
        staying(&scene.account),
        scene.first.repaired(kit, &names, 1),
        scene.second.spending(2),
        scene.second.agreeing(kit, 3),
        (Extra::address(kit, scene.account.id, scene.coin.clone()), pay(10 * KAS - FEE)),
    ]);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);

    // The one layout in which the level below would hold the account:
    // right after it. There the account asks for the first level, and
    // refuses. That is the account's rule about its controller, not a
    // limit on the level below.
    let layout = Layout::paired(vec![
        moved(0),
        scene.second.agreeing(kit, 1),
        scene.first.repaired(kit, &names, 2),
        scene.second.spending(3),
        paying_the_fee(kit, &scene.account, &scene.coin),
    ]);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[0, 1]);
}

// ---------------------------------------------------------------------------
// What it costs
// ---------------------------------------------------------------------------

/// What one transaction measures: inputs, outputs, estimated serialized
/// bytes, and the witness bytes and script units of each input.
#[derive(Debug, PartialEq, Eq)]
struct Size {
    inputs: usize,
    outputs: usize,
    bytes: u64,
    witness_bytes: Vec<usize>,
    script_units: Vec<u64>,
}

fn size(tx: &Transaction, entries: &[UtxoEntry]) -> Size {
    Size {
        inputs: tx.inputs.len(),
        outputs: tx.outputs.len(),
        bytes: transaction_estimated_serialized_size(tx),
        witness_bytes: tx.inputs.iter().map(|input| input.signature_script.len()).collect(),
        script_units: (0..entries.len()).map(|index| run(tx, entries, index).unwrap()).collect(),
    }
}

#[test]
fn what_the_controller_costs() {
    // Shows: sizes, printed with `--nocapture`. A transaction built by
    // hand here commits no compute budget, so no mass is given. Every
    // spend controller and every recovery controller is the fixture, so
    // the totals say nothing about an account behind a controller that
    // verifies a signature. The controller's own share does: its script,
    // its witness on each path, and what one more level adds.
    let bytes = scripts().script_bytes().unwrap();
    println!("script: recovery policy {bytes} bytes");

    // A payment of one coin through the controller, with the fixture in the
    // spend slot.
    let scene = scene();
    let kit = &scene.kit;
    let (through, entries) = scene.payment(Some(&scene.spender)).build();
    let through = size(&through, &entries);
    // The same payment by an account that names the fixture directly.
    let named = Fixture::open(kit, 0x25);
    let account = open_account_naming(kit, 0x42, named.id);
    let coin = deposit(kit, account.id, 0x52, 10 * KAS);
    let (direct, entries) = direct_payment(kit, &account, &named, &coin).build();
    let direct = size(&direct, &entries);
    println!("a payment of one coin through the controller: {through:?}");
    println!("the same payment with the fixture named directly: {direct:?}");
    println!("the controller adds {} bytes to the payment", through.bytes - direct.bytes);

    // A recovery by a fixture in the recovery slot, without the account.
    let (one_level, entries) =
        scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer)).build();
    let one_level = size(&one_level, &entries);
    println!("a recovery beside the fixture, without the account: {one_level:?}");

    // The recoveries of this file.
    let chain = chained();
    let kit = &chain.kit;
    let (fresh_first, fresh_second) = (Fixture::open(kit, 0x61), Fixture::open(kit, 0x62));
    let first_next = RecoverableState {
        spend: fresh_first.id,
        recovery: Recovery::Controller(chain.second.controller.id),
    };
    let second_next = RecoverableState {
        spend: fresh_second.id,
        recovery: Recovery::Controller(chain.third.controller.id),
    };
    let (tx, entries) =
        chain.second_repairs_first(&first_next, &chain.second.spend_controller, true).build();
    let second_repairs_first = size(&tx, &entries);
    println!("the second level repairs the first, beside the account: {second_repairs_first:?}");
    let (tx, entries) = third_repairs_both(&chain, &first_next, &second_next).build();
    let third_repairs_both = size(&tx, &entries);
    println!(
        "the third level repairs the second and the first, beside the account: {third_repairs_both:?}"
    );
    let (tx, entries) = third_repairs_second(&chain, &second_next).build();
    let lower = size(&tx, &entries);
    println!("the third level repairs the second, without the account: {lower:?}");

    println!(
        "one more level in a repair adds {} bytes",
        third_repairs_both.bytes - second_repairs_first.bytes
    );

    // The numbers as measured. If one of these fails, a script or a
    // layout changed: read the change, then record the new number here
    // and wherever a document quotes it.
    assert_eq!(bytes, 237);
    assert_eq!((through.bytes, direct.bytes), (1101, 716));
    assert_eq!(
        (through.witness_bytes[AT_CONTROLLER], one_level.witness_bytes[AT_CONTROLLER]),
        (244, 310)
    );
    assert_eq!(
        (one_level.bytes, second_repairs_first.bytes, third_repairs_both.bytes, lower.bytes),
        (934, 1553, 2004, 1319)
    );
}
