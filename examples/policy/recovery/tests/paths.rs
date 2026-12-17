//! The two paths of the recovery policy, and a recovery slot that names no recovery controller.
//!
//! A recovery policy names two outputs by covenant ID: its spend controller and its recovery
//! controller. Each of its two paths asks one of them: that controller is among the inputs of the
//! transaction, and its witness starts with the reference to the policy, which names the input the
//! policy stands at and says whether the policy asks about a change or about a spend. The policy's
//! own witness starts with the reference to its caller, the account that names it.
//!
//! **Both slots hold a fixture that checks nothing here** (`tests/contracts/open.ag`). Anybody can
//! build every transaction below, so whatever still holds is enforced by the recovery policy's
//! script alone. `tests/signed_paths.rs` has the two paths with a signature scheme in the slots.
//! What a real spend or a real recovery may do is the business of the controller that stands in the
//! slot.
//!
//! The file has seven parts: the opening, the spend path, the recovery path, where the successor
//! stands, the caller references, a recovery slot that names no recovery controller, not yet or
//! never, and what the script does not refuse.
//!
//! Every result is an execution in Rusty Kaspa's script engine with covenant rules on. That is not
//! acceptance by a node. Nothing is submitted anywhere.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_core_account::AccountOperation::{ChangeController, Close};
use kaa_devkit_argent::{Controller, LiveExt};
use kaa_devkit_wallet::{Coin, Live};
use kaa_examples_policy_recovery::{Recoverable, RecoverableExt, Recovery};
use kaspa_consensus_core::{Hash, tx::TransactionOutput};
use kaspa_txscript_errors::TxScriptError;

// ---------------------------------------------------------------------------
// The opening
// ---------------------------------------------------------------------------

#[test]
fn a_controller_is_opened_as_one_output_that_holds_the_two_names() {
    // Shows: the library's check of an opening, on which every other test rests. The funding
    // transaction binds one output, and that output holds the controller's script with the two
    // names stated. The same transaction is no opening of a controller with other names: not with
    // the two swapped, and not with no recovery controller, yet or ever.
    let kit = kit();
    let (spender, recoverer) = (Fixture::open(&kit, 0x21), Fixture::open(&kit, 0x22));
    let names = Recoverable { spend: spender.id, recovery: Recovery::Controller(recoverer.id) };
    let coin = Coin::funding(0x31, 2, RESERVE + FEE);
    let opening = names.genesis(&kit, &coin, InputSigScript::ordinary(), RESERVE, &[]).unwrap();
    opening.assert_accepted(std::slice::from_ref(&coin.utxo));
    let controller = names.verify_genesis(&kit, &opening).unwrap();
    controller.check(&kit).unwrap();
    assert_eq!(controller.coin.utxo.amount, RESERVE);
    assert_eq!(opening.outputs.iter().filter(|output| output.covenant.is_some()).count(), 1);

    let swapped = Recoverable { spend: recoverer.id, recovery: Recovery::Controller(spender.id) };
    assert!(swapped.verify_genesis(&kit, &opening).is_err());
    for recovery in [Recovery::NotYet, Recovery::Never] {
        assert!(Recoverable { recovery, ..names }.verify_genesis(&kit, &opening).is_err());
    }
    // Nor is the output live under names it does not hold.
    let misread = Live { state: swapped, ..controller.clone() };
    assert!(misread.check(&kit).is_err());
}

// ---------------------------------------------------------------------------
// The spend path
// ---------------------------------------------------------------------------

#[test]
fn beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were() {
    // Shows: the spend path opens beside the output the controller names for spending, and it
    // returns the account and the controller with the script, the value and the lineage they had.
    let scene = scene();
    let (tx, entries) = scene.payment(Some(&scene.spender)).build();
    tx.assert_accepted(&entries);
    for (index, before, id) in [
        (AT_ACCOUNT, &scene.account.coin, scene.account.id),
        (AT_CONTROLLER, &scene.controller.coin, scene.controller.id),
    ] {
        let after = Coin::from_output(&tx, index as u32).unwrap();
        assert_eq!(after.utxo.script_public_key, before.utxo.script_public_key);
        assert_eq!(after.utxo.amount, before.utxo.amount);
        assert_eq!(after.utxo.covenant_id, Some(id));
    }

    // The controller's witness holds no secret: the reference to the account, which says where the
    // account stands and that it is only spent. Anybody can write it.
    assert_eq!(
        tx.inputs[AT_CONTROLLER].signature_script,
        scene
            .controller
            .state
            .spend_signature_script(&scene.kit, &caller_at(AT_ACCOUNT, false))
            .unwrap()
    );

    // The library reads both successors, and they pay again.
    let account = scene.account.successor(&scene.account.state, &tx).unwrap();
    let controller = scene.controller.successor(&scene.controller.state, &tx).unwrap();
    controller.check_named_by(&scene.kit, &account).unwrap();
    let spender = scene.spender.successor(&tx, AT_NAMED);
    let coin = scene.kit.deposit(account.id, 0x52, 10 * KAS);
    let again = Scene { account, controller, spender, coin, ..scene };
    let (tx, entries) = again.payment(Some(&again.spender)).build();
    tx.assert_accepted(&entries);
}

