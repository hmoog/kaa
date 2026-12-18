//! A recovery controller that is itself a recovery policy: a chain of recoveries.
//!
//! A recovery policy names its recovery controller by covenant ID and asks it: about a change if
//! the policy is changed or its caller is, and about a spend otherwise. Another controller of the
//! same script can stand there. It answers a spend through its own spend path and a change through
//! its own recovery path, and so asks its spend controller or its recovery controller in turn.
//!
//! So each level adds one more controller that spends, and the chain has one controller that
//! changes things: the one the last level names for recovery.
//!
//! - The spend controller of the first level pays.
//! - The spend controller of a lower level pays too: every level above it takes its recovery path
//!   and comes back as it was. It changes no level and does not move the account.
//! - The recovery controller of the last level pays, replaces the names of every level and moves
//!   the account.
//!
//! Three levels are chained here. The script fixes no input index and no output index: a controller
//! is found by its covenant ID and a successor by its binding. The tests put the account at input
//! 0, each level right after the input that asks it, and the controller that decides after the last
//! level, and one test runs every order.
//!
//! **Every controller that decides is an open controller here**, the fixture of kaa-testing that
//! checks nothing (`OpenController`), where a real chain has a controller that verifies a
//! signature. Anybody can build every transaction below, so whatever still holds is enforced by the
//! recovery policy's script alone. `tests/signed_chain.rs` has a chain with a key chain in every
//! slot.
//!
//! The last test prints what the controller costs. Run it with `--nocapture`.
//!
//! Every result is an execution in Rusty Kaspa's script engine with covenant rules on. That is not
//! acceptance by a node. Nothing is submitted anywhere.

