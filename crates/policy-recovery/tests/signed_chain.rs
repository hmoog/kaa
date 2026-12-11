//! Chains of recoveries with a real signature scheme at every level.
//!
//! A recovery controller with a recovery of its own is another
//! recovery policy: it names the key chain that speaks for it and the
//! next controller down. `tests/chain.rs` shows such chains with a fixture
//! that checks nothing in place of every key. Here every level has a key
//! chain of kaa-sigscheme-ots, and one signature covers the whole repair.
//!
//! Three levels are chained. The second repairs the first, the third
//! repairs both above it in one transaction, and a lower level is
//! repaired without the account in the transaction.
//!
//! The signing library assembles every repair that has the account in
//! it: the levels are policies between the account and the controller that
//! signs. The one repair without the account is built by hand, because
//! that library starts a transaction at an account.
//!
//! Every key chain here is of the same scheme. Nothing in the
//! recovery policy depends on that.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Every key is a public test
//! value.

mod common;
mod keys;

use common::*;
use kaa_devkit_argent::{AccountCoin, Coin, Controller, Policy};
use kaa_policy_recovery::{Recoverable, RecoverableState, Recovery};
use kaa_sigscheme_ots::Spend;
use kaspa_consensus_core::{
    mass::transaction_estimated_serialized_size,
    tx::{Transaction, UtxoEntry},
};
use keys::*;

/// One level of a chain: a key chain, and the controller that names it
/// and the level below.
struct Level {
    keys: Keys,
    controller: Recoverable,
}

impl Level {
    fn open(kits: &Kits, tag: u8, below: Recovery) -> Self {
        let keys = Keys::open(kits, tag);
        let controller = recoverable(kits, tag, keys.id(), below);
        Self { keys, controller }
    }
}

/// An account behind three levels. The first level's key chain spends.
/// Each level names the next for recovery, and the last names no recovery
/// controller, ever.
struct Chained {
    kits: Kits,
    first: Level,
    second: Level,
    third: Level,
    account: AccountCoin,
    coin: Coin,
}

fn chained(tag: u8) -> Chained {
    let kits = kits();
    let third = Level::open(&kits, tag + 0x20, Recovery::Never);
    let second = Level::open(&kits, tag + 0x10, Recovery::Controller(third.controller.id));
    let first = Level::open(&kits, tag, Recovery::Controller(second.controller.id));
    let account = open_account_naming(&kits.rec, tag, first.controller.id);
    let coin = deposit(&kits.rec, account.id, tag, 10 * KAS);
    Chained { kits, first, second, third, account, coin }
}

impl Chained {
    /// A repair that `keys` sign with `path` between the account and
    /// them. The coin comes back at the account's address, less the fee.
    fn repair(&self, keys: &Keys, path: Vec<Policy>) -> Spend {
        keys.plan(
            &self.account,
            path,
            vec![self.coin.clone()],
            vec![to_the_account(&self.kits, &self.account, 10 * KAS - FEE)],
        )
    }

    /// The first level on its recovery path, coming back naming `fresh`
    /// for spending and the second level for recovery as before.
    fn first_renamed(&self, fresh: &Keys) -> (RecoverableState, Policy) {
        let next = RecoverableState {
            spend: fresh.id(),
            recovery: Recovery::Controller(self.second.controller.id),
        };
        (next, repaired(&self.kits, &self.first.controller, &next))
    }
}

#[test]
fn a_recovery_controller_that_is_itself_a_recovery_policy_repairs_the_level_above() {
    // The first level's chain has stopped. The second level speaks: the
    // second level's controller takes its spend path at input 0 and comes
    // back unchanged, the account stands at input 1, the first level's
    // controller takes its recovery path right after it and comes back
    // naming a fresh key chain, and the second level's key chain signs
    // the whole transaction at input 3. Two controllers of one script
    // stand in one transaction. The library puts the second level in
    // front of the account: on its spend path it holds the input right
    // before it, and in front of the account that is nothing.
    let scene = chained(0x41);
    let kits = &scene.kits;
    let fresh = Keys::open(kits, 0x91);
    let (next, renamed) = scene.first_renamed(&fresh);
    let repair =
        scene.repair(&scene.second.keys, vec![renamed, agreeing(kits, &scene.second.controller)]);
    assert_eq!(
        (repair.account_index(), repair.policy_indexes(), repair.signer_index()),
        (1, vec![2, 0], 3)
    );
    let (tx, entries) = scene.second.keys.signed(kits, &repair);
    assert_eq!(entries.len(), 5);
    assert_accepted(&tx, &entries);

    // The fresh chain pays from the same account, and the first level
    // still names the second for the next repair.
    let (account, _) = repair.successors(&tx).unwrap();
    let first = scene.first.controller.successor(&next, &tx, repair.policy_indexes()[0]).unwrap();
    assert_eq!(first.state.recovery, Recovery::Controller(scene.second.controller.id));
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = fresh.plan(
        &account,
        vec![agreeing(kits, &first)],
        vec![change],
        vec![paid_out(10 * KAS - 2 * FEE)],
    );
    assert_eq!(payment.account_index(), 0);
    let (paid, entries) = fresh.signed(kits, &payment);
    assert_accepted(&paid, &entries);
}