#[test]
fn only_the_output_it_names_for_spending_opens_the_spend_path() {
    // Shows: the spend path is refused without the spend controller, beside another output of the
    // same fixture script, and beside only the recovery controller. In each case the controller is
    // the one input that refuses.
    let scene = scene();

    // Nobody beside it. The account sees its controller and the coin sees its account.
    let (tx, entries) = scene.payment(None).build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // An output of the fixture script with another tag, one with the very same script and value in
    // another lineage, and the recovery controller. The controller names a covenant ID, not a
    // script.
    let twin = scene.spender.twin(&scene.kit);
    for other in [&scene.unnamed, &twin, &scene.recoverer] {
        let (tx, entries) = scene.payment(Some(other)).build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_spend_path_does_not_move_the_account() {
    // Shows: on the spend path the account cannot come back naming another controller. The
    // account's own script allows that, because its controller decides, and it says so to the
    // controller: the reference to it says changed. The spend path answers no change, and the
    // controller refuses. With the reference to an account that is only spent in the controller's
    // witness, the controller passes, and the account refuses: that reference is not the one to it.
    let scene = scene();
    let elsewhere = scene.kit.framework.account(scene.unnamed.id).unwrap();
    let mut layout = scene.payment(Some(&scene.spender));
    layout.inputs[AT_ACCOUNT] =
        Extra::account(&scene.account, ChangeController(elsewhere.controller));
    layout.outputs[AT_ACCOUNT] = scene.account.successor_output(&elsewhere, AT_ACCOUNT).unwrap();
    let (tx, entries) = layout.build();
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);
    layout.inputs[AT_CONTROLLER] =
        Extra::spending_asked(&scene.kit, &scene.controller, caller_at(AT_ACCOUNT, true));
    let (tx, entries) = layout.build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn the_spend_path_changes_neither_name() {
    // Shows: on the spend path the controller cannot come back naming another spend controller or
    // another recovery controller. Whatever speaks on the spend path would otherwise name its own
    // successor, or be rid of the recovery controller.
    let scene = scene();
    let names = scene.controller.state;
    for changed in [
        Recoverable { spend: scene.unnamed.id, ..names },
        Recoverable { recovery: Recovery::Controller(scene.unnamed.id), ..names },
    ] {
        let mut layout = scene.payment(Some(&scene.spender));
        layout.outputs[AT_CONTROLLER] = scene.controller.back(&scene.kit, &changed, AT_CONTROLLER);
        let (tx, entries) = layout.build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_spend_path_keeps_the_controllers_value() {
    // Shows: on the spend path the controller's value cannot change, in either direction. A spend
    // takes nothing out of the controller, and it puts nothing in.
    let scene = scene();
    let last = scene.payment(Some(&scene.spender)).outputs.len() - 1;

    let mut layout = scene.payment(Some(&scene.spender));
    layout.outputs[AT_CONTROLLER].value -= KAS;
    layout.outputs[last].value += KAS;
    let (tx, entries) = layout.build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let mut layout = scene.payment(Some(&scene.spender));
    layout.outputs[AT_CONTROLLER].value += 1;
    layout.outputs[last].value -= 1;
    let (tx, entries) = layout.build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn a_payment_passes_wherever_its_inputs_stand() {
    // Shows: no script says where an input stands. The account, the controller, its spend
    // controller and the coin in all 24 orders, each successor at the output of its input's index.
    // The controller's witness starts with the reference to the account where it stands, and the
    // spend controller's with the reference to the controller where it stands. Every order passes.
    let scene = scene();
    let mut passed = 0;
    for order in orders(4) {
        let place = |which: usize| order.iter().position(|part| *part == which).unwrap();
        let part = |which: usize| match which {
            0 => (
                scene.account_in(),
                scene.account.successor_output(&scene.account.state, place(0)).unwrap(),
            ),
            1 => (
                Extra::spending_asked(&scene.kit, &scene.controller, caller_at(place(0), false)),
                scene.controller.back(&scene.kit, &scene.controller.state, place(1)),
            ),
            2 => (
                scene.spender.input_asked(caller_at(place(1), false)),
                scene.spender.output(place(2)),
            ),
            _ => (scene.coin_in(), pay(10 * KAS - FEE)),
        };
        let (tx, entries) =
            Layout::paired(order.iter().map(|which| part(*which)).collect()).build();
        tx.assert_accepted(&entries);
        passed += 1;
    }
    assert_eq!(passed, 24);
}

// ---------------------------------------------------------------------------
// The recovery path
// ---------------------------------------------------------------------------

#[test]
fn beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names() {
    // Shows: the recovery path opens beside the output the controller names for recovery and
    // replaces both names. The transaction holds neither the account nor the spend controller, and
    // the account stays the output it was.
    let scene = scene();
    let second = Fixture::open(&scene.kit, 0x24);
    let next = Recoverable { spend: scene.unnamed.id, recovery: Recovery::Controller(second.id) };
    let (recovery, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    recovery.assert_accepted(&entries);

    // Three inputs: a coin that pays the fee, the controller and the recovery controller. The
    // script of the spend controller that is replaced is not revealed.
    assert_eq!(entries.len(), 3);
    for absent in [&scene.account.coin, &scene.spender.coin, &scene.coin] {
        assert!(recovery.inputs.iter().all(|input| input.previous_outpoint != absent.outpoint));
    }

    // The controller is the same lineage with another script, and the account, which was not
    // touched, still names it.
    let renewed = scene.controller.successor(&next, &recovery).unwrap();
    assert_eq!(renewed.id, scene.controller.id);
    assert_ne!(renewed.coin.utxo.script_public_key, scene.controller.coin.utxo.script_public_key);
    renewed.check_named_by(&scene.kit, &scene.account).unwrap();

    // The spend controller that was replaced does not open the spend path afterwards, and the new
    // one does. The account and its coin are the outputs they were before the recovery.
    let old_recoverer = scene.recoverer.successor(&recovery, AT_NAMED);
    let after = Scene { controller: renewed, recoverer: old_recoverer, ..scene };
    let (tx, entries) = after.payment(Some(&after.spender)).build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let (tx, entries) = after.payment(Some(&after.unnamed)).build();
    tx.assert_accepted(&entries);

    // The same for the recovery controller that was replaced.
    let again = after.renamed(after.spender.id);
    let (tx, entries) = after.recovery(&again, Some(&after.recoverer)).build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let (tx, entries) = after.recovery(&again, Some(&second)).build();
    tx.assert_accepted(&entries);
}

#[test]
fn only_the_output_it_names_for_recovery_opens_the_recovery_path() {
    // Shows: the recovery path is refused without the recovery controller, beside another output of
    // the same fixture script, and beside only the spend controller. In each case the controller is
    // the one input that refuses.
    let scene = scene();
    let next = scene.renamed(scene.unnamed.id);

    // Nobody beside it but the coin that pays the fee. That coin belongs to no covenant.
    let (tx, entries) = scene.recovery(&next, None).build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // An output of the fixture script with another tag, one with the very same script and value in
    // another lineage, and the spend controller.
    let twin = scene.recoverer.twin(&scene.kit);
    for other in [&scene.unnamed, &twin, &scene.spender] {
        let (tx, entries) = scene.recovery(&next, Some(other)).build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn a_recovery_installs_the_names_its_witness_gives() {
    // Shows: the successor holds exactly the two names of the witness. A successor that holds other
    // names is refused, and so is one that keeps the old names.
    let scene = scene();
    let next = scene.renamed(scene.unnamed.id);
    let (tx, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    tx.assert_accepted(&entries);

    // Whatever the recovery controller is asked: about a change, or about a spend.
    for held in [
        scene.controller.state,
        Recoverable { spend: scene.unnamed.id, recovery: Recovery::Controller(scene.unnamed.id) },
    ] {
        for changed in [true, false] {
            let mut layout = scene.recovery(&next, Some(&scene.recoverer));
            layout.outputs[AT_CONTROLLER] = scene.controller.back(&scene.kit, &held, AT_CONTROLLER);
            layout.inputs[AT_NAMED] =
                scene.recoverer.input_asked(caller_at(AT_CONTROLLER, changed));
            let (tx, entries) = layout.build();
            tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
        }
    }
}

#[test]
fn a_recovery_that_installs_zero_closes_that_path_like_any_dead_name() {
    // Shows: the script takes zero as a name like any other 32 bytes. A recovery installs it in the
    // spend slot, in the recovery slot or in both. Zero is what an output of no covenant carries
    // for an ID, and no input counts as an input of covenant zero, so from then on a path that
    // names it takes nothing: not the output it named before, not another one, and not an ordinary
    // coin, whose covenant ID reads as zero. A name that no output carries does the same.
    //
    // The library makes no policy with zero in the spend slot, and names zero in the recovery slot
    // only as `Recovery::Never`. A name that no output carries is a nonzero name like any other to
    // it, and one name in both slots is `Recovery::NotYet`, never a recovery controller. The
    // recoveries below are built by hand, past the library.
    let nothing = Hash::from_bytes([0x99; 32]);
    for dead in [Hash::default(), nothing] {
        for (spend_slot, recovery_slot) in [(true, false), (false, true), (true, true)] {
            let scene = scene();
            let names = scene.controller.state;
            let dead_recovery =
                if dead == Hash::default() { Recovery::Never } else { Recovery::Controller(dead) };
            let next = Recoverable {
                spend: if spend_slot { dead } else { names.spend },
                recovery: if recovery_slot { dead_recovery } else { names.recovery },
            };
            let made = scene
                .controller
                .recovery_policy(&scene.kit, &next)
                .map(|_| ())
                .map_err(|error| error.to_string());
            match (dead == Hash::default(), spend_slot, recovery_slot) {
                (true, true, _) => {
                    assert_eq!(
                        made.unwrap_err(),
                        "the spend controller of a recovery policy has a nonzero covenant ID"
                    )
                }
                (false, true, true) => assert_eq!(
                    made.unwrap_err(),
                    "the spend controller and the recovery controller are two outputs: Recovery::NotYet leaves recovery to the spend controller"
                ),
                _ => made.unwrap(),
            }
            let (tx, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
            tx.assert_accepted(&entries);
            let controller = scene.controller.successor(&next, &tx).unwrap();
            let recoverer = scene.recoverer.successor(&tx, AT_NAMED);
            let closed = Scene { controller, recoverer, ..scene };
            if spend_slot {
                for beside in [None, Some(&closed.spender), Some(&closed.unnamed)] {
                    let (tx, entries) = closed.payment(beside).build();
                    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
                }
                let mut beside_a_coin = closed.payment(None);
                let (ordinary, change) = payer();
                beside_a_coin.inputs.push(ordinary);
                beside_a_coin.outputs.push(change);
                let (tx, entries) = beside_a_coin.build();
                tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
            }
            if recovery_slot {
                // Every recovery here holds an ordinary coin: the one that pays the fee.
                let again = closed.renamed(closed.unnamed.id);
                for beside in [None, Some(&closed.recoverer), Some(&closed.unnamed)] {
                    let (tx, entries) = closed.recovery(&again, beside).build();
                    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
                }
            }
        }
    }
}

#[test]
fn a_spend_path_that_names_zero_opens_for_nothing() {
    // Shows: why the library refuses zero in the spend slot. It opens no controller that names zero
    // there, and takes no opening of one for a controller. One opened by hand, past the library,
    // naming zero for spending: its spend path is refused beside nothing, beside a fixture output
    // and beside an ordinary coin, which carries no covenant ID. Its recovery path works, and
    // installs a spend controller that opens the spend path.
    let kit = kit();
    let (recoverer, unnamed) = (Fixture::open(&kit, 0x22), Fixture::open(&kit, 0x23));
    let names =
        Recoverable { spend: Hash::default(), recovery: Recovery::Controller(recoverer.id) };
    let why = "the spend controller of a recovery policy has a nonzero covenant ID";
    let refused = names.genesis(
        &kit,
        &Coin::funding(0x31, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        RESERVE,
        &[],
    );
    assert_eq!(refused.unwrap_err().to_string(), why);
    let (opening, controller) = open_recoverable_unchecked(&kit, 0x31, names);
    assert_eq!(names.verify_genesis(&kit, &opening).unwrap_err().to_string(), why);
    let account = kit.open_account(0x41, controller.id);
    let coin = kit.deposit(account.id, 0x51, 10 * KAS);
    // The scene's spender is never used below: the spend slot holds zero.
    let scene =
        Scene { kit, account, controller, spender: unnamed.clone(), recoverer, unnamed, coin };

    for beside in [None, Some(&scene.unnamed)] {
        let (tx, entries) = scene.payment(beside).build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
    let mut beside_a_coin = scene.payment(None);
    let (ordinary, change) = payer();
    beside_a_coin.inputs.push(ordinary);
    beside_a_coin.outputs.push(change);
    let (tx, entries) = beside_a_coin.build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let next = scene.renamed(scene.unnamed.id);
    let (tx, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    tx.assert_accepted(&entries);
    let repaired = Scene { controller: scene.controller.successor(&next, &tx).unwrap(), ..scene };
    let (tx, entries) = repaired.payment(Some(&repaired.unnamed)).build();
    tx.assert_accepted(&entries);
}

#[test]
fn the_spend_path_does_not_let_the_account_close_and_the_recovery_path_does() {
    // Shows: an account that closes is changed, and the reference to it says so. The spend path
    // answers no change. So beside the spend controller the account does not close: the policy
    // refuses. Beside the recovery controller, which is asked about a change in turn, it closes,
    // and the coin at its address leaves with its reserve.
    let scene = scene();
    let mut closing = scene.payment(Some(&scene.spender));
    closing.inputs[AT_ACCOUNT] = Extra::account(&scene.account, Close);
    closing.outputs[AT_ACCOUNT] = pay(RESERVE);
    // With the reference to an account that is only spent, the account refuses.
    let (tx, entries) = closing.build();
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);
    closing.inputs[AT_CONTROLLER] =
        Extra::spending_asked(&scene.kit, &scene.controller, caller_at(AT_ACCOUNT, true));
    let (tx, entries) = closing.build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    let names = scene.controller.state;
    let recovering =
        Extra::recovering_asked(&scene.kit, &scene.controller, &names, caller_at(AT_ACCOUNT, true));
    let closed = |recoverer: Extra| {
        Layout::paired(vec![
            (Extra::account(&scene.account, Close), pay(RESERVE)),
            (recovering.clone(), scene.controller_out()),
            (recoverer, scene.recoverer.output(AT_NAMED)),
            (scene.coin_in(), pay(10 * KAS - FEE)),
        ])
        .build()
    };
    let (tx, entries) = closed(scene.recoverer.input_asked(caller_at(AT_CONTROLLER, true)));
    tx.assert_accepted(&entries);
    scene.account.check_closed(&tx, &entries, AT_ACCOUNT).unwrap();

    // The policy passes the account's change on: with the recovery controller asked about a spend,
    // the policy refuses.
    let (tx, entries) = closed(scene.recoverer.input());
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn a_recovery_keeps_the_controllers_value() {
    // Shows: on the recovery path the controller's value cannot change, in either direction.
    let scene = scene();
    let next = scene.renamed(scene.unnamed.id);
    for (taken, given) in [(KAS, 0), (0, 1)] {
        let mut layout = scene.recovery(&next, Some(&scene.recoverer));
        layout.outputs[AT_CONTROLLER].value = layout.outputs[AT_CONTROLLER].value - taken + given;
        layout.outputs[0].value = layout.outputs[0].value + taken - given;
        let (tx, entries) = layout.build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn a_recovery_may_also_move_the_account_to_another_controller() {
    // Shows: the recovery path answers an account that is changed. Beside the recovery controller
    // the account may come back naming any controller. So whatever stands in the recovery slot
    // controls the account outright: it installs a spend controller, or it takes the account
    // elsewhere. That is also how an account leaves this controller for another one.
    let scene = scene();
    let elsewhere = scene.kit.framework.account(scene.unnamed.id).unwrap();
    let names = scene.controller.state;
    let layout = Layout::paired(vec![
        (
            Extra::account(&scene.account, ChangeController(elsewhere.controller)),
            scene.account.successor_output(&elsewhere, AT_ACCOUNT).unwrap(),
        ),
        (
            Extra::recovering_asked(
                &scene.kit,
                &scene.controller,
                &names,
                caller_at(AT_ACCOUNT, true),
            ),
            scene.controller_out(),
        ),
        (
            scene.recoverer.input_asked(caller_at(AT_CONTROLLER, true)),
            scene.recoverer.output(AT_NAMED),
        ),
        payer(),
    ]);
    let (moving, entries) = layout.build();
    moving.assert_accepted(&entries);

    // The account now names a fixture output directly. It is spent beside that output, and no
    // recovery policy is in the transaction.
    let moved = scene.account.successor(&elsewhere, &moving).unwrap();
    let layout = direct_payment(&scene.kit, &moved, &scene.unnamed, &scene.coin);
    let (tx, entries) = layout.build();
    tx.assert_accepted(&entries);

    // The controller it left does not speak for it afterwards. The controller's own script passes
    // beside its spend controller. The account refuses: the controller it names is not among the
    // inputs.
    let controller = scene.controller.successor(&names, &moving).unwrap();
    let left = Scene { account: moved, controller, ..scene };
    let (tx, entries) = left.payment(Some(&left.spender)).build();
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);
}

#[test]
fn the_recovery_path_also_spends_what_the_account_holds() {
    // Shows: the recovery path does not look at the rest of the transaction. Beside the recovery
    // controller, with both names left as they were, the coin at the account's address leaves to
    // whoever built the transaction. Nothing is changed, so the recovery controller is asked about
    // a spend. Whatever stands in the recovery slot does everything the spend controller does, and
    // more. Without the recovery controller the same transaction is refused by the controller.
    let scene = scene();
    let names = scene.controller.state;
    let layout = Layout::paired(vec![
        (scene.account_in(), scene.account_out()),
        (Extra::recovering(&scene.kit, &scene.controller, &names), scene.controller_out()),
        (scene.recoverer.input(), scene.recoverer.output(AT_NAMED)),
        (scene.coin_in(), pay(10 * KAS - FEE)),
    ]);
    let (tx, entries) = layout.build();
    tx.assert_accepted(&entries);

    let mut alone = layout.clone();
    alone.inputs.remove(AT_NAMED);
    alone.outputs.remove(AT_NAMED);
    let (tx, entries) = alone.build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn a_payment_and_a_recovery_spend_the_same_controller_output() {
    // Shows: a payment and a recovery built at the same time each pass the script engine, and both
    // spend the controller's one output. An output is spent once, so only one of the two can
    // confirm. That last step is the rule of the UTXO set. These runs do not exercise it.
    let scene = scene();
    let (payment, entries) = scene.payment(Some(&scene.spender)).build();
    payment.assert_accepted(&entries);
    let next = scene.renamed(scene.unnamed.id);
    let (recovery, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    recovery.assert_accepted(&entries);
    assert_eq!(payment.inputs[AT_CONTROLLER].previous_outpoint, scene.controller.coin.outpoint);
    assert_eq!(recovery.inputs[AT_CONTROLLER].previous_outpoint, scene.controller.coin.outpoint);

    // What the recovery leaves is another output with another script. The same payment built
    // against it is refused by the controller: the spend controller of the payment is not named
    // after the recovery.
    let renewed = scene.controller.successor(&next, &recovery).unwrap();
    let after = Scene { controller: renewed, ..scene };
    let (tx, entries) = after.payment(Some(&after.spender)).build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

/// `layout` with the controller's succession broken in three ways: no successor, two successors,
/// and a successor that holds the fixture's script under the controller's covenant ID. The
/// controller's value stays in the transaction each time.
fn broken_successions(scene: &Scene, layout: &Layout) -> [Layout; 3] {
    let successor = layout.outputs[AT_CONTROLLER].clone();

    let mut none = layout.clone();
    none.outputs.remove(AT_CONTROLLER);
    none.outputs.push(pay(successor.value));

    let mut two = layout.clone();
    two.outputs[AT_CONTROLLER].value = successor.value / 2;
    two.outputs.push(TransactionOutput { value: successor.value / 2, ..successor.clone() });

    let mut another_script = layout.clone();
    another_script.outputs[AT_CONTROLLER] = scene.controller.coin.back(
        scene.unnamed.coin.utxo.script_public_key.clone(),
        scene.controller.id,
        AT_CONTROLLER,
    );

    [none, two, another_script]
}

#[test]
fn on_either_path_the_controller_comes_back_as_one_output_of_its_own_script() {
    // Shows: the controller cannot be burned, split or turned into another script, on either path.
    // These three rules are no `require` of the source. The compiler writes them for `emits next:
    // Policy`. They are what makes the controller's covenant ID mean one output of this script for
    // as long as the lineage lives: an output of the fixture's script under that ID would speak for
    // the account and ask nobody.
    let scene = scene();
    let payment = scene.payment(Some(&scene.spender));
    let recovery = scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer));
    for honest in [&payment, &recovery] {
        let (tx, entries) = honest.build();
        tx.assert_accepted(&entries);
        for broken in broken_successions(&scene, honest) {
            let (tx, entries) = broken.build();
            tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
        }
    }
}

// ---------------------------------------------------------------------------
// Where the successor stands
// ---------------------------------------------------------------------------

/// A layout with the successor of the controller and the successor of the fixture beside it in each
/// other's places. Each is still bound to its own input.
fn misplaced(mut layout: Layout) -> Layout {
    layout.outputs.swap(AT_CONTROLLER, AT_NAMED);
    layout
}

#[test]
fn the_successor_stands_at_any_output_and_every_rule_follows_it() {
    // Shows: the script asks nothing about the index of its successor. With the successor of the
    // controller and the successor of the fixture beside it in each other's places, a spend and a
    // recovery pass, and the library finds the successor where it stands. Every other rule follows
    // the successor there: another name, a lower value, an account that moves and a missing named
    // controller are refused as they are with the successor at the controller's index. This is a
    // list of attempts, not a proof.
    let misplaced_spend = |scene: &Scene| misplaced(scene.payment(Some(&scene.spender)));
    let misplaced_recovery = |scene: &Scene| {
        misplaced(scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer)))
    };
    let scene = scene();
    let names = scene.controller.state;
    let (tx, entries) = misplaced_spend(&scene).build();
    tx.assert_accepted(&entries);
    assert_eq!(
        scene.controller.successor(&names, &tx).unwrap().coin.outpoint.index as usize,
        AT_NAMED
    );
    let next = scene.renamed(scene.unnamed.id);
    let (tx, entries) = misplaced_recovery(&scene).build();
    tx.assert_accepted(&entries);
    assert_eq!(
        scene.controller.successor(&next, &tx).unwrap().coin.outpoint.index as usize,
        AT_NAMED
    );

    // On the spend path.
    let mut renamed = misplaced_spend(&scene);
    let other = Recoverable { recovery: Recovery::Controller(scene.unnamed.id), ..names };
    renamed.outputs[AT_NAMED] = scene.controller.back(&scene.kit, &other, AT_CONTROLLER);
    let mut lowered = misplaced_spend(&scene);
    lowered.outputs[AT_NAMED].value -= KAS;
    lowered.outputs[3].value += KAS;
    let mut moving = misplaced_spend(&scene);
    let elsewhere = scene.kit.framework.account(scene.unnamed.id).unwrap();
    moving.inputs[AT_ACCOUNT] =
        Extra::account(&scene.account, ChangeController(elsewhere.controller));
    moving.outputs[AT_ACCOUNT] = scene.account.successor_output(&elsewhere, AT_ACCOUNT).unwrap();
    moving.inputs[AT_CONTROLLER] =
        Extra::spending_asked(&scene.kit, &scene.controller, caller_at(AT_ACCOUNT, true));
    let unseen = misplaced(scene.payment(Some(&scene.unnamed)));
    for attempt in [renamed, lowered, moving, unseen] {
        let (tx, entries) = attempt.build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }

    // On the recovery path: other names than the witness gives, a lower value and a missing
    // recovery controller.
    let mut renamed = misplaced_recovery(&scene);
    renamed.outputs[AT_NAMED] = scene.controller.back(
        &scene.kit,
        &Recoverable { recovery: Recovery::Controller(scene.unnamed.id), ..next },
        AT_CONTROLLER,
    );
    let mut lowered = misplaced_recovery(&scene);
    lowered.outputs[AT_NAMED].value -= KAS;
    lowered.outputs[0].value += KAS;
    let unseen = misplaced(scene.recovery(&next, Some(&scene.unnamed)));
    for attempt in [renamed, lowered, unseen] {
        let (tx, entries) = attempt.build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

// ---------------------------------------------------------------------------
// The caller references
// ---------------------------------------------------------------------------

#[test]
fn the_spend_controller_receives_the_reference_to_the_policy() {
    // Shows: the spend path asks its controller about a spend, by the input the policy stands at.
    // The spend controller's witness starts with exactly that reference. With the reference to
    // another input, the account's or its own, or with one that says changed, the policy refuses.
    let scene = scene();
    for caller_ref in
        [caller_at(AT_ACCOUNT, false), caller_at(AT_NAMED, false), caller_at(AT_CONTROLLER, true)]
    {
        let mut layout = scene.payment(Some(&scene.spender));
        layout.inputs[AT_NAMED] = scene.spender.input_asked(caller_ref);
        let (tx, entries) = layout.build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_recovery_controller_receives_the_reference_to_the_policy() {
    // Shows: the recovery path asks its controller about a change if the policy comes back holding
    // other names, or if its caller is changed, and about a spend otherwise. The recovery
    // controller's witness starts with exactly that reference.
    let scene = scene();
    let names = scene.controller.state;
    let next = scene.renamed(scene.unnamed.id);

    // The names stay, and no caller is in the transaction: a spend. The names change: a change.
    for (state, changes) in [(names, false), (next, true)] {
        for changed in [false, true] {
            let mut layout = scene.recovery(&state, Some(&scene.recoverer));
            layout.inputs[AT_NAMED] =
                scene.recoverer.input_asked(caller_at(AT_CONTROLLER, changed));
            let (tx, entries) = layout.build();
            match changed == changes {
                true => tx.assert_accepted(&entries),
                false => tx.assert_refused_by(&entries, &[AT_CONTROLLER]),
            }
        }
    }

    // The reference names the input the policy stands at, and no other.
    for caller in [0, AT_NAMED] {
        let mut layout = scene.recovery(&next, Some(&scene.recoverer));
        layout.inputs[AT_NAMED] = scene.recoverer.input_asked(caller_at(caller, true));
        let (tx, entries) = layout.build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }

    // The names stay and the policy's own witness says that its caller is changed: a change.
    let caller_changed = |changed: bool| {
        Layout::paired(vec![
            payer(),
            (
                Extra::recovering_asked(&scene.kit, &scene.controller, &names, caller_at(0, true)),
                scene.controller_out(),
            ),
            (
                scene.recoverer.input_asked(caller_at(AT_CONTROLLER, changed)),
                scene.recoverer.output(AT_NAMED),
            ),
        ])
        .build()
    };
    let (tx, entries) = caller_changed(true);
    tx.assert_accepted(&entries);
    let (tx, entries) = caller_changed(false);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn the_account_checks_the_caller_reference_its_controller_reads() {
    // Shows: the policy reads the reference to its caller from its own witness, which anybody
    // writes. It is the account that holds the witness to the truth: the account refuses unless the
    // policy's witness starts with the reference to the account. Here the policy's witness names
    // another input, on either path. The policy passes, and the account refuses.
    let scene = scene();
    let mut layout = scene.payment(Some(&scene.spender));
    layout.inputs[AT_CONTROLLER] =
        Extra::spending_asked(&scene.kit, &scene.controller, caller_at(AT_NAMED, false));
    let (tx, entries) = layout.build();
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);

    let names = scene.controller.state;
    let layout = Layout::paired(vec![
        (scene.account_in(), scene.account_out()),
        (
            Extra::recovering_asked(
                &scene.kit,
                &scene.controller,
                &names,
                caller_at(AT_NAMED, false),
            ),
            scene.controller_out(),
        ),
        (scene.recoverer.input(), scene.recoverer.output(AT_NAMED)),
        (scene.coin_in(), pay(10 * KAS - FEE)),
    ]);
    let (tx, entries) = layout.build();
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);
}

#[test]
fn spent_without_its_caller_the_policy_answers_whatever_its_witness_says() {
    // Shows: without the account in the transaction nobody holds the policy's witness to anything.
    // The policy passes on its spend path with any reference to a caller that is only spent, beside
    // its spend controller. Nothing relies on that: the policy comes back as it was, and no account
    // is spent. A reference to a caller that is changed it refuses there whoever writes it.
    let scene = scene();
    let alone = |caller_ref| {
        Layout::paired(vec![
            payer(),
            (
                Extra::spending_asked(&scene.kit, &scene.controller, caller_ref),
                scene.controller_out(),
            ),
            (scene.spender.input(), scene.spender.output(AT_NAMED)),
        ])
        .build()
    };
    for caller in [0, AT_CONTROLLER, AT_NAMED, 7] {
        let (tx, entries) = alone(caller_at(caller, false));
        tx.assert_accepted(&entries);
        let (tx, entries) = alone(caller_at(caller, true));
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

// ---------------------------------------------------------------------------
// No recovery controller: not yet, or never
// ---------------------------------------------------------------------------

#[test]
fn a_policy_that_names_no_recovery_controller_yet_recovers_beside_its_spend_controller() {
    // Shows: `Recovery::NotYet` puts the spend controller's own ID in the recovery slot, so the
    // spend controller opens both paths. It pays as ever. Beside it the recovery path installs a
    // recovery controller, and from then on the spend controller opens the spend path alone, and
    // the new recovery controller the recovery path. Without the spend controller the recovery path
    // is refused, beside an ordinary coin and beside an output the policy does not name.
    let kit = kit();
    let (spender, recoverer, unnamed) =
        (Fixture::open(&kit, 0x21), Fixture::open(&kit, 0x22), Fixture::open(&kit, 0x23));
    let controller = open_recoverable(&kit, 0x31, spender.id, Recovery::NotYet);
    assert_eq!(controller.state.recovery_id(), spender.id);
    assert_eq!(controller.state.recoverer(), Some(spender.id));
    let account = kit.open_account(0x41, controller.id);
    let coin = kit.deposit(account.id, 0x51, 10 * KAS);
    let scene = Scene { kit, account, controller, spender, recoverer, unnamed, coin };
    let (tx, entries) = scene.payment(Some(&scene.spender)).build();
    tx.assert_accepted(&entries);

    let next =
        Recoverable { spend: scene.spender.id, recovery: Recovery::Controller(scene.recoverer.id) };
    let policy = scene.controller.recovery_policy(&scene.kit, &next).unwrap();
    assert_eq!(policy.asks_for, Some(scene.spender.id));
    for beside in [None, Some(&scene.unnamed), Some(&scene.recoverer)] {
        let (tx, entries) = scene.recovery(&next, beside).build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
    let (tx, entries) = scene.recovery(&next, Some(&scene.spender)).build();
    tx.assert_accepted(&entries);

    let controller = scene.controller.successor(&next, &tx).unwrap();
    let spender = scene.spender.successor(&tx, AT_NAMED);
    let named = Scene { controller, spender, ..scene };
    let again = named.renamed(named.unnamed.id);
    let (tx, entries) = named.recovery(&again, Some(&named.spender)).build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let (tx, entries) = named.recovery(&again, Some(&named.recoverer)).build();
    tx.assert_accepted(&entries);
    let (tx, entries) = named.payment(Some(&named.spender)).build();
    tx.assert_accepted(&entries);
}

#[test]
fn a_policy_that_names_no_recovery_controller_ever_cannot_take_its_recovery_path() {
    // Shows: `Recovery::Never` puts zero in the recovery slot, and no input carries covenant ID
    // zero. The library refuses the recovery path. Past the library, the script refuses it beside
    // nothing, beside its spend controller, beside an output it does not name and beside an
    // ordinary coin: every recovery here holds the one that pays the fee. The spend path is not
    // affected.
    let kit = kit();
    let (spender, unnamed) = (Fixture::open(&kit, 0x21), Fixture::open(&kit, 0x23));
    let controller = open_recoverable(&kit, 0x31, spender.id, Recovery::Never);
    assert_eq!(controller.state.recovery_id(), Hash::default());
    assert_eq!(controller.state.recoverer(), None);
    let account = kit.open_account(0x41, controller.id);
    let coin = kit.deposit(account.id, 0x51, 10 * KAS);
    let scene =
        Scene { kit, account, controller, spender, recoverer: unnamed.clone(), unnamed, coin };

    let next = scene.renamed(scene.unnamed.id);
    let refusal = scene.controller.recovery_policy(&scene.kit, &next).unwrap_err().to_string();
    assert_eq!(refusal, "the recovery path of this recovery policy never opens");
    for beside in [None, Some(&scene.spender), Some(&scene.unnamed)] {
        let (tx, entries) = scene.recovery(&next, beside).build();
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }

    let (tx, entries) = scene.payment(Some(&scene.spender)).build();
    tx.assert_accepted(&entries);
}

#[test]
fn the_library_names_zero_and_the_spend_controller_only_by_their_names() {
    // Shows: zero in the recovery slot is `Recovery::Never` and the spend controller's ID there is
    // `Recovery::NotYet`. As a recovery controller the library refuses both, so neither is named by
    // accident: a zero left in a field, or the spend controller's ID copied into both slots.
    let scene = scene();
    let spend = scene.spender.id;
    let zero = Recoverable { spend, recovery: Recovery::Controller(Hash::default()) };
    assert_eq!(
        zero.check(scene.controller.id).unwrap_err().to_string(),
        "a recovery controller has a nonzero covenant ID: Recovery::Never names none"
    );
    let twice = Recoverable { spend, recovery: Recovery::Controller(spend) };
    assert_eq!(
        twice.check(scene.controller.id).unwrap_err().to_string(),
        "the spend controller and the recovery controller are two outputs: Recovery::NotYet leaves recovery to the spend controller"
    );
    for (recovery, held) in [(Recovery::Never, Hash::default()), (Recovery::NotYet, spend)] {
        let names = Recoverable { spend, recovery };
        names.check(scene.controller.id).unwrap();
        assert_eq!(names.recovery_id(), held);
        assert_eq!(names.named(), vec![spend]);
    }
}

// ---------------------------------------------------------------------------
// What the script does not refuse
// ---------------------------------------------------------------------------

#[test]
fn a_recovery_that_installs_the_controllers_own_id_closes_the_spend_path_or_opens_the_recovery_path()
 {
    // Shows: the script does not refuse a recovery that writes the controller's own covenant ID
    // into a slot. A path asks the input of the covenant it names, and the controller is itself
    // such an input: it would have to receive a reference to itself. Only what opens the recovery
    // path can install such a name: it is a mistake of whoever writes the names of a recovery, not
    // a way in for a stranger. The library's `recovery_policy` refuses to make such a policy. The
    // script does not, and a witness built without that function installs the name.

    // The controller's own ID in the spend slot. Beside the account the controller's witness starts
    // with the reference to the account, which names the account's input, and a reference to itself
    // names its own input. The two are never the same, so no account is spent through that path:
    // with the reference to the account the controller refuses, and with one to itself the account
    // does.
    let scene = scene();
    let own = scene.renamed(scene.controller.id);
    let why = "a recovery policy does not name itself";
    assert_eq!(scene.controller.recovery_policy(&scene.kit, &own).unwrap_err().to_string(), why);
    let (tx, entries) = scene.recovery(&own, Some(&scene.recoverer)).build();
    tx.assert_accepted(&entries);
    let renewed = scene.controller.successor(&own, &tx).unwrap();
    renewed.check(&scene.kit).unwrap();
    let closed = Scene { controller: renewed, ..scene };
    let (tx, entries) = closed.payment(None).build();
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    let mut layout = closed.payment(None);
    layout.inputs[AT_CONTROLLER] =
        Extra::spending_asked(&closed.kit, &closed.controller, caller_at(AT_CONTROLLER, false));
    let (tx, entries) = layout.build();
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);
    // The recovery controller repairs it as before.
    let repaired = closed.renamed(closed.spender.id);
    let (tx, entries) = closed.recovery(&repaired, Some(&closed.recoverer)).build();
    tx.assert_accepted(&entries);

    // The controller's own ID in the recovery slot. Spent without the account, the controller
    // receives whatever caller reference its witness gives, one to itself included: anybody
    // installs two names, and what they name then pays.
    let scene = common::scene();
    let own = Recoverable {
        recovery: Recovery::Controller(scene.controller.id),
        ..scene.controller.state
    };
    assert_eq!(scene.controller.recovery_policy(&scene.kit, &own).unwrap_err().to_string(), why);
    let (tx, entries) = scene.recovery(&own, Some(&scene.recoverer)).build();
    tx.assert_accepted(&entries);
    let renewed = scene.controller.successor(&own, &tx).unwrap();
    let open = Scene { controller: renewed, ..scene };
    let theirs =
        Recoverable { spend: open.unnamed.id, recovery: Recovery::Controller(open.unnamed.id) };
    let mut layout = open.recovery(&theirs, None);
    layout.inputs[AT_CONTROLLER] = Extra::recovering_asked(
        &open.kit,
        &open.controller,
        &theirs,
        caller_at(AT_CONTROLLER, true),
    );
    let (tx, entries) = layout.build();
    tx.assert_accepted(&entries);
    let taken = open.controller.successor(&theirs, &tx).unwrap();
    let taken = Scene { controller: taken, ..open };
    let (tx, entries) = taken.payment(Some(&taken.unnamed)).build();
    tx.assert_accepted(&entries);
}

#[test]
fn a_recovery_that_installs_the_accounts_id_closes_the_spend_path() {
    // The same mistake with another name. The account is an input of every payment, and it is no
    // controller: its witness starts with the controller it names next, not with a caller
    // reference. So a spend path that names the account's own ID never opens, and nobody pays until
    // the recovery controller installs another name.
    //
    // `recovery_policy` refuses the controller's own ID and cannot refuse this one: it does not
    // know which account the controller serves. A `Spend` knows the account it spends, and refuses
    // a policy that comes back naming it (`a_repair_that_names_an_account_of_the_spend_is_refused`
    // in signed_paths.rs). The script does not look at what a name leads to.
    let scene = scene();
    let named = scene.renamed(scene.account.id);
    let why = "a recovery policy does not name itself";
    assert_eq!(
        scene
            .controller
            .recovery_policy(&scene.kit, &scene.renamed(scene.controller.id))
            .unwrap_err()
            .to_string(),
        why
    );
    scene.controller.recovery_policy(&scene.kit, &named).unwrap();
    let (tx, entries) = scene.recovery(&named, Some(&scene.recoverer)).build();
    tx.assert_accepted(&entries);
    let renewed = scene.controller.successor(&named, &tx).unwrap();
    renewed.check_named_by(&scene.kit, &scene.account).unwrap();

    // The account, its controller and the coin: the controller refuses.
    let closed = Scene { controller: renewed, ..scene };
    let (tx, entries) = closed.payment(None).build();
    assert_eq!(entries.len(), 3);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    // With the reference to the controller pushed in front of the account's witness, the controller
    // passes. The engine refuses the account: its script takes no further argument, and one is left
    // on the stack.
    let mut layout = closed.payment(None);
    let caller_ref = caller_at(AT_CONTROLLER, false);
    layout.inputs[AT_ACCOUNT].signature_script =
        [caller_ref.script(), &layout.inputs[AT_ACCOUNT].signature_script[..]].concat();
    let (tx, entries) = layout.build();
    tx.run(&entries, AT_CONTROLLER).unwrap();
    assert!(matches!(tx.run(&entries, AT_ACCOUNT), Err(TxScriptError::CleanStack(1))));

    // The recovery controller installs a spend controller, and that one pays.
    let repaired = closed.renamed(closed.spender.id);
    let (tx, entries) = closed.recovery(&repaired, Some(&closed.recoverer)).build();
    tx.assert_accepted(&entries);
    let controller = closed.controller.successor(&repaired, &tx).unwrap();
    let again = Scene { controller, ..closed };
    let (tx, entries) = again.payment(Some(&again.spender)).build();
    tx.assert_accepted(&entries);
}

#[test]
fn one_output_in_both_slots_opens_both_paths() {
    // Shows: the script does not ask that the two names differ, and one output in both slots opens
    // both paths: what speaks for everyday transactions also replaces the names and moves the
    // account. That is `Recovery::NotYet`, and the library names it only so. As a recovery
    // controller it refuses the spend controller: it opens no controller that names it, takes no
    // opening of one, and makes no policy that installs it. Under its own name, the same names are
    // the same script.
    let scene = scene();
    let both =
        Recoverable { spend: scene.unnamed.id, recovery: Recovery::Controller(scene.unnamed.id) };
    let why = "the spend controller and the recovery controller are two outputs: Recovery::NotYet leaves recovery to the spend controller";
    let refused = both.genesis(
        &scene.kit,
        &Coin::funding(0x32, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        RESERVE,
        &[],
    );
    assert_eq!(refused.unwrap_err().to_string(), why);
    let (opening, _) = open_recoverable_unchecked(&scene.kit, 0x32, both);
    assert_eq!(both.verify_genesis(&scene.kit, &opening).unwrap_err().to_string(), why);
    assert_eq!(scene.controller.recovery_policy(&scene.kit, &both).unwrap_err().to_string(), why);
    let not_yet = Recoverable { spend: scene.unnamed.id, recovery: Recovery::NotYet };
    assert_eq!(
        not_yet.script_public_key(&scene.kit).unwrap(),
        both.script_public_key(&scene.kit).unwrap()
    );
    not_yet.verify_genesis(&scene.kit, &opening).unwrap();
    scene.controller.recovery_policy(&scene.kit, &not_yet).unwrap();

    let (tx, entries) = scene.recovery(&both, Some(&scene.recoverer)).build();
    tx.assert_accepted(&entries);
    let renewed = scene.controller.successor(&both, &tx).unwrap();
    let after = Scene { controller: renewed, ..scene };
    let (tx, entries) = after.payment(Some(&after.unnamed)).build();
    tx.assert_accepted(&entries);
    let (tx, entries) =
        after.recovery(&after.renamed(after.spender.id), Some(&after.unnamed)).build();
    tx.assert_accepted(&entries);
}
