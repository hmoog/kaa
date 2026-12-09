//! The two paths of the recoverable controller, and the placeholder.
//!
//! A recoverable controller names two outputs by covenant ID: its spend
//! controller and its recovery controller. Each of its two paths asks for
//! one of them among the inputs of the transaction.
//!
//! **Both slots hold a fixture that checks nothing here**
//! (`tests/contracts/open.ag`). Anybody can build every transaction
//! below, so whatever still holds is enforced by the recoverable
//! controller's script alone. `tests/signed_paths.rs` has the two paths
//! with a signature scheme in the slots.
//! What a real spend or a real recovery may do is the business of the
//! controller that stands in the slot.
//!
//! The file has five parts: the opening, the spend path, the recovery
//! path, the placeholder, and what the script does not refuse.
//!
//! Every result is an execution in Rusty Kaspa's script engine with
//! covenant rules on. That is not acceptance by a node. Nothing is
//! submitted anywhere.

mod common;

use common::*;
use kaa_account::{AccountState, Coin, Controller};
use kaa_controller_recoverable::{Closed, ClosedState, Recoverable, RecoverableState};
use kaspa_consensus_core::{Hash, tx::TransactionOutput};

// ---------------------------------------------------------------------------
// The opening
// ---------------------------------------------------------------------------

#[test]
fn a_controller_is_opened_as_one_output_that_holds_the_two_names() {
    // Shows: the library's check of an opening, on which every other test
    // rests. The funding transaction binds one output, and that output
    // holds the controller's script with the two names stated. The same
    // transaction is no opening of a controller with other names, and no
    // opening of a placeholder.
    let kit = kit();
    let (spender, recoverer) = (Fixture::open(&kit, 0x21), Fixture::open(&kit, 0x22));
    let names = RecoverableState { spend: spender.id, recovery: recoverer.id };
    let coin = funding(0x31, 2, RESERVE + FEE);
    let opening = Recoverable::genesis(&kit, &coin, ordinary_unlock(), &names, RESERVE, &[]).unwrap();
    assert_accepted(&opening, std::slice::from_ref(&coin.utxo));
    let controller = Recoverable::verify_genesis(&opening, &kit, &names).unwrap();
    controller.check(&kit).unwrap();
    assert_eq!(controller.coin.utxo.amount, RESERVE);
    assert_eq!(opening.outputs.iter().filter(|output| output.covenant.is_some()).count(), 1);

    let swapped = RecoverableState { spend: recoverer.id, recovery: spender.id };
    assert!(Recoverable::verify_genesis(&opening, &kit, &swapped).is_err());
    assert!(Closed::verify_genesis(&opening, &kit, &ClosedState { tag: [0x31; 32] }).is_err());
    // Nor is the output live under names it does not hold.
    let misread = Recoverable { state: swapped, ..controller.clone() };
    assert!(misread.check(&kit).is_err());
}

// ---------------------------------------------------------------------------
// The spend path
// ---------------------------------------------------------------------------

#[test]
fn beside_its_spend_controller_the_controller_passes_and_both_come_back_as_they_were() {
    // Shows: the spend path opens beside the output the controller names
    // for spending, and it returns the account and the controller with
    // the script, the value and the lineage they had.
    let scene = scene();
    let (tx, entries) = scene.payment(Some(&scene.spender)).build();
    assert_accepted(&tx, &entries);
    for (index, before, id) in
        [(AT_ACCOUNT, &scene.account.coin, scene.account.id), (AT_CONTROLLER, &scene.controller.coin, scene.controller.id)]
    {
        let after = Coin::from_output(&tx, index as u32).unwrap();
        assert_eq!(after.utxo.script_public_key, before.utxo.script_public_key);
        assert_eq!(after.utxo.amount, before.utxo.amount);
        assert_eq!(after.utxo.covenant_id, Some(id));
    }

    // The controller's witness holds no secret and nothing about the
    // transaction. It is the same bytes for every spend, and anybody can
    // write it.
    assert_eq!(tx.inputs[AT_CONTROLLER].signature_script, Recoverable::unlock_spend(&scene.kit, &scene.controller.state).unwrap());

    // The library reads both successors, and they pay again.
    let account = scene.account.successor(&scene.account.state, &tx, 0).unwrap();
    let controller = scene.controller.successor(&scene.controller.state, &tx, AT_CONTROLLER).unwrap();
    controller.check_named_by(&scene.kit, &account).unwrap();
    let spender = scene.spender.successor(&tx, AT_NAMED);
    let asset = deposit(&scene.kit, account.id, 0x52, 10 * KAS);
    let again = Scene { account, controller, spender, asset, ..scene };
    let (tx, entries) = again.payment(Some(&again.spender)).build();
    assert_accepted(&tx, &entries);
}