#[test]
fn a_level_is_opened_only_by_the_controller_below_it_and_that_one_only_by_its_own_key_chain() {
    let scene = chained(0x43);
    let kits = &scene.kits;
    let fresh = Keys::open(kits, 0x93);

    // The second level's key chain without the second level's controller:
    // the first level names the controller, not the key chain behind it.
    // The signature is good, and the first level refuses.
    let (_, renamed) = scene.first_renamed(&fresh);
    let (tx, entries) =
        scene.second.keys.signed_unrun(kits, &scene.repair(&scene.second.keys, vec![renamed]));
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // The second level's controller beside a key chain it does not name:
    // the third level's signs here. The first level's controller sees the
    // second among the inputs and passes. The second, at input 0, refuses,
    // and one refused input makes the transaction invalid.
    let (_, renamed) = scene.first_renamed(&fresh);
    let path = vec![renamed, agreeing(kits, &scene.second.controller)];
    let (tx, entries) = scene.third.keys.signed_unrun(kits, &scene.repair(&scene.third.keys, path));
    assert_refused_by(&tx, &entries, &[0]);
}

#[test]
fn the_last_level_repairs_every_level_above_it_in_one_transaction() {
    // The chains of the first and of the second level have both stopped.
    // The third level's controller agrees at input 0, in front of the
    // account at input 1. The first level's controller takes its recovery
    // path at input 2 and the second level's at input 3. That puts the
    // second level among the inputs, which is all the first level's
    // recovery path asks for, so the first is repaired in the same
    // transaction. The third level's key chain signs at input 4.
    let scene = chained(0x45);
    let kits = &scene.kits;
    let (fresh_first, fresh_second) = (Keys::open(kits, 0x95), Keys::open(kits, 0x97));
    let (first_next, first_renamed) = scene.first_renamed(&fresh_first);
    let second_next = RecoverableState {
        spend: fresh_second.id(),
        recovery: Recovery::Controller(scene.third.controller.id),
    };
    let path = vec![
        first_renamed,
        repaired(kits, &scene.second.controller, &second_next),
        agreeing(kits, &scene.third.controller),
    ];
    let repair = scene.repair(&scene.third.keys, path);
    assert_eq!(
        (repair.account_index(), repair.policy_indexes(), repair.signer_index()),
        (1, vec![2, 3, 0], 4)
    );
    let (tx, entries) = scene.third.keys.signed(kits, &repair);
    assert_eq!(entries.len(), 6);
    assert_accepted(&tx, &entries);

    // The first level works again with its fresh chain.
    let (account, _) = repair.successors(&tx).unwrap();
    let first =
        scene.first.controller.successor(&first_next, &tx, repair.policy_indexes()[0]).unwrap();
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = fresh_first.plan(
        &account,
        vec![agreeing(kits, &first)],
        vec![change.clone()],
        vec![paid_out(10 * KAS - 2 * FEE)],
    );
    let (paid, entries) = fresh_first.signed(kits, &payment);
    assert_accepted(&paid, &entries);

    // So does the second: its fresh chain repairs the first once more.
    let second =
        scene.second.controller.successor(&second_next, &tx, repair.policy_indexes()[1]).unwrap();
    let again = Keys::open(kits, 0x99);
    let next = RecoverableState { spend: again.id(), recovery: Recovery::Controller(second.id) };
    let once_more = fresh_second.plan(
        &account,
        vec![repaired(kits, &first, &next), agreeing(kits, &second)],
        vec![change],
        vec![to_the_account(kits, &account, 10 * KAS - 2 * FEE)],
    );
    let (tx, entries) = fresh_second.signed(kits, &once_more);
    assert_accepted(&tx, &entries);
}

