//! A recovery controller that is itself a recoverable controller: a chain
//! of recoveries.
//!
//! A recoverable controller names its recovery controller by covenant ID
//! and asks for nothing more than an input of that covenant. Another
//! controller of the same script can stand there. It names a spend
//! controller and a recovery controller of its own. Three levels are
//! chained here, and the last one names the placeholder.
//!
//! When a lower level repairs the level above it, two controllers of this
//! script stand in one transaction: the upper one on its recovery path,
//! and the lower one on its spend path at a later input. The script fixes
//! no input index, only that the successor stands at the output with the
//! index the controller is spent at.
//!
//! **The spend controller of each level is a fixture that checks nothing
//! here** (`tests/contracts/open.ag`), where a real chain has a controller
//! that verifies a signature. Anybody can build every transaction below,
//! so whatever still holds is enforced by the recoverable controller's
//! script alone. `tests/signed_chain.rs` has a chain with a key chain at
//! every level.
//!
//! The last test prints what the controller costs. Run it with
//! `--nocapture`.
//!
//! Every result is an execution in Rusty Kaspa's script engine with
//! covenant rules on. That is not acceptance by a node. Nothing is
//! submitted anywhere.

mod common;

use common::*;
use kaa_account::{Account, AccountState, Coin};
use kaa_controller_recoverable::{Closed, Recoverable, RecoverableKit, RecoverableState};
use kaspa_consensus_core::{
    Hash,
    mass::transaction_estimated_serialized_size,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

// ---------------------------------------------------------------------------
// Three levels
// ---------------------------------------------------------------------------

/// One level of a chain: a recoverable controller and its spend controller.
struct Level {
    /// The output the controller names for spending. A fixture here.
    spend_controller: Fixture,
    /// It names `spend_controller` for spending and the controller of the
    /// level below for recovery.
    controller: Recoverable,
}

impl Level {
    fn open(kit: &RecoverableKit<'_>, tag: u8, below: Hash) -> Self {
        let spend_controller = Fixture::open(kit, tag);
        let controller = open_recoverable(kit, tag, spend_controller.id, below);
        Self { spend_controller, controller }
    }

    /// The controller on its spend path at input `input`, and what comes
    /// back for it: itself, unchanged.
    fn agreeing(&self, kit: &RecoverableKit<'_>, input: usize) -> (Extra, TransactionOutput) {
        (Extra::spending(kit, &self.controller), recoverable_output(kit, &self.controller, &self.controller.state, input))
    }

    /// The controller on its recovery path at input `input`, coming back
    /// holding `next`.
    fn repaired(&self, kit: &RecoverableKit<'_>, next: &RecoverableState, input: usize) -> (Extra, TransactionOutput) {
        (Extra::recovering(kit, &self.controller, next), recoverable_output(kit, &self.controller, next, input))
    }

    /// The level's spend controller at input `input`.
    fn spending(&self, input: usize) -> (Extra, TransactionOutput) {
        (self.spend_controller.input(), self.spend_controller.output(input))
    }
}

/// An account behind three levels. The account names the first level's
/// controller. Each level names the next as its recovery controller, and
/// the last names the placeholder.
struct Chained {
    kit: RecoverableKit<'static>,
    placeholder: Closed,
    first: Level,
    second: Level,
    third: Level,
    account: Account,
    asset: Coin,
}

fn chained() -> Chained {
    let kit = kit();
    let placeholder = open_placeholder(&kit, 0x70);
    let third = Level::open(&kit, 0x13, placeholder.id);
    let second = Level::open(&kit, 0x12, third.controller.id);
    let first = Level::open(&kit, 0x11, second.controller.id);
    let account = open_account_naming(&kit, 0x41, first.controller.id);
    let asset = deposit(&kit, account.id, 0x51, 10 * KAS);
    Chained { kit, placeholder, first, second, third, account, asset }
}

/// `account` at input 0, coming back as it is.
fn staying(kit: &RecoverableKit<'_>, account: &Account) -> (Extra, TransactionOutput) {
    (Extra::account(kit, account, account.state.controller), account_output(kit, account, &account.state))
}

/// `asset` of `account` as an input, and its value back at the account's
/// address less the fee.
fn paying_the_fee(kit: &RecoverableKit<'_>, account: &Account, asset: &Coin) -> (Extra, TransactionOutput) {
    let change = TransactionOutput::new(asset.utxo.amount - FEE, kit.asset_script(account.id).unwrap());
    (Extra::asset(kit, account.id, asset.clone()), change)
}

impl Chained {
    /// The second level repairs the first beside the account. The account
    /// is input 0, the first level's controller takes its recovery path at
    /// input 1 and comes back holding `next`, `beside` stands at input 2,
    /// and the second level's controller takes its spend path at input 3.
    /// An asset of the account pays the fee. `beside` is the second
    /// level's spend controller, unless a test puts another output there.
    /// With `with_controller` false the second level's controller is left
    /// out.
    fn second_repairs_first(&self, next: &RecoverableState, beside: &Fixture, with_controller: bool) -> Layout {
        let kit = &self.kit;
        let mut pairs = vec![staying(kit, &self.account), self.first.repaired(kit, next, 1), (beside.input(), beside.output(2))];
        if with_controller {
            pairs.push(self.second.agreeing(kit, 3));
        }
        pairs.push(paying_the_fee(kit, &self.account, &self.asset));
        Layout::paired(pairs)
    }
}

#[test]
fn the_second_level_repairs_the_first() {
    // Shows: a recovery controller that is itself a recoverable
    // controller repairs the level above it. The second level's spend
    // controller stands at input 2, the second level's controller takes
    // its spend path at input 3 and comes back unchanged, and the first
    // level's controller takes its recovery path at input 1 and comes back
    // naming a fresh spend controller. Two controllers of one script
    // stand in one transaction.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState { spend: fresh.id, recovery: scene.second.controller.id };
    let (tx, entries) = scene.second_repairs_first(&next, &scene.second.spend_controller, true).build();
    assert_eq!(entries.len(), 5);
    assert_accepted(&tx, &entries);
    let script = |index: usize| &entries[index].script_public_key;
    assert_eq!(script(1), &scene.first.controller.coin.utxo.script_public_key);
    assert_eq!(script(3), &scene.second.controller.coin.utxo.script_public_key);

    // The fresh spend controller pays from the same account, and the
    // first level still names the second for the next repair.
    let account = scene.account.successor(&scene.account.state, &tx).unwrap();
    let first = scene.first.controller.successor(&next, &tx, 1).unwrap();
    first.check_named_by(kit, &account).unwrap();
    assert_eq!(first.state.recovery, scene.second.controller.id);
    let change = Coin::from_output(&tx, 4).unwrap();
    let (paid, entries) = payment(kit, &account, &first, Some(&fresh), &change).build();
    assert_accepted(&paid, &entries);

    // The spend controller that was replaced opens nothing any more.
    let (stale, entries) = payment(kit, &account, &first, Some(&scene.first.spend_controller), &change).build();
    assert_refused_by(&stale, &entries, &[AT_CONTROLLER]);
}

#[test]
fn a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_beside_the_output_it_names() {
    // Shows: the first level's recovery path asks for the second level's
    // controller, not for the second level's spend controller. And the
    // second level's controller agrees only beside the output it names.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState { spend: fresh.id, recovery: scene.second.controller.id };

    // The second level's spend controller, without the second level's
    // controller. The first level's controller refuses.
    let (tx, entries) = scene.second_repairs_first(&next, &scene.second.spend_controller, false).build();
    assert_refused_by(&tx, &entries, &[1]);

    // The second level's controller beside an output it does not name:
    // the third level's spend controller. The first level's controller
    // sees the second among the inputs and passes. The second refuses,
    // and one refused input makes the transaction invalid.
    let (tx, entries) = scene.second_repairs_first(&next, &scene.third.spend_controller, true).build();
    assert_refused_by(&tx, &entries, &[3]);

    // The third level in the second's place, complete and willing: its
    // controller on its spend path beside its spend controller. The first
    // level names the second. A controller of the same script further
    // down is not it.
    let layout = Layout::paired(vec![
        staying(kit, &scene.account),
        scene.first.repaired(kit, &next, 1),
        scene.third.spending(2),
        scene.third.agreeing(kit, 3),
        paying_the_fee(kit, &scene.account, &scene.asset),
    ]);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[1]);
}