#[test]
fn only_the_output_it_names_for_spending_opens_the_spend_path() {
    // Shows: the spend path is refused without the spend controller,
    // beside another output of the same fixture script, and beside only
    // the recovery controller. In each case the controller is the one
    // input that refuses.
    let scene = scene();

    // Nobody beside it. The account sees its controller and the asset
    // sees its account.
    let (tx, entries) = scene.payment(None).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // An output of the fixture script with another tag, one with the very
    // same script and value in another lineage, and the recovery
    // controller. The controller names a covenant ID, not a script.
    let twin = scene.spender.twin(&scene.kit);
    for other in [&scene.unnamed, &twin, &scene.recoverer] {
        let (tx, entries) = scene.payment(Some(other)).build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_spend_path_does_not_move_the_account() {
    // Shows: on the spend path the account cannot come back naming
    // another controller. The account's own script allows that, because
    // its controller decides. The controller refuses.
    let scene = scene();
    let elsewhere = AccountState::naming(scene.unnamed.id);
    let mut layout = scene.payment(Some(&scene.spender));
    layout.inputs[AT_ACCOUNT] = Extra::account(&scene.kit, &scene.account, elsewhere.controller);
    layout.outputs[AT_ACCOUNT] = account_output(&scene.kit, &scene.account, &elsewhere);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn the_spend_path_changes_neither_name() {
    // Shows: on the spend path the controller cannot come back naming
    // another spend controller or another recovery controller. Whatever
    // speaks on the spend path would otherwise name its own successor, or
    // be rid of the recovery controller.
    let scene = scene();
    let names = scene.controller.state;
    for changed in [RecoverableState { spend: scene.unnamed.id, ..names }, RecoverableState { recovery: scene.unnamed.id, ..names }] {
        let mut layout = scene.payment(Some(&scene.spender));
        layout.outputs[AT_CONTROLLER] = recoverable_output(&scene.kit, &scene.controller, &changed, AT_CONTROLLER);
        let (tx, entries) = layout.build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_spend_path_keeps_the_controllers_value() {
    // Shows: on the spend path the controller's value cannot change, in
    // either direction. A spend takes nothing out of the controller, and
    // it puts nothing in.
    let scene = scene();
    let last = scene.payment(Some(&scene.spender)).outputs.len() - 1;

    let mut layout = scene.payment(Some(&scene.spender));
    layout.outputs[AT_CONTROLLER].value -= KAS;
    layout.outputs[last].value += KAS;
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    let mut layout = scene.payment(Some(&scene.spender));
    layout.outputs[AT_CONTROLLER].value += 1;
    layout.outputs[last].value -= 1;
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn the_spend_path_does_not_say_where_the_spend_controller_stands() {
    // Shows: the path asks for an input of the named lineage anywhere in
    // the transaction. Here the spend controller is the last input, behind
    // the asset. A controller that cares where it stands fixes its own
    // place.
    let scene = scene();
    let layout = Layout::paired(vec![
        (scene.account_in(), scene.account_out()),
        (Extra::spending(&scene.kit, &scene.controller), scene.controller_out()),
        (scene.asset_in(), pay(10 * KAS - FEE)),
        (scene.spender.input(), scene.spender.output(3)),
    ]);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);
}

// ---------------------------------------------------------------------------
// The recovery path
// ---------------------------------------------------------------------------

#[test]
fn beside_its_recovery_controller_the_controller_comes_back_holding_two_new_names() {
    // Shows: the recovery path opens beside the output the controller
    // names for recovery and replaces both names. The transaction holds
    // neither the account nor the spend controller, and the account stays
    // the output it was.
    let scene = scene();
    let second = Fixture::open(&scene.kit, 0x24);
    let next = RecoverableState { spend: scene.unnamed.id, recovery: second.id };
    let (recovery, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    assert_accepted(&recovery, &entries);

    // Three inputs: a coin that pays the fee, the controller and the
    // recovery controller. The script of the spend controller that is
    // replaced is not revealed.
    assert_eq!(entries.len(), 3);
    for absent in [&scene.account.coin, &scene.spender.coin, &scene.asset] {
        assert!(recovery.inputs.iter().all(|input| input.previous_outpoint != absent.outpoint));
    }

    // The controller is the same lineage with another script, and the
    // account, which was not touched, still names it.
    let renewed = scene.controller.successor(&next, &recovery, AT_CONTROLLER).unwrap();
    assert_eq!(renewed.id, scene.controller.id);
    assert_ne!(renewed.coin.utxo.script_public_key, scene.controller.coin.utxo.script_public_key);
    renewed.check_named_by(&scene.kit, &scene.account).unwrap();

    // The spend controller that was replaced no longer opens the spend
    // path, and the new one does. The account and its asset are the
    // outputs they were before the recovery.
    let old_recoverer = scene.recoverer.successor(&recovery, AT_NAMED);
    let after = Scene { controller: renewed, recoverer: old_recoverer, ..scene };
    let (tx, entries) = after.payment(Some(&after.spender)).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = after.payment(Some(&after.unnamed)).build();
    assert_accepted(&tx, &entries);

    // The same for the recovery controller that was replaced.
    let again = after.renamed(after.spender.id);
    let (tx, entries) = after.recovery(&again, Some(&after.recoverer)).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) = after.recovery(&again, Some(&second)).build();
    assert_accepted(&tx, &entries);
}

#[test]
fn only_the_output_it_names_for_recovery_opens_the_recovery_path() {
    // Shows: the recovery path is refused without the recovery
    // controller, beside another output of the same fixture script, and
    // beside only the spend controller. In each case the controller is the
    // one input that refuses.
    let scene = scene();
    let next = scene.renamed(scene.unnamed.id);

    // Nobody beside it but the coin that pays the fee. That coin belongs
    // to no covenant.
    let (tx, entries) = scene.recovery(&next, None).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // An output of the fixture script with another tag, one with the very
    // same script and value in another lineage, and the spend controller.
    let twin = scene.recoverer.twin(&scene.kit);
    for other in [&scene.unnamed, &twin, &scene.spender] {
        let (tx, entries) = scene.recovery(&next, Some(other)).build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn a_recovery_installs_the_names_its_witness_gives() {
    // Shows: the successor holds exactly the two names of the witness. A
    // successor that holds other names is refused, and so is one that
    // keeps the old names.
    let scene = scene();
    let next = scene.renamed(scene.unnamed.id);
    let (tx, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    assert_accepted(&tx, &entries);

    for held in [scene.controller.state, RecoverableState { spend: scene.unnamed.id, recovery: scene.unnamed.id }] {
        let mut layout = scene.recovery(&next, Some(&scene.recoverer));
        layout.outputs[AT_CONTROLLER] = recoverable_output(&scene.kit, &scene.controller, &held, AT_CONTROLLER);
        let (tx, entries) = layout.build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn a_recovery_that_installs_zero_closes_that_path_like_any_dead_name() {
    // Shows: the script takes zero as a name like any other 32 bytes. A
    // recovery installs it in the spend slot, in the recovery slot or in
    // both. Zero is what an output of no covenant carries for an ID, and
    // no input counts as an input of covenant zero, so from then on a
    // path that names it takes nothing: not the output it used to name,
    // not another one, and not an ordinary coin, whose covenant ID reads
    // as zero. A name that no output carries does the same.
    //
    // The library makes no step that installs zero, or one name in both
    // slots: `recovery_step` refuses both. A name that no output carries
    // is a nonzero name like any other to it. The recoveries below are
    // built by hand, past the library.
    let nothing = Hash::from_bytes([0x99; 32]);
    for dead in [Hash::default(), nothing] {
        for (spend_slot, recovery_slot) in [(true, false), (false, true), (true, true)] {
            let scene = scene();
            let names = scene.controller.state;
            let next = RecoverableState {
                spend: if spend_slot { dead } else { names.spend },
                recovery: if recovery_slot { dead } else { names.recovery },
            };
            let made = scene.controller.recovery_step(&scene.kit, &next).map(|_| ()).map_err(|error| error.to_string());
            match (dead == Hash::default(), spend_slot && recovery_slot) {
                (true, _) => assert_eq!(made.unwrap_err(), "a recoverable controller names two nonzero covenant IDs"),
                (false, true) => assert_eq!(made.unwrap_err(), "the spend controller and the recovery controller are two outputs"),
                (false, false) => made.unwrap(),
            }
            let (tx, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
            assert_accepted(&tx, &entries);
            let controller = scene.controller.successor(&next, &tx, AT_CONTROLLER).unwrap();
            let recoverer = scene.recoverer.successor(&tx, AT_NAMED);
            let closed = Scene { controller, recoverer, ..scene };
            if spend_slot {
                for beside in [None, Some(&closed.spender), Some(&closed.unnamed)] {
                    let (tx, entries) = closed.payment(beside).build();
                    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
                }
                let mut beside_a_coin = closed.payment(None);
                let (coin, change) = payer();
                beside_a_coin.inputs.push(coin);
                beside_a_coin.outputs.push(change);
                let (tx, entries) = beside_a_coin.build();
                assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
            }
            if recovery_slot {
                // Every recovery here holds an ordinary coin: the one that
                // pays the fee.
                let again = closed.renamed(closed.unnamed.id);
                for beside in [None, Some(&closed.recoverer), Some(&closed.unnamed)] {
                    let (tx, entries) = closed.recovery(&again, beside).build();
                    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
                }
            }
        }
    }
}

#[test]
fn a_path_that_names_zero_opens_for_nothing() {
    // Shows: why the library refuses zero. It opens no controller that
    // names zero, and takes no opening of one for a controller. One
    // opened by hand, past the library, naming zero for spending: its
    // spend path is refused beside nothing, beside a fixture output and
    // beside an ordinary coin, which carries no covenant ID. Its recovery
    // path works, and installs a spend controller that opens the spend
    // path.
    let kit = kit();
    let (recoverer, unnamed) = (Fixture::open(&kit, 0x22), Fixture::open(&kit, 0x23));
    let names = RecoverableState { spend: Hash::default(), recovery: recoverer.id };
    let why = "a recoverable controller names two nonzero covenant IDs";
    let refused = Recoverable::genesis(&kit, &funding(0x31, 2, RESERVE + FEE), ordinary_unlock(), &names, RESERVE, &[]);
    assert_eq!(refused.unwrap_err().to_string(), why);
    let (opening, controller) = open_recoverable_unchecked(&kit, 0x31, names);
    assert_eq!(Recoverable::verify_genesis(&opening, &kit, &names).unwrap_err().to_string(), why);
    let account = open_account_naming(&kit, 0x41, controller.id);
    let asset = deposit(&kit, account.id, 0x51, 10 * KAS);
    // The scene's spender is never used below: the spend slot holds zero.
    let scene = Scene { kit, account, controller, spender: unnamed.clone(), recoverer, unnamed, asset };

    for beside in [None, Some(&scene.unnamed)] {
        let (tx, entries) = scene.payment(beside).build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
    let mut beside_a_coin = scene.payment(None);
    let (coin, change) = payer();
    beside_a_coin.inputs.push(coin);
    beside_a_coin.outputs.push(change);
    let (tx, entries) = beside_a_coin.build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    let next = scene.renamed(scene.unnamed.id);
    let (tx, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    assert_accepted(&tx, &entries);
    let repaired = Scene { controller: scene.controller.successor(&next, &tx, AT_CONTROLLER).unwrap(), ..scene };
    let (tx, entries) = repaired.payment(Some(&repaired.unnamed)).build();
    assert_accepted(&tx, &entries);
}

#[test]
fn a_recovery_keeps_the_controllers_value() {
    // Shows: on the recovery path the controller's value cannot change,
    // in either direction.
    let scene = scene();
    let next = scene.renamed(scene.unnamed.id);
    for (taken, given) in [(KAS, 0), (0, 1)] {
        let mut layout = scene.recovery(&next, Some(&scene.recoverer));
        layout.outputs[AT_CONTROLLER].value = layout.outputs[AT_CONTROLLER].value - taken + given;
        layout.outputs[0].value = layout.outputs[0].value + taken - given;
        let (tx, entries) = layout.build();
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn a_recovery_may_also_move_the_account_to_another_controller() {
    // Shows: the recovery path does not hold the account in place. Beside
    // the recovery controller the account may come back naming any
    // controller. So whatever stands in the recovery slot controls the
    // account outright: it installs a spend controller, or it takes the
    // account elsewhere. That is also how an account leaves this
    // controller for another one.
    let scene = scene();
    let elsewhere = AccountState::naming(scene.unnamed.id);
    let names = scene.controller.state;
    let layout = Layout::paired(vec![
        (Extra::account(&scene.kit, &scene.account, elsewhere.controller), account_output(&scene.kit, &scene.account, &elsewhere)),
        (Extra::recovering(&scene.kit, &scene.controller, &names), scene.controller_out()),
        (scene.recoverer.input(), scene.recoverer.output(AT_NAMED)),
        payer(),
    ]);
    let (moving, entries) = layout.build();
    assert_accepted(&moving, &entries);

    // The account now names a fixture output directly. It is spent beside
    // that output, and no recoverable controller is in the transaction.
    let moved = scene.account.successor(&elsewhere, &moving, 0).unwrap();
    let layout = direct_payment(&scene.kit, &moved, &scene.unnamed, &scene.asset);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);

    // The controller it left no longer speaks for it. The controller's
    // own script passes beside its spend controller. The account refuses:
    // what stands at input 1 is not what it names.
    let controller = scene.controller.successor(&names, &moving, AT_CONTROLLER).unwrap();
    let left = Scene { account: moved, controller, ..scene };
    let (tx, entries) = left.payment(Some(&left.spender)).build();
    assert_refused_by(&tx, &entries, &[AT_ACCOUNT]);
}

#[test]
fn the_recovery_path_also_spends_what_the_account_holds() {
    // Shows: the recovery path does not look at the rest of the
    // transaction. Beside the recovery controller, with both names left
    // as they were, the account's asset leaves to whoever built the
    // transaction. Whatever stands in the recovery slot does everything
    // the spend controller does, and more. Without the recovery
    // controller the same transaction is refused by the controller.
    let scene = scene();
    let names = scene.controller.state;
    let layout = Layout::paired(vec![
        (scene.account_in(), scene.account_out()),
        (Extra::recovering(&scene.kit, &scene.controller, &names), scene.controller_out()),
        (scene.recoverer.input(), scene.recoverer.output(AT_NAMED)),
        (scene.asset_in(), pay(10 * KAS - FEE)),
    ]);
    let (tx, entries) = layout.build();
    assert_accepted(&tx, &entries);

    let mut alone = layout.clone();
    alone.inputs.remove(AT_NAMED);
    alone.outputs.remove(AT_NAMED);
    let (tx, entries) = alone.build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn a_payment_and_a_recovery_spend_the_same_controller_output() {
    // Shows: a payment and a recovery built at the same time each pass
    // the script engine, and both spend the controller's one output. An
    // output is spent once, so only one of the two can confirm. That last
    // step is the rule of the UTXO set. These runs do not exercise it.
    let scene = scene();
    let (payment, entries) = scene.payment(Some(&scene.spender)).build();
    assert_accepted(&payment, &entries);
    let next = scene.renamed(scene.unnamed.id);
    let (recovery, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    assert_accepted(&recovery, &entries);
    assert_eq!(payment.inputs[AT_CONTROLLER].previous_outpoint, scene.controller.coin.outpoint);
    assert_eq!(recovery.inputs[AT_CONTROLLER].previous_outpoint, scene.controller.coin.outpoint);

    // What the recovery leaves is another output with another script. The
    // same payment built against it is refused by the controller: the
    // spend controller of the payment is no longer named.
    let renewed = scene.controller.successor(&next, &recovery, AT_CONTROLLER).unwrap();
    let after = Scene { controller: renewed, ..scene };
    let (tx, entries) = after.payment(Some(&after.spender)).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

/// `layout` with the controller's succession broken in three ways: no
/// successor, two successors, and a successor that holds the fixture's
/// script under the controller's covenant ID. The controller's value
/// stays in the transaction each time.
fn broken_successions(scene: &Scene, layout: &Layout) -> [Layout; 3] {
    let successor = layout.outputs[AT_CONTROLLER].clone();

    let mut none = layout.clone();
    none.outputs.remove(AT_CONTROLLER);
    none.outputs.push(pay(successor.value));

    let mut two = layout.clone();
    two.outputs[AT_CONTROLLER].value = successor.value / 2;
    two.outputs.push(TransactionOutput { value: successor.value / 2, ..successor.clone() });

    let mut another_script = layout.clone();
    another_script.outputs[AT_CONTROLLER] =
        back(&scene.controller.coin, scene.unnamed.coin.utxo.script_public_key.clone(), scene.controller.id, AT_CONTROLLER);

    [none, two, another_script]
}

#[test]
fn on_either_path_the_controller_comes_back_as_one_output_of_its_own_script() {
    // Shows: the controller cannot be burned, split or turned into
    // another script, on either path. These three rules are no `require`
    // of the source. The compiler writes them for `emits next:
    // Recoverable`. They are what makes the controller's covenant ID mean
    // one output of this script for as long as the lineage lives: an
    // output of the fixture's script under that ID would speak for the
    // account and ask nobody.
    let scene = scene();
    let payment = scene.payment(Some(&scene.spender));
    let recovery = scene.recovery(&scene.renamed(scene.unnamed.id), Some(&scene.recoverer));
    for honest in [&payment, &recovery] {
        let (tx, entries) = honest.build();
        assert_accepted(&tx, &entries);
        for broken in broken_successions(&scene, honest) {
            let (tx, entries) = broken.build();
            assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
        }
    }
}

// ---------------------------------------------------------------------------
// The placeholder
// ---------------------------------------------------------------------------

#[test]
fn the_placeholder_is_one_output_and_refuses_to_be_spent() {
    // Shows: the placeholder's opening is checked like every other, and
    // its script refuses the only witness it has, with its successor in
    // place and without.
    let kit = kit();
    let state = ClosedState { tag: [0x71; 32] };
    let opening = Closed::genesis(&kit, &funding(0x71, 4, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    let placeholder = Closed::verify_genesis(&opening, &kit, &state).unwrap();
    placeholder.check(&kit).unwrap();
    // Another tag is another script, and a placeholder is no recoverable
    // controller.
    assert!(Closed::verify_genesis(&opening, &kit, &ClosedState { tag: [0x72; 32] }).is_err());
    let names = RecoverableState { spend: Hash::from_bytes([1; 32]), recovery: Hash::from_bytes([2; 32]) };
    assert!(Recoverable::verify_genesis(&opening, &kit, &names).is_err());

    // It comes back as it was, and a coin of whoever builds this pays the
    // fee. Every rule the compiler writes for a successor is met. The
    // placeholder refuses.
    let layout = Layout::paired(vec![payer(), (Extra::placeholder(&kit, &placeholder), placeholder_output(&placeholder, 1))]);
    let (tx, entries) = layout.build();
    assert_refused_by(&tx, &entries, &[1]);

    // It is no better at leaving: alone, to an ordinary output.
    let (tx, entries) = raw(&[Extra::placeholder(&kit, &placeholder)], &[pay(RESERVE - FEE)]);
    assert_rejected(&tx, &entries, 0);
}

#[test]
fn a_controller_that_names_the_placeholder_for_recovery_cannot_take_its_recovery_path() {
    // Shows: with the placeholder in the recovery slot, the recovery path
    // is closed. Beside the placeholder the controller's own script
    // passes and the placeholder refuses. Without it the controller
    // refuses. The spend path is not affected.
    let kit = kit();
    let (spender, unnamed) = (Fixture::open(&kit, 0x21), Fixture::open(&kit, 0x23));
    let placeholder = open_placeholder(&kit, 0x71);
    let controller = open_recoverable(&kit, 0x31, spender.id, placeholder.id);
    let account = open_account_naming(&kit, 0x41, controller.id);
    let asset = deposit(&kit, account.id, 0x51, 10 * KAS);
    let next = RecoverableState { spend: unnamed.id, recovery: placeholder.id };

    let recovering =
        || vec![payer(), (Extra::recovering(&kit, &controller, &next), recoverable_output(&kit, &controller, &next, AT_CONTROLLER))];
    let mut beside = recovering();
    beside.push((Extra::placeholder(&kit, &placeholder), placeholder_output(&placeholder, AT_NAMED)));
    let (tx, entries) = Layout::paired(beside).build();
    assert_refused_by(&tx, &entries, &[AT_NAMED]);
    let (tx, entries) = Layout::paired(recovering()).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // The account pays as ever.
    let scene = Scene { kit, account, controller, spender, recoverer: unnamed.clone(), unnamed, asset };
    let (tx, entries) = scene.payment(Some(&scene.spender)).build();
    assert_accepted(&tx, &entries);
}

#[test]
fn a_controller_that_names_the_placeholder_for_spending_cannot_take_its_spend_path() {
    // Shows: with the placeholder in the spend slot, the spend path is
    // closed. Beside the placeholder the controller's own script passes
    // and the placeholder refuses. Without it the controller refuses.
    // The recovery path is not affected: it installs a spend controller
    // that works.
    let kit = kit();
    let (recoverer, unnamed) = (Fixture::open(&kit, 0x22), Fixture::open(&kit, 0x23));
    let placeholder = open_placeholder(&kit, 0x71);
    let controller = open_recoverable(&kit, 0x31, placeholder.id, recoverer.id);
    let account = open_account_naming(&kit, 0x41, controller.id);
    let asset = deposit(&kit, account.id, 0x51, 10 * KAS);
    // The scene's spender is never used below: the spend slot holds the
    // placeholder.
    let scene = Scene { kit, account, controller, spender: unnamed.clone(), recoverer, unnamed, asset };

    let mut beside = scene.payment(None);
    beside.inputs.insert(AT_NAMED, Extra::placeholder(&scene.kit, &placeholder));
    beside.outputs.insert(AT_NAMED, placeholder_output(&placeholder, AT_NAMED));
    let (tx, entries) = beside.build();
    assert_refused_by(&tx, &entries, &[AT_NAMED]);
    let (tx, entries) = scene.payment(None).build();
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    let next = scene.renamed(scene.unnamed.id);
    let (tx, entries) = scene.recovery(&next, Some(&scene.recoverer)).build();
    assert_accepted(&tx, &entries);
    let renewed = scene.controller.successor(&next, &tx, AT_CONTROLLER).unwrap();
    let after = Scene { controller: renewed, ..scene };
    let (tx, entries) = after.payment(Some(&after.unnamed)).build();
    assert_accepted(&tx, &entries);
}

// ---------------------------------------------------------------------------
// What the script does not refuse
// ---------------------------------------------------------------------------

#[test]
fn a_recovery_that_installs_the_controllers_own_id_opens_that_path_to_anybody() {
    // Shows: the script does not refuse a recovery that writes the
    // controller's own covenant ID into a slot. A path asks for an input
    // of the covenant it names, and the controller is itself such an
    // input. So that path is open afterwards with nothing beside the
    // controller. Only what opens the recovery path can install such a
    // name: it is a mistake of whoever writes the names of a recovery,
    // not a way in for a stranger. The library's `recovery_step` refuses
    // to make such a step. The script does not, and a witness built
    // without that function installs the name.
    //
    // An account that names itself is frozen, because the account asks
    // for its controller at input 1 and stands at input 0. This script
    // asks for its two outputs at any input.

    // The controller's own ID in the spend slot: anybody pays.
    let scene = scene();
    let own = scene.renamed(scene.controller.id);
    let why = "a recoverable controller does not name itself";
    assert_eq!(scene.controller.recovery_step(&scene.kit, &own).unwrap_err().to_string(), why);
    let (tx, entries) = scene.recovery(&own, Some(&scene.recoverer)).build();
    assert_accepted(&tx, &entries);
    let renewed = scene.controller.successor(&own, &tx, AT_CONTROLLER).unwrap();
    renewed.check(&scene.kit).unwrap();
    let open = Scene { controller: renewed, ..scene };
    let (tx, entries) = open.payment(None).build();
    assert_accepted(&tx, &entries);

    // The controller's own ID in the recovery slot: anybody installs two
    // names, and what they name then pays.
    let scene = common::scene();
    let own = RecoverableState { recovery: scene.controller.id, ..scene.controller.state };
    assert_eq!(scene.controller.recovery_step(&scene.kit, &own).unwrap_err().to_string(), why);
    let (tx, entries) = scene.recovery(&own, Some(&scene.recoverer)).build();
    assert_accepted(&tx, &entries);
    let renewed = scene.controller.successor(&own, &tx, AT_CONTROLLER).unwrap();
    let open = Scene { controller: renewed, ..scene };
    let theirs = RecoverableState { spend: open.unnamed.id, recovery: open.unnamed.id };
    let (tx, entries) = open.recovery(&theirs, None).build();
    assert_accepted(&tx, &entries);
    let taken = open.controller.successor(&theirs, &tx, AT_CONTROLLER).unwrap();
    let taken = Scene { controller: taken, ..open };
    let (tx, entries) = taken.payment(Some(&taken.unnamed)).build();
    assert_accepted(&tx, &entries);
}

#[test]
fn a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody() {
    // The same mistake with another name. The account is an input of
    // every payment, so a spend path that names the account's own ID
    // asks for nothing but the account. Anybody pays from then on, with
    // no further controller in the transaction.
    //
    // `recovery_step` refuses the controller's own ID and cannot refuse
    // this one: it does not know which account the controller serves.
    // The spend builder knows the accounts of a spend, and refuses a step
    // that comes back naming one of them
    // (`a_repair_that_names_an_account_of_the_spend_is_refused` in
    // signed_paths.rs). The script does not look at what a name leads to.
    let scene = scene();
    let named = scene.renamed(scene.account.id);
    let why = "a recoverable controller does not name itself";
    assert_eq!(scene.controller.recovery_step(&scene.kit, &scene.renamed(scene.controller.id)).unwrap_err().to_string(), why);
    scene.controller.recovery_step(&scene.kit, &named).unwrap();
    let (tx, entries) = scene.recovery(&named, Some(&scene.recoverer)).build();
    assert_accepted(&tx, &entries);
    let renewed = scene.controller.successor(&named, &tx, AT_CONTROLLER).unwrap();
    renewed.check_named_by(&scene.kit, &scene.account).unwrap();

    // The account, its controller and the asset, and nobody who decides.
    let open = Scene { controller: renewed, ..scene };
    let (tx, entries) = open.payment(None).build();
    assert_eq!(entries.len(), 3);
    assert_accepted(&tx, &entries);
}

#[test]
fn one_output_in_both_slots_opens_both_paths() {
    // Shows: the script does not ask that the two names differ. The
    // library does: it opens no controller that names one output in both
    // slots, takes no opening of one for a controller, and makes no step
    // that installs one. Past the library, a recovery can install one
    // output in both slots, and that output then opens both paths: what
    // speaks for everyday transactions also replaces the names and moves
    // the account.
    let scene = scene();
    let both = RecoverableState { spend: scene.unnamed.id, recovery: scene.unnamed.id };
    let why = "the spend controller and the recovery controller are two outputs";
    let refused = Recoverable::genesis(&scene.kit, &funding(0x32, 2, RESERVE + FEE), ordinary_unlock(), &both, RESERVE, &[]);
    assert_eq!(refused.unwrap_err().to_string(), why);
    let (opening, _) = open_recoverable_unchecked(&scene.kit, 0x32, both);
    assert_eq!(Recoverable::verify_genesis(&opening, &scene.kit, &both).unwrap_err().to_string(), why);
    assert_eq!(scene.controller.recovery_step(&scene.kit, &both).unwrap_err().to_string(), why);

    let (tx, entries) = scene.recovery(&both, Some(&scene.recoverer)).build();
    assert_accepted(&tx, &entries);
    let renewed = scene.controller.successor(&both, &tx, AT_CONTROLLER).unwrap();
    let after = Scene { controller: renewed, ..scene };
    let (tx, entries) = after.payment(Some(&after.unnamed)).build();
    assert_accepted(&tx, &entries);
    let (tx, entries) = after.recovery(&after.renamed(after.spender.id), Some(&after.unnamed)).build();
    assert_accepted(&tx, &entries);
}