#[test]
fn a_lower_level_is_repaired_without_the_account() {
    // The second level's chain has stopped and the first level is fine.
    // The third level repairs the second in a transaction that holds
    // neither the account nor the first level's controller: the third
    // level's controller stands at input 0 and comes back as it was, the
    // second level's controller takes its recovery path at input 1, and
    // the third level's key chain signs at input 2. A coin of the owner
    // pays the fee. It is signed for like every other input, and it
    // needs its own key's signature besides.
    //
    // The key chain's witness says that the account stands at input 0,
    // and what stands there takes the account's place in the signed
    // message: here that is the third level's controller.
    let scene = chained(0x4b);
    let kits = &scene.kits;
    let kit = &kits.rec;
    let fresh = Keys::open(kits, 0x9f);
    let next = RecoverableState {
        spend: fresh.id(),
        recovery: Recovery::Controller(scene.third.controller.id),
    };
    let (signing, moved_on) = scene.third.keys.by_hand(kits, 2);
    let inputs = [
        Extra::spending(kit, &scene.third.controller),
        Extra::recovering(kit, &scene.second.controller, &next),
        signing,
        Extra::ordinary(ordinary_coin(0xee, KAS)),
    ];
    let outputs = [
        recoverable_output(kit, &scene.third.controller, &scene.third.controller.state, 0),
        recoverable_output(kit, &scene.second.controller, &next, 1),
        moved_on,
        pay(KAS - FEE),
    ];
    let (mut tx, entries) = raw(&inputs, &outputs);
    // The two levels ask for nothing but each other and the key chain's
    // controller among the inputs, so they pass before anything is
    // signed. The key chain's controller has no witness yet.
    assert_passes(&tx, &entries, 0);
    assert_passes(&tx, &entries, 1);
    assert!(run(&tx, &entries, 2).is_err());
    scene.third.keys.sign_exactly(kits, &mut tx, &entries, 2, 0);
    assert_eq!(tx.inputs.len(), 4);
    assert_accepted(&tx, &entries);
}

#[test]
fn what_the_key_chain_of_each_level_does_in_one_transaction() {
    // A thief holds the key chain of one level. Each level's chain pays
    // out what the account holds. The first level's chain does no more:
    // its controller holds the account in place, and its recovery path
    // asks for the second level. The second level's chain repairs the
    // first and moves the account, in one transaction. It does not reach
    // the second level, whose recovery path asks for the third. The third
    // level's chain repairs both above it and moves the account, in one
    // transaction, and does not reach the third level, whose recovery
    // slot names no recovery controller, ever. Each chain signs exactly what is
    // run. A second transaction adds nothing: what a chain reaches
    // depends on the controllers that name it, and it changes none of
    // those below its own level.
    let scene = chained(0x4d);
    let kits = &scene.kits;
    let theirs = Keys::open(kits, 0xb1);
    let taken = |level: &Level| {
        let next = RecoverableState { spend: theirs.id(), ..level.controller.state };
        repaired(kits, &level.controller, &next)
    };
    let moving = |plan: Spend| Spend { next_controller: Some(theirs.id()), ..plan };
    let paying = |keys: &Keys, path: Vec<Policy>| {
        keys.plan(&scene.account, path, vec![scene.coin.clone()], vec![paid_out(10 * KAS - FEE)])
    };

    // The first level's chain.
    let first = &scene.first;
    let (tx, entries) =
        first.keys.signed(kits, &paying(&first.keys, vec![agreeing(kits, &first.controller)]));
    assert_accepted(&tx, &entries);
    // Moving the account on the spend path: the library refuses to sign
    // it, and the controller refuses it.
    let plan = moving(paying(&first.keys, vec![agreeing(kits, &first.controller)]));
    let refusal = plan.message(&kits.ots).unwrap_err().to_string();
    assert!(refusal.contains("the policy at input 1 holds the input before it"), "{refusal}");
    let (tx, entries) = first.keys.signed_unrun(kits, &plan);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    let (tx, entries) =
        first.keys.signed_unrun(kits, &scene.repair(&first.keys, vec![taken(first)]));
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // The second level's chain.
    let second = &scene.second;
    let path = || vec![taken(first), agreeing(kits, &second.controller)];
    let (tx, entries) =
        second.keys.signed(kits, &Spend { repair: true, ..moving(paying(&second.keys, path())) });
    assert_accepted(&tx, &entries);
    let (tx, entries) = second
        .keys
        .signed_unrun(kits, &scene.repair(&second.keys, vec![taken(first), taken(second)]));
    assert_refused_by(&tx, &entries, &[2]);

    // The third level's chain.
    let third = &scene.third;
    let path = || vec![taken(first), taken(second), agreeing(kits, &third.controller)];
    let plan = Spend { repair: true, ..moving(paying(&third.keys, path())) };
    let (tx, entries) = third.keys.signed(kits, &plan);
    assert_accepted(&tx, &entries);
    let (account, _) = plan.successors(&tx).unwrap();
    assert_eq!(account.account.controller, theirs.id());
    // The third level names no recovery controller, ever. The library
    // refuses its recovery path, and past the library its script does.
    let next = RecoverableState { spend: theirs.id(), ..third.controller.state };
    let refusal = third.controller.recovery_policy(&kits.rec, &next).unwrap_err().to_string();
    assert_eq!(refusal, "the recovery path of this recovery policy never opens");
    let by_hand = Policy {
        id: third.controller.id,
        coin: third.controller.coin.clone(),
        unlock: Recoverable::unlock_recovery(&kits.rec, &third.controller.state, &next).unwrap(),
        script: Recoverable::script(&kits.rec, &next).unwrap(),
        holds_input_before: false,
        asks_for: None,
        names: next.named(),
    };
    let all = vec![taken(first), taken(second), by_hand];
    let (tx, entries) = third.keys.signed_unrun(kits, &scene.repair(&third.keys, all));
    assert_refused_by(&tx, &entries, &[3]);
}