#[test]
fn the_last_level_repairs_every_level_above_it_in_one_transaction() {
    // Shows: the third level's spend controller stands at input 2 and
    // the third level's controller takes its spend path at input 4. The
    // second level's controller takes its recovery path at input 3. That
    // puts the second level among the inputs, which is all the first
    // level's recovery path asks for, so the first is repaired in the same
    // transaction.
    let scene = chained();
    let kit = &scene.kit;
    let (fresh_first, fresh_second) = (Fixture::open(kit, 0x61), Fixture::open(kit, 0x62));
    let first_next = RecoverableState { spend: fresh_first.id, recovery: scene.second.controller.id };
    let second_next = RecoverableState { spend: fresh_second.id, recovery: scene.third.controller.id };
    let layout = Layout::paired(vec![
        staying(kit, &scene.account),
        scene.first.repaired(kit, &first_next, 1),
        scene.third.spending(2),
        scene.second.repaired(kit, &second_next, 3),
        scene.third.agreeing(kit, 4),
        paying_the_fee(kit, &scene.account, &scene.asset),
    ]);
    let (tx, entries) = layout.build();
    assert_eq!(entries.len(), 6);
    assert_accepted(&tx, &entries);

    // The first level works again with its fresh spend controller.
    let account = scene.account.successor(&scene.account.state, &tx).unwrap();
    let first = scene.first.controller.successor(&first_next, &tx, 1).unwrap();
    let change = Coin::from_output(&tx, 5).unwrap();
    let (paid, entries) = payment(kit, &account, &first, Some(&fresh_first), &change).build();
    assert_accepted(&paid, &entries);

    // So does the second: beside its fresh spend controller it repairs
    // the first once more.
    let second =
        Level { spend_controller: fresh_second, controller: scene.second.controller.successor(&second_next, &tx, 3).unwrap() };
    let again = Fixture::open(kit, 0x63);
    let next = RecoverableState { spend: again.id, recovery: second.controller.id };
    let layout = Layout::paired(vec![
        staying(kit, &account),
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
    Layout::paired(vec![scene.third.agreeing(kit, 0), scene.second.repaired(kit, next, 1), scene.third.spending(2), payer()])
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
    let next = RecoverableState { spend: fresh.id, recovery: scene.third.controller.id };
    let (tx, entries) = third_repairs_second(&scene, &next).build();
    assert_eq!(entries.len(), 4);
    assert_accepted(&tx, &entries);
    for absent in [&scene.account.coin, &scene.first.controller.coin, &scene.asset] {
        assert!(tx.inputs.iter().all(|input| input.previous_outpoint != absent.outpoint));
    }

    // The second level, beside its fresh spend controller, repairs the
    // first. The account and the first level's controller are the outputs
    // they were before.
    let second = Level { spend_controller: fresh, controller: scene.second.controller.successor(&next, &tx, 1).unwrap() };
    assert_eq!(second.controller.id, scene.first.controller.state.recovery);
    let renewed = Fixture::open(kit, 0x62);
    let first_next = RecoverableState { spend: renewed.id, recovery: second.controller.id };
    let layout = Layout::paired(vec![
        staying(kit, &scene.account),
        scene.first.repaired(kit, &first_next, 1),
        second.spending(2),
        second.agreeing(kit, 3),
        paying_the_fee(kit, &scene.account, &scene.asset),
    ]);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);
}

#[test]
fn the_last_level_names_the_placeholder_and_nothing_repairs_it() {
    // Shows: the chain ends. The third level's recovery path asks for the
    // placeholder, and the placeholder refuses. Nothing else in the chain
    // opens that path.
    let scene = chained();
    let kit = &scene.kit;
    assert_eq!(scene.third.controller.state.recovery, scene.placeholder.id);
    scene.placeholder.check(kit).unwrap();
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState { spend: fresh.id, recovery: scene.placeholder.id };

    // Beside the placeholder the third level's controller passes, and the
    // placeholder refuses.
    let layout = Layout::paired(vec![
        payer(),
        scene.third.repaired(kit, &next, 1),
        (Extra::placeholder(kit, &scene.placeholder), placeholder_output(&scene.placeholder, 2)),
    ]);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[2]);

    // Beside its own spend controller, and beside the whole second level,
    // the third level's controller refuses.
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
fn the_controller_stands_at_any_input_and_its_successor_at_the_output_of_the_same_index() {
    // Shows: the script fixes no input index. The third level repairs the
    // second with the four inputs in four orders. The controller on its
    // spend path stands at each of the four inputs, and the controller on
    // its recovery path at inputs 1, 2 and 3. Each successor stands at the
    // output with its controller's index, and a successor at another
    // output is refused by its controller. The next test says what holds
    // at input 0.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState { spend: fresh.id, recovery: scene.third.controller.id };
    let (agreeing, repaired, spending, paying) = (0, 1, 2, 3);
    let part = |which: usize, at: usize| match which {
        0 => scene.third.agreeing(kit, at),
        1 => scene.second.repaired(kit, &next, at),
        2 => scene.third.spending(at),
        _ => payer(),
    };
    let laid_out = |order: [usize; 4]| Layout::paired(order.iter().enumerate().map(|(at, which)| part(*which, at)).collect());
    for order in [
        [agreeing, repaired, spending, paying],
        [spending, agreeing, repaired, paying],
        [paying, spending, agreeing, repaired],
        [paying, repaired, spending, agreeing],
    ] {
        let (tx, entries) = laid_out(order).build();
        assert_accepted(&tx, &entries);
    }

    // The successor of the controller that is repaired changes places
    // with the successor of the fixture, which does not care where it
    // stands. Each is still admitted by its own input. The controller
    // refuses.
    let mut layout = laid_out([paying, repaired, spending, agreeing]);
    layout.outputs.swap(1, 2);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[1]);

    // The same for the controller on its spend path.
    let mut layout = laid_out([paying, repaired, spending, agreeing]);
    layout.outputs.swap(2, 3);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[3]);
}