use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Keep},
};
use kaa_devkit_argent::{Kit, LiveExt};
use kaa_devkit_wallet::{AccountExt, Coin, Live};
use kaa_examples_policy_recovery_contract::{Error, Recovery, RecoveryPolicy, RecoveryPolicyExt};
use kaa_examples_policy_recovery_testing::*;
use kaa_testing::open::{OpenController, controller_after, controller_output};
use kaspa_consensus_core::{
    Hash,
    mass::transaction_estimated_serialized_size,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

// ---------------------------------------------------------------------------
// Three levels
// ---------------------------------------------------------------------------

/// One level of a chain: a recovery policy and its spend controller.
#[derive(Clone)]
struct Level {
    /// The output the controller names for spending. A fixture here.
    spend_controller: Live<OpenController>,
    /// It names `spend_controller` for spending and the controller of the level below for
    /// recovery.
    controller: Live<RecoveryPolicy>,
}

impl Level {
    fn open(kit: &Kit<'_>, tag: u8, below: Recovery) -> Self {
        let spend_controller = OpenController::open(kit, tag);
        let controller = open_policy(kit, tag, spend_controller.id, below);
        Self { spend_controller, controller }
    }

    /// The level with `spend` for its spend controller and its recovery controller as it is.
    fn renamed(&self, spend: &Live<OpenController>) -> RecoveryPolicy {
        RecoveryPolicy { spend: spend.id, ..self.controller.state }
    }
}

/// What a level does in a transaction: it takes its spend path and comes back as it was, or it
/// takes its recovery path and comes back holding the names given.
#[derive(Clone, Copy)]
enum Path {
    Spend,
    Recover(RecoveryPolicy),
}

/// An account behind three levels. The account names the first level's controller. Each level names
/// the next as its recovery controller, and the last names `last`, a fixture.
struct Chained {
    kit: Kit<'static>,
    first: Level,
    second: Level,
    third: Level,
    /// The recovery controller of the last level.
    last: Live<OpenController>,
    account: Live<Account>,
    coin: Coin,
}

fn chained() -> Chained {
    let kit = kit();
    let last = OpenController::open(&kit, 0x14);
    chained_ending(kit, Recovery::Controller(last.id), last)
}

/// The chain with `end` in the recovery slot of the last level.
fn chained_ending(kit: Kit<'static>, end: Recovery, last: Live<OpenController>) -> Chained {
    let third = Level::open(&kit, 0x13, end);
    let second = Level::open(&kit, 0x12, Recovery::Controller(third.controller.id));
    let first = Level::open(&kit, 0x11, Recovery::Controller(second.controller.id));
    let account = kit.open_account(0x41, first.controller.id);
    let coin = kit.deposit(account.id, 0x51, 10 * KAS);
    Chained { kit, first, second, third, last, account, coin }
}

/// `coin` of `account` as an input, and its value back at the account's address less the fee.
fn paying_the_fee(
    kit: &Kit<'_>,
    account: &Live<Account>,
    coin: &Coin,
) -> (Input, TransactionOutput) {
    let change = kit.change(account.id, coin.utxo.amount - FEE);
    (Input::address(account.id, coin.clone()), change)
}

/// A level at input `at` on `path`, beside the caller that `caller_ref` names, with its successor
/// at output `at`.
fn level_at(
    kit: &Kit<'_>,
    level: &Level,
    path: Path,
    caller_ref: kaa_core_account::CallerRef,
    at: usize,
) -> (Input, TransactionOutput) {
    let controller = &level.controller;
    match path {
        Path::Spend => (
            Input::spending_asked(kit, controller, caller_ref),
            controller.back(kit, &controller.state, at),
        ),
        Path::Recover(next) => (
            Input::recovering_asked(kit, controller, &next, caller_ref),
            controller.back(kit, &next, at),
        ),
    }
}

/// Whether a level on `path` is changed.
fn changes(level: &Level, path: Path) -> bool {
    matches!(path, Path::Recover(next) if next != level.controller.state)
}

/// A transaction through the levels of `way`, each right after the input that asks it, with
/// `decider` after the last and then `fee`. `caller` stands at input 0 and is changed if
/// `caller_changed`. Each controller receives the true reference to the input before it: as changed
/// if the caller is changed or a level before it is. A level on its spend path asks about a spend
/// whatever it is asked.
fn through(
    kit: &Kit<'_>,
    caller: (Input, TransactionOutput),
    caller_changed: bool,
    way: &[(&Level, Path)],
    decider: &Live<OpenController>,
    fee: (Input, TransactionOutput),
) -> Layout {
    let mut pairs = vec![caller];
    let mut changed = caller_changed;
    for (at, (level, path)) in way.iter().enumerate() {
        pairs.push(level_at(kit, level, *path, caller_at(at, changed), at + 1));
        changed = match path {
            Path::Spend => false,
            Path::Recover(_) => changed || changes(level, *path),
        };
    }
    let at = way.len() + 1;
    pairs.push((
        Input::controller_asked(decider, caller_at(at - 1, changed)),
        controller_output(kit, decider, at),
    ));
    pairs.push(fee);
    Layout::paired(pairs)
}

impl Chained {
    /// The account at input 0, coming back naming `controller`.
    fn account_naming(&self, controller: Hash) -> (Input, TransactionOutput) {
        let state = Account::try_new(controller).unwrap();
        (
            Input::account(&self.account, ChangeController(controller)),
            self.account.successor_output(&state, AT_ACCOUNT).unwrap(),
        )
    }

    /// [`through`] with the account as the caller, coming back naming `controller`, and a coin of
    /// the account that pays the fee and comes back at its address.
    fn spend(
        &self,
        controller: Hash,
        way: &[(&Level, Path)],
        decider: &Live<OpenController>,
    ) -> Layout {
        through(
            &self.kit,
            self.account_naming(controller),
            controller != self.account.state.controller,
            way,
            decider,
            paying_the_fee(&self.kit, &self.account, &self.coin),
        )
    }

    /// [`Chained::spend`] with the account as it is.
    fn kept(&self, way: &[(&Level, Path)], decider: &Live<OpenController>) -> Layout {
        self.spend(self.account.state.controller, way, decider)
    }

    /// `level` on its recovery path with its names as they are.
    fn passing(level: &Level) -> Path {
        Path::Recover(level.controller.state)
    }
}

#[test]
fn the_spend_controller_of_a_lower_level_pays_through_the_levels_above_it() {
    // Shows: a lower level is one more controller that spends. The first level takes its recovery
    // path and comes back as it was, which asks the second level about a spend, and the second
    // level answers through its spend path beside its spend controller. The same one level further
    // down. Two and three controllers of one script stand in one transaction.
    let scene = chained();
    let (first, second, third) = (&scene.first, &scene.second, &scene.third);
    let layout = scene
        .kept(&[(first, Chained::passing(first)), (second, Path::Spend)], &second.spend_controller);
    let (tx, entries) = layout.build();
    assert_eq!(entries.len(), 5);
    tx.assert_accepted(&entries);
    // The account and both levels come back with the scripts they had.
    for index in 0..3 {
        assert_eq!(tx.outputs[index].script_public_key, entries[index].script_public_key);
    }
    assert_eq!(entries[1].script_public_key, first.controller.coin.utxo.script_public_key);
    assert_eq!(entries[2].script_public_key, second.controller.coin.utxo.script_public_key);

    let way = [
        (first, Chained::passing(first)),
        (second, Chained::passing(second)),
        (third, Path::Spend),
    ];
    let (tx, entries) = scene.kept(&way, &third.spend_controller).build();
    assert_eq!(entries.len(), 6);
    tx.assert_accepted(&entries);

    // It also takes the coin out: the fee coin's value leaves to whoever built the transaction.
    let mut layout = scene.kept(&way, &third.spend_controller);
    *layout.outputs.last_mut().unwrap() = pay(10 * KAS - FEE);
    let (tx, entries) = layout.build();
    tx.assert_accepted(&entries);
}

#[test]
fn the_spend_controller_of_a_lower_level_changes_nothing_above_it() {
    // Shows: a level that is changed, or whose caller is, asks its recovery controller about a
    // change, and the spend path of the level below answers none. So beside the second level's
    // spend controller the first level keeps its names and the account stays. With the true
    // reference in its witness the second level refuses. With the reference to a caller that is
    // only spent there, the second level passes, and the first level refuses: that reference is not
    // the one to it.
    let scene = chained();
    let kit = &scene.kit;
    let (first, second) = (&scene.first, &scene.second);
    let theirs = OpenController::open(kit, 0x61);
    let renamed = Path::Recover(first.renamed(&theirs));
    let own = scene.account.state.controller;
    for (controller, path) in [
        // The first level comes back naming another spend controller.
        (own, renamed),
        // The account comes back naming another controller.
        (theirs.id, Chained::passing(first)),
        // Both.
        (theirs.id, renamed),
    ] {
        let mut layout = scene.spend(
            controller,
            &[(first, path), (second, Path::Spend)],
            &second.spend_controller,
        );
        let (tx, entries) = layout.build();
        tx.assert_refused_by(&entries, &[2]);
        layout.inputs[2] = Input::spending_asked(kit, &second.controller, caller_at(1, false));
        let (tx, entries) = layout.build();
        tx.assert_refused_by(&entries, &[1]);
    }

    // Nor does it change its own level: the second level's recovery path asks the third level,
    // which is not in the transaction.
    let way = [(first, Chained::passing(first)), (second, Path::Recover(second.renamed(&theirs)))];
    let (tx, entries) = scene.kept(&way, &second.spend_controller).build();
    tx.assert_refused_by(&entries, &[2]);
}

#[test]
fn the_recovery_controller_of_the_last_level_changes_every_level_and_moves_the_account() {
    // Shows: every level on its recovery path passes a change on, down to the recovery controller
    // of the last level, which is asked about a change. Beside it, all three levels come back
    // naming fresh spend controllers in one transaction.
    let scene = chained();
    let kit = &scene.kit;
    let (first, second, third) = (&scene.first, &scene.second, &scene.third);
    let fresh = [
        OpenController::open(kit, 0x61),
        OpenController::open(kit, 0x62),
        OpenController::open(kit, 0x63),
    ];
    let next = [first.renamed(&fresh[0]), second.renamed(&fresh[1]), third.renamed(&fresh[2])];
    let way = [
        (first, Path::Recover(next[0])),
        (second, Path::Recover(next[1])),
        (third, Path::Recover(next[2])),
    ];
    let (tx, entries) = scene.kept(&way, &scene.last).build();
    assert_eq!(entries.len(), 6);
    tx.assert_accepted(&entries);

    // The account is the one it was, and each level names its fresh spend controller and the level
    // below as before.
    let account = scene.account.successor(&scene.account.state, &tx).unwrap();
    let renewed = |level: &Level, at: usize| Level {
        spend_controller: fresh[at - 1].clone(),
        controller: level.controller.successor(&next[at - 1], &tx).unwrap(),
    };
    let (first, second, third) = (renewed(first, 1), renewed(second, 2), renewed(third, 3));
    first.controller.check_named_by(kit, &account).unwrap();
    assert_eq!(first.controller.state.recovery, Recovery::Controller(second.controller.id));
    let change = Coin::from_output(&tx, 5).unwrap();
    // Another kit over the same scripts.
    let after = Chained {
        kit: kaa_examples_policy_recovery_testing::kit(),
        first,
        second,
        third,
        last: controller_after(&scene.last, &tx),
        account,
        coin: change,
    };
    let (first, second, third) = (&after.first, &after.second, &after.third);

    // The fresh spend controller of the first level pays, and the one it replaced opens nothing.
    let (paid, entries) =
        payment(kit, &after.account, &first.controller, Some(&first.spend_controller), &after.coin)
            .build();
    paid.assert_accepted(&entries);
    let (stale, entries) = payment(
        kit,
        &after.account,
        &first.controller,
        Some(&scene.first.spend_controller),
        &after.coin,
    )
    .build();
    stale.assert_refused_by(&entries, &[AT_CONTROLLER]);
    // The fresh spend controller of the second level pays through the first.
    let way = [(first, Chained::passing(first)), (second, Path::Spend)];
    let (tx, entries) = after.kept(&way, &second.spend_controller).build();
    tx.assert_accepted(&entries);

    // The same controller moves the account, with every level as it is.
    let away = OpenController::open(kit, 0x64);
    let way = [
        (first, Chained::passing(first)),
        (second, Chained::passing(second)),
        (third, Chained::passing(third)),
    ];
    let (tx, entries) = after.spend(away.id, &way, &after.last).build();
    tx.assert_accepted(&entries);
    let moved = after.account.successor(&Account::try_new(away.id).unwrap(), &tx).unwrap();
    assert_eq!(moved.state.controller, away.id);

    // And it pays, asked about a spend: nothing is changed.
    let (tx, entries) = after.kept(&way, &after.last).build();
    tx.assert_accepted(&entries);
}

#[test]
fn a_level_is_asked_only_through_the_controller_that_names_it() {
    // Shows: the first level's recovery path asks the second level's controller, not the second
    // level's spend controller. And the second level's controller answers only beside the output it
    // names.
    let scene = chained();
    let (first, second, third) = (&scene.first, &scene.second, &scene.third);

    // The second level's spend controller, without the second level's controller. The first level's
    // controller refuses.
    let (tx, entries) =
        scene.kept(&[(first, Chained::passing(first))], &second.spend_controller).build();
    tx.assert_refused_by(&entries, &[1]);

    // The second level's controller beside an output it does not name: the third level's spend
    // controller. The first level's controller finds the second, which receives the reference to
    // the first, and passes. The second refuses, and one refused input makes the transaction
    // invalid.
    let way = [(first, Chained::passing(first)), (second, Path::Spend)];
    let (tx, entries) = scene.kept(&way, &third.spend_controller).build();
    tx.assert_refused_by(&entries, &[2]);

    // The third level in the second's place, complete and willing: its controller on its spend path
    // beside its spend controller. The first level names the second. A controller of the same
    // script further down is not it.
    let way = [(first, Chained::passing(first)), (third, Path::Spend)];
    let (tx, entries) = scene.kept(&way, &third.spend_controller).build();
    tx.assert_refused_by(&entries, &[1]);
}

#[test]
fn a_lower_level_is_repaired_without_the_account() {
    // Shows: a repair further down the chain holds neither the account nor the first level's
    // controller. The second level takes its recovery path and comes back naming a fresh spend
    // controller, the third level passes the change on, and the recovery controller of the last
    // level decides. The first level names the second by its covenant ID, which a repair does not
    // change, so the repaired second level serves the first as before.
    let scene = chained();
    let kit = &scene.kit;
    let (first, second, third) = (&scene.first, &scene.second, &scene.third);
    let fresh = OpenController::open(kit, 0x61);
    let next = second.renamed(&fresh);
    // A coin of whoever builds it stands at input 0. No caller holds the second level's witness to
    // a caller reference there.
    let repair = |decider: &Live<OpenController>, lowest: Path| {
        let way = [(second, Path::Recover(next)), (third, lowest)];
        through(kit, payer(), false, &way, decider, payer_of(0xef)).build()
    };
    let (tx, entries) = repair(&scene.last, Chained::passing(third));
    assert_eq!(entries.len(), 5);
    tx.assert_accepted(&entries);
    for absent in [&scene.account.coin, &first.controller.coin, &scene.coin] {
        assert!(tx.inputs.iter().all(|input| input.previous_outpoint != absent.outpoint));
    }

    // The third level's spend controller does not repair the second: asked about a change, the
    // third level's spend path refuses.
    let (refused, entries) = repair(&third.spend_controller, Path::Spend);
    refused.assert_refused_by(&entries, &[2]);

    // The second level, beside its fresh spend controller, pays for the account through the first.
    // The account and the first level's controller are the outputs they were before.
    let renewed = Level {
        spend_controller: fresh,
        controller: second.controller.successor(&next, &tx).unwrap(),
    };
    assert_eq!(Recovery::Controller(renewed.controller.id), first.controller.state.recovery);
    let way = [(first, Chained::passing(first)), (&renewed, Path::Spend)];
    let (tx, entries) = scene.kept(&way, &renewed.spend_controller).build();
    tx.assert_accepted(&entries);
}

/// A coin of whoever builds a transaction with `tag`, and its change: a second one beside
/// [`payer`].
fn payer_of(tag: u8) -> (Input, TransactionOutput) {
    (Input::ordinary(Coin::ordinary(tag, KAS)), pay(KAS - FEE))
}

#[test]
fn a_chain_that_ends_in_no_recovery_controller_only_spends() {
    // Shows: the chain ends. Here the third level names `Recovery::Never`, so its recovery slot
    // holds zero, and no input carries covenant ID zero. The library refuses the path, and past the
    // library the script does. Then no controller is ever asked about a change and answers: every
    // spend controller pays, and nothing replaces a name or moves the account.
    let kit = kit();
    let unnamed = OpenController::open(&kit, 0x14);
    let scene = chained_ending(kit, Recovery::Never, unnamed);
    let kit = &scene.kit;
    let (first, second, third) = (&scene.first, &scene.second, &scene.third);
    assert_eq!(third.controller.state.recovery_id(), Hash::default());
    let fresh = OpenController::open(kit, 0x61);
    let repair = third.controller.on_recovery_path(kit, &third.renamed(&fresh));
    assert_eq!(own_refusal(repair), Error::NeverOpens);

    // Every spend controller pays.
    let passing = Chained::passing;
    let ways = [
        vec![(first, Path::Spend)],
        vec![(first, passing(first)), (second, Path::Spend)],
        vec![(first, passing(first)), (second, passing(second)), (third, Path::Spend)],
    ];
    for way in &ways {
        let decider = &way.last().unwrap().0.spend_controller;
        let (tx, entries) = scene.kept(way, decider).build();
        tx.assert_accepted(&entries);
    }

    // A change reaches the third level, whose spend path answers none and whose recovery path never
    // opens: beside its spend controller and beside an output nobody names.
    let renamed = Path::Recover(first.renamed(&fresh));
    let way = [(first, renamed), (second, passing(second)), (third, Path::Spend)];
    let (tx, entries) = scene.kept(&way, &third.spend_controller).build();
    tx.assert_refused_by(&entries, &[3]);
    for decider in [&third.spend_controller, &scene.last] {
        let way = [(first, renamed), (second, passing(second)), (third, passing(third))];
        let (tx, entries) = scene.kept(&way, decider).build();
        tx.assert_refused_by(&entries, &[3]);
    }
}

// ---------------------------------------------------------------------------
// Where a controller stands
// ---------------------------------------------------------------------------

#[test]
fn the_controllers_stand_at_any_input_and_their_successors_at_any_output() {
    // Shows: the script fixes no input index and no output index. The second level's spend
    // controller pays through the first level: the account, the two levels, the spend controller
    // and the coin in all 120 orders, each controller receiving the reference to its caller where
    // that one stands. Every order passes, with the outputs in the order of the inputs and
    // reversed: each successor is bound to its input wherever it stands, and the library finds both
    // levels' successors there.
    let scene = chained();
    let kit = &scene.kit;
    let (first, second) = (&scene.first, &scene.second);
    let mut passed = 0;
    for order in orders(5) {
        let place = |which: usize| order.iter().position(|part| *part == which).unwrap();
        let part = |which: usize| match which {
            0 => (
                Input::account(&scene.account, Keep),
                scene.account.successor_output(&scene.account.state, place(0)).unwrap(),
            ),
            1 => {
                level_at(kit, first, Chained::passing(first), caller_at(place(0), false), place(1))
            }
            2 => level_at(kit, second, Path::Spend, caller_at(place(1), false), place(2)),
            3 => (
                Input::controller_asked(&second.spend_controller, caller_at(place(2), false)),
                controller_output(kit, &second.spend_controller, place(3)),
            ),
            _ => paying_the_fee(kit, &scene.account, &scene.coin),
        };
        let layout = Layout::paired(order.iter().map(|which| part(*which)).collect());
        for reversed in [false, true] {
            let mut shuffled = layout.clone();
            if reversed {
                shuffled.outputs.reverse();
            }
            let (tx, entries) = shuffled.build();
            tx.assert_accepted(&entries);
            let at = |input: usize| if reversed { 4 - input } else { input };
            for (level, which) in [(first, 1), (second, 2)] {
                let found = level.controller.successor(&level.controller.state, &tx).unwrap();
                assert_eq!(found.coin.outpoint.index as usize, at(place(which)));
            }
            passed += 1;
        }
    }
    assert_eq!(passed, 240);
}

// ---------------------------------------------------------------------------
// What it costs
// ---------------------------------------------------------------------------

/// What one transaction measures: inputs, outputs, estimated serialized bytes, and the witness
/// bytes and script units of each input.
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
        script_units: (0..entries.len()).map(|index| tx.run(entries, index).unwrap()).collect(),
    }
}