#[test]
fn what_a_repair_costs() {
    // Printed with `--nocapture`: inputs, outputs, bytes and the script
    // units of each input.
    let size = |tx: &Transaction, entries: &[UtxoEntry]| {
        let units: Vec<u64> =
            (0..entries.len()).map(|index| run(tx, entries, index).unwrap()).collect();
        (tx.inputs.len(), tx.outputs.len(), transaction_estimated_serialized_size(tx), units)
    };
    let scene = chained(0x49);
    let kits = &scene.kits;
    println!(
        "scripts: recovery policy {} bytes, one-time-signature sigscheme {} bytes",
        scripts().script_bytes().unwrap(),
        ots_scripts().script_bytes().unwrap()
    );

    // An account that names the key chain's controller itself, for
    // comparison: no policy at all.
    let alone = Keys::open(kits, 0xd1);
    let bare = open_account_naming(&kits.rec, 0xd1, alone.id());
    let coin = deposit(&kits.rec, bare.id, 0xd1, 10 * KAS);
    let direct = alone.plan(
        &bare,
        vec![],
        vec![coin],
        vec![paid_out(4 * KAS), to_the_account(kits, &bare, 6 * KAS - FEE)],
    );
    let (tx, entries) = alone.signed(kits, &direct);
    let direct_bytes = transaction_estimated_serialized_size(&tx);
    println!(
        "a payment of an account that names the key chain directly: {:?}",
        size(&tx, &entries)
    );

    // The same payment behind one recovery policy.
    let payment = scene.first.keys.plan(
        &scene.account,
        vec![agreeing(kits, &scene.first.controller)],
        vec![scene.coin.clone()],
        vec![paid_out(4 * KAS), to_the_account(kits, &scene.account, 6 * KAS - FEE)],
    );
    let (tx, entries) = scene.first.keys.signed(kits, &payment);
    let behind_bytes = transaction_estimated_serialized_size(&tx);
    println!("the same payment behind a recovery policy: {:?}", size(&tx, &entries));
    println!("one level adds {} bytes to a payment", behind_bytes - direct_bytes);

    // The second level repairs the first.
    let fresh = Keys::open(kits, 0x9d);
    let (_, renamed) = scene.first_renamed(&fresh);
    let repair =
        scene.repair(&scene.second.keys, vec![renamed, agreeing(kits, &scene.second.controller)]);
    let (tx, entries) = scene.second.keys.signed(kits, &repair);
    let repair_bytes = transaction_estimated_serialized_size(&tx);
    println!("the second level repairs the first: {:?}", size(&tx, &entries));

    // The third level repairs both above it.
    let (fresh_first, fresh_second) = (Keys::open(kits, 0xa5), Keys::open(kits, 0xa7));
    let (_, renamed) = scene.first_renamed(&fresh_first);
    let second_next = RecoverableState {
        spend: fresh_second.id(),
        recovery: Recovery::Controller(scene.third.controller.id),
    };
    let path = vec![
        renamed,
        repaired(kits, &scene.second.controller, &second_next),
        agreeing(kits, &scene.third.controller),
    ];
    let (tx, entries) = scene.third.keys.signed(kits, &scene.repair(&scene.third.keys, path));
    println!("the third level repairs both above it: {:?}", size(&tx, &entries));

    let both_bytes = transaction_estimated_serialized_size(&tx);

    // A signature is the same size whatever it signs, so these sizes are
    // fixed. The documents quote them. A level on its spend path costs
    // one input, one output and a script that checks no signature.
    assert_eq!(
        (direct_bytes, behind_bytes, repair_bytes, both_bytes),
        (9_450, 9_835, 10_234, 10_685)
    );
}