#[test]
fn beside_a_controller_on_its_spend_path_input_0_comes_back_with_the_script_it_had() {
    // Shows: the spend path's rule about input 0 holds for whatever
    // stands there, not only for an account. It limits where the other
    // inputs of a repair may stand: what stands at input 0 must come back
    // at output 0 with the script it had.
    let scene = chained();
    let kit = &scene.kit;
    let fresh = Fixture::open(kit, 0x61);
    let next = RecoverableState { spend: fresh.id, recovery: scene.third.controller.id };

    // The controller that is repaired stands at input 0. Its script
    // changes with its names. The level below it, on its spend path at
    // input 1, refuses.
    let at_the_front = |next: &RecoverableState| {
        Layout::paired(vec![scene.second.repaired(kit, next, 0), scene.third.agreeing(kit, 1), scene.third.spending(2), payer()])
    };
    let (tx, entries) = at_the_front(&next).build();
    assert_refused_by(&tx, &entries, &[1]);
    // A recovery that installs the names the controller holds leaves the
    // script as it was, and passes.
    let (tx, entries) = at_the_front(&scene.second.controller.state).build();
    assert_accepted(&tx, &entries);

    // An ordinary coin at input 0. Its change at output 0 pays the script
    // it had, with another value, and the repair passes. With the change
    // paid to another script, the level on its spend path refuses.
    let behind_a_coin =
        || Layout::paired(vec![payer(), scene.second.repaired(kit, &next, 1), scene.third.spending(2), scene.third.agreeing(kit, 3)]);
    let (tx, entries) = behind_a_coin().build();
    assert_accepted(&tx, &entries);
    assert_ne!(tx.outputs[0].value, entries[0].amount);
    let mut layout = behind_a_coin();
    layout.outputs[0] = TransactionOutput::new(KAS - FEE, other_script());
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[3]);
}