#[test]
fn what_the_controller_costs() {
    // Shows: sizes, printed with `--nocapture`. A transaction built by hand here commits no compute
    // budget, so no mass is given. Every controller that decides is the fixture, so the totals say
    // nothing about an account behind a controller that verifies a signature. The controller's own
    // share does: its script, its witness on each path, and what one more level adds.
    let bytes = RecoveryPolicy::script_len(scripts()).unwrap();
    println!("script: recovery policy {bytes} bytes");

    // A payment of one coin through the controller, with the fixture in the spend slot.
    let scene = scene();
    let kit = &scene.kit;
    let (through, entries) = scene.payment(Some(&scene.spender)).build();
    let through = size(&through, &entries);
    // The same payment by an account that names the fixture directly.
    let named = OpenController::open(kit, 0x25);
    let account = kit.open_account(0x42, named.id);
    let coin = kit.deposit(account.id, 0x52, 10 * KAS);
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

    // The transactions of this file.
    let chain = chained();
    let kit = &chain.kit;
    let (first, second, third) = (&chain.first, &chain.second, &chain.third);
    let passing = Chained::passing;
    let (tx, entries) = chain
        .kept(&[(first, passing(first)), (second, Path::Spend)], &second.spend_controller)
        .build();
    let second_pays = size(&tx, &entries);
    println!("the second level's spend controller pays: {second_pays:?}");
    let way = [(first, passing(first)), (second, passing(second)), (third, Path::Spend)];
    let (tx, entries) = chain.kept(&way, &third.spend_controller).build();
    let third_pays = size(&tx, &entries);
    println!("the third level's spend controller pays: {third_pays:?}");
    let fresh = [
        OpenController::open(kit, 0x61),
        OpenController::open(kit, 0x62),
        OpenController::open(kit, 0x63),
    ];
    let way = [
        (first, Path::Recover(first.renamed(&fresh[0]))),
        (second, Path::Recover(second.renamed(&fresh[1]))),
        (third, Path::Recover(third.renamed(&fresh[2]))),
    ];
    let (tx, entries) = chain.kept(&way, &chain.last).build();
    let all_renamed = size(&tx, &entries);
    println!("the last recovery controller renames all three levels: {all_renamed:?}");

    println!("one more level in a payment adds {} bytes", third_pays.bytes - second_pays.bytes);

    // The numbers as measured. If one of these fails, a script or a layout changed: read the
    // change, then record the new number here and wherever a document quotes it.
    assert_eq!(bytes, 274);
    assert_eq!((through.bytes, direct.bytes), (1153, 727));
    assert_eq!(
        (through.witness_bytes[AT_CONTROLLER], one_level.witness_bytes[AT_CONTROLLER]),
        (285, 351)
    );
    assert_eq!(
        (one_level.bytes, second_pays.bytes, third_pays.bytes, all_renamed.bytes),
        (985, 1646, 2138, 2204)
    );
}