#[test]
fn a_repair_by_a_level_of_this_script_moves_the_account_in_two_transactions_and_not_in_one() {
    // Shows: the recovery path of the first level does not hold the
    // account in place. The level below it does, because it agrees
    // through its spend path: that path returns input 0 as it was, and
    // beside the account input 0 is the account. So one transaction does
    // not both pass through a lower level of this script and move the
    // account. Two do.
    let scene = chained();
    let kit = &scene.kit;
    let away = Fixture::open(kit, 0x61);
    let elsewhere = AccountState::naming(away.id);
    let names = scene.first.controller.state;

    // One transaction: the second level opens the first level's recovery
    // path, and the account comes back naming another controller. The
    // account and the first level's controller pass. The second level's
    // controller refuses.
    let layout = Layout::paired(vec![
        (Extra::account(kit, &scene.account, elsewhere.controller), account_output(kit, &scene.account, &elsewhere)),
        scene.first.repaired(kit, &names, 1),
        scene.second.spending(2),
        scene.second.agreeing(kit, 3),
        paying_the_fee(kit, &scene.account, &scene.asset),
    ]);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[3]);

    // What the account holds is not held in place. The same transaction
    // with the account as it was passes, and the asset leaves to whoever
    // built it. The spend controller of a lower level spends what the
    // account holds.
    let layout = Layout::paired(vec![
        staying(kit, &scene.account),
        scene.first.repaired(kit, &names, 1),
        scene.second.spending(2),
        scene.second.agreeing(kit, 3),
        (Extra::asset(kit, scene.account.id, scene.asset.clone()), pay(10 * KAS - FEE)),
    ]);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);

    // Two transactions. In the first the second level installs, as the
    // first level's recovery controller, an output of another script:
    // here the fixture.
    let installed = RecoverableState { recovery: away.id, ..names };
    let (tx, entries) = scene.second_repairs_first(&installed, &scene.second.spend_controller, true).build();
    assert_accepted(&tx, &entries);
    let account = scene.account.successor(&scene.account.state, &tx).unwrap();
    let first = scene.first.controller.successor(&installed, &tx, 1).unwrap();
    // In the second that output opens the first level's recovery path.
    // No controller of this script is on its spend path, and the account
    // moves.
    let layout = Layout::paired(vec![
        (Extra::account(kit, &account, elsewhere.controller), account_output(kit, &account, &elsewhere)),
        (Extra::recovering(kit, &first, &installed), recoverable_output(kit, &first, &installed, 1)),
        (away.input(), away.output(2)),
        payer(),
    ]);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);
    let moved = account.successor(&elsewhere, &tx).unwrap();
    assert_eq!(moved.state.controller, away.id.as_bytes());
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
    println!("scripts: recoverable controller {} bytes, placeholder {} bytes", bytes.recoverable, bytes.closed);

    // A payment of one asset through the controller, with the fixture in
    // the spend slot.
    let scene = scene();
    let kit = &scene.kit;
    let (through, entries) = scene.payment(Some(&scene.spender)).build();
    let through = size(&through, &entries);
    // The same payment by an account that names the fixture directly.
    let named = Fixture::open(kit, 0x25);
    let account = open_account_naming(kit, 0x42, named.id);
    let asset = deposit(kit, account.id, 0x52, 10 * KAS);
    let (direct, entries) = direct_payment(kit, &account, &named, &asset).build();
    let direct = size(&direct, &entries);
    println!("a payment of one asset through the controller: {through:?}");
    println!("the same payment with the fixture named directly: {direct:?}");
    println!("the controller adds {} bytes to the payment", through.bytes - direct.bytes);

    // A recovery by a fixture in the recovery slot, without the account.
    let (one_level, entries) = scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer)).build();
    let one_level = size(&one_level, &entries);
    println!("a recovery beside the fixture, without the account: {one_level:?}");

    // The recoveries of this file.
    let chain = chained();
    let kit = &chain.kit;
    let (fresh_first, fresh_second) = (Fixture::open(kit, 0x61), Fixture::open(kit, 0x62));
    let first_next = RecoverableState { spend: fresh_first.id, recovery: chain.second.controller.id };
    let second_next = RecoverableState { spend: fresh_second.id, recovery: chain.third.controller.id };
    let (tx, entries) = chain.second_repairs_first(&first_next, &chain.second.spend_controller, true).build();
    let second_repairs_first = size(&tx, &entries);
    println!("the second level repairs the first, beside the account: {second_repairs_first:?}");
    let layout = Layout::paired(vec![
        staying(kit, &chain.account),
        chain.first.repaired(kit, &first_next, 1),
        chain.third.spending(2),
        chain.second.repaired(kit, &second_next, 3),
        chain.third.agreeing(kit, 4),
        paying_the_fee(kit, &chain.account, &chain.asset),
    ]);
    let (tx, entries) = layout.build();
    let third_repairs_both = size(&tx, &entries);
    println!("the third level repairs the second and the first, beside the account: {third_repairs_both:?}");
    let (tx, entries) = third_repairs_second(&chain, &second_next).build();
    let lower = size(&tx, &entries);
    println!("the third level repairs the second, without the account: {lower:?}");

    println!("one more level in a repair adds {} bytes", third_repairs_both.bytes - second_repairs_first.bytes);

    // The numbers as measured. If one of these fails, a script or a
    // layout changed: read the change, then record the new number here
    // and wherever a document quotes it.
    assert_eq!((bytes.recoverable, bytes.closed), (257, 109));
    assert_eq!((through.bytes, direct.bytes), (1224, 818));
    assert_eq!((through.witness_bytes[AT_CONTROLLER], one_level.witness_bytes[AT_CONTROLLER]), (265, 331));
    assert_eq!((one_level.bytes, second_repairs_first.bytes, third_repairs_both.bytes, lower.bytes), (955, 1697, 2169, 1361));
}
