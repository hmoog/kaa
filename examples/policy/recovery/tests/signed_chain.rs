//! Chains of recoveries with a real signature scheme in every slot.
//!
//! A recovery controller with a recovery of its own is another recovery policy: it names the key
//! chain that speaks for it and the next controller down. `tests/chain.rs` shows such chains with a
//! fixture that checks nothing in place of every key. Here every slot has a key chain of
//! kaa-examples-sigscheme-ots, and one signature covers the whole transaction.
//!
//! Three levels are chained, and the last names a fourth key chain for recovery. The key chain of
//! each level pays: every level above it takes its recovery path and comes back as it was. None of
//! the three changes a level or moves the account. The fourth key chain does all of that, in one
//! transaction.
//!
//! The signing library assembles every transaction that has the account in it: the levels are
//! policies between the account and the controller that signs, and each receives the reference to
//! the input before it. The one repair without the account is built by hand, because that library
//! starts a transaction at an account.
//!
//! Every key chain here is of the same scheme. Nothing in the recovery policy depends on that.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node. Every key is a public test value.

mod common;
mod keys;

use common::*;
use kaa_core_account::Account;
use kaa_devkit_argent::{Kit, LiveExt};
use kaa_devkit_wallet::{Coin, Live, Policy};
use kaa_examples_policy_recovery::{Recoverable, Recovery};
use kaa_examples_sigscheme_ots::Ots;
use kaspa_consensus_core::{
    mass::transaction_estimated_serialized_size,
    tx::{Transaction, UtxoEntry},
};
use keys::{Plan, *};

/// An account behind three levels. Each level names a key chain of its own for spending and the
/// next level for recovery, and the last names the key chain `last` for recovery.
struct Chained {
    kit: Kit<'static>,
    first: Level,
    second: Level,
    third: Level,
    last: Keys,
    account: Live<Account>,
    coin: Coin,
}

fn chained(tag: u8) -> Chained {
    let kit = signing_kit();
    let last = Keys::open(&kit, tag + 0x30);
    let third = Level::open(&kit, tag + 0x20, Recovery::Controller(last.id()));
    let second = Level::open(&kit, tag + 0x10, Recovery::Controller(third.controller.id));
    let first = Level::open(&kit, tag, Recovery::Controller(second.controller.id));
    let account = kit.open_account(tag, first.controller.id);
    let coin = kit.deposit(account.id, tag, 10 * KAS);
    Chained { kit, first, second, third, last, account, coin }
}

impl Chained {
    /// A transaction that `keys` sign with `path` between the account and them. The coin comes back
    /// at the account's address, less the fee.
    fn keeping(&self, keys: &Keys, path: Vec<Policy>) -> Plan {
        keys.plan(
            &self.account,
            path,
            vec![self.coin.clone()],
            vec![self.kit.change(self.account.id, 10 * KAS - FEE)],
        )
    }

    /// The same with the coin paid out.
    fn paying(&self, keys: &Keys, path: Vec<Policy>) -> Plan {
        keys.plan(&self.account, path, vec![self.coin.clone()], vec![pay(10 * KAS - FEE)])
    }

    /// The path to the key chain of level `level`, counted from 1: every level above it on its
    /// recovery path as it is, and that level on its spend path.
    fn way_to(&self, level: usize) -> Vec<Policy> {
        let kit = &self.kit;
        let levels = [&self.first, &self.second, &self.third];
        let mut path: Vec<Policy> =
            levels[..level - 1].iter().map(|above| passing(kit, &above.controller)).collect();
        path.push(agreeing(kit, &levels[level - 1].controller));
        path
    }

    /// The path to the last key chain: every level on its recovery path as it is.
    fn way_to_the_last(&self) -> Vec<Policy> {
        [&self.first, &self.second, &self.third]
            .iter()
            .map(|level| passing(&self.kit, &level.controller))
            .collect()
    }
}

#[test]
fn the_key_chain_of_a_lower_level_pays_through_the_levels_above_it() {
    // The first level's chain has stopped. The second level's chain pays: the account stands at
    // input 0, the first level's controller takes its recovery path at input 1 and comes back as it
    // was, the second level's controller takes its spend path at input 2, and the second level's
    // key chain signs the whole transaction at input 3. Two controllers of one script stand in one
    // transaction, and neither is changed.
    let scene = chained(0x41);
    let kit = &scene.kit;
    let payment = scene.paying(&scene.second.keys, scene.way_to(2));
    assert_eq!(
        (payment.account_index(), payment.policy_indexes(), payment.signer_index()),
        (0, vec![1, 2], 3)
    );
    assert!(payment.path.iter().all(|policy| !policy.changed));
    let (tx, entries) = scene.second.keys.signed(kit, &payment);
    assert_eq!(entries.len(), 5);
    tx.assert_accepted(&entries);
    for (policy, at) in payment.path.iter().zip(payment.policy_indexes()) {
        let successor = policy.successor(&tx).unwrap();
        assert_eq!(successor.utxo.script_public_key, policy.next_script_public_key);
        assert_eq!(policy.next_script_public_key, entries[at].script_public_key);
    }

    // The third level's chain, one level further down.
    let payment = scene.paying(&scene.third.keys, scene.way_to(3));
    assert_eq!(
        (payment.account_index(), payment.policy_indexes(), payment.signer_index()),
        (0, vec![1, 2, 3], 4)
    );
    let (tx, entries) = scene.third.keys.signed(kit, &payment);
    assert_eq!(entries.len(), 6);
    tx.assert_accepted(&entries);
}

#[test]
fn the_last_key_chain_repairs_every_level_in_one_transaction() {
    // The chains of all three levels have stopped. Every level takes its recovery path and comes
    // back naming a fresh key chain, which passes the change on down to the key chain the last
    // level names for recovery. That one signs at input 4.
    let scene = chained(0x45);
    let kit = &scene.kit;
    let fresh = [Keys::open(kit, 0x95), Keys::open(kit, 0x97), Keys::open(kit, 0x99)];
    let (first_next, first_renamed) = scene.first.renamed(kit, &fresh[0]);
    let (second_next, second_renamed) = scene.second.renamed(kit, &fresh[1]);
    let (_, third_renamed) = scene.third.renamed(kit, &fresh[2]);
    let repair = scene.keeping(&scene.last, vec![first_renamed, second_renamed, third_renamed]);
    assert_eq!(
        (repair.account_index(), repair.policy_indexes(), repair.signer_index()),
        (0, vec![1, 2, 3], 4)
    );
    let (tx, entries) = scene.last.signed(kit, &repair);
    assert_eq!(entries.len(), 6);
    tx.assert_accepted(&entries);

    // The first level works again with its fresh chain.
    let (account, _) = repair.successors(&tx).unwrap();
    let first = scene.first.controller.successor(&first_next, &tx).unwrap();
    assert_eq!(first.state.recovery, Recovery::Controller(scene.second.controller.id));
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = fresh[0].plan(
        &account,
        vec![agreeing(kit, &first)],
        vec![change.clone()],
        vec![pay(10 * KAS - 2 * FEE)],
    );
    let (paid, entries) = fresh[0].signed(kit, &payment);
    paid.assert_accepted(&entries);

    // So does the second: its fresh chain pays through the first.
    let second = scene.second.controller.successor(&second_next, &tx).unwrap();
    let through = fresh[1].plan(
        &account,
        vec![passing(kit, &first), agreeing(kit, &second)],
        vec![change],
        vec![pay(10 * KAS - 2 * FEE)],
    );
    let (paid, entries) = fresh[1].signed(kit, &through);
    paid.assert_accepted(&entries);
}

#[test]
fn a_level_is_asked_only_through_the_controller_that_names_it() {
    let scene = chained(0x43);
    let kit = &scene.kit;

    // The second level's key chain without the second level's controller: the first level names the
    // controller, not the key chain behind it. The library says so. Signed past it, the signature
    // is good, and the first level refuses.
    let plan = scene.paying(&scene.second.keys, vec![passing(kit, &scene.first.controller)]);
    assert_eq!(
        plan.message(kit).unwrap_err().to_string(),
        "policy 0 of the path does not ask for the controller after it"
    );
    let (tx, entries) = scene.second.keys.signed_unrun(kit, &plan);
    tx.assert_refused_by(&entries, &[1]);

    // The second level's controller beside a key chain it does not name: the third level's signs
    // here. The first level's controller finds the second, which receives the reference to the
    // first, and passes. The second refuses, and one refused input makes the transaction invalid.
    let plan = scene.paying(&scene.third.keys, scene.way_to(2));
    let (tx, entries) = scene.third.keys.signed_unrun(kit, &plan);
    tx.assert_refused_by(&entries, &[2]);
}

#[test]
fn a_path_in_another_order_is_refused_before_a_key_signs() {
    // The third level's key chain pays through the two levels above it. With the second and the
    // third level's controllers the other way round, each is asked by an input that does not name
    // it. The library says so before a key signs: the first level's controller asks for the second,
    // and the third stands after it. Signed past it, the scripts refuse.
    let scene = chained(0x47);
    let kit = &scene.kit;
    let way = scene.way_to(3);
    scene.paying(&scene.third.keys, way.clone()).message(kit).unwrap();
    let swapped = vec![way[0].clone(), way[2].clone(), way[1].clone()];
    let plan = scene.paying(&scene.third.keys, swapped);
    assert_eq!(
        plan.message(kit).unwrap_err().to_string(),
        "policy 0 of the path does not ask for the controller after it"
    );
    let (tx, entries) = scene.third.keys.signed_unrun(kit, &plan);
    tx.assert_refused_by(&entries, &[1, 2, 3]);
}

#[test]
fn a_lower_level_is_repaired_without_the_account() {
    // The second level's chain has stopped and the first level is fine. The last key chain repairs
    // the second level in a transaction that holds neither the account nor the first level's
    // controller: the second level's controller takes its recovery path at input 0, the third
    // level's controller passes the change on at input 1, and the last key chain signs at input 2.
    // A coin of the owner pays the fee. It is signed for like every other input, and it needs its
    // own key's signature besides.
    //
    // The key chain's witness says that the account stands at input 0, and what stands there takes
    // the account's place in the signed message: here that is the second level's controller.
    let scene = chained(0x4b);
    let kit = &scene.kit;
    let (second, third) = (&scene.second.controller, &scene.third.controller);
    let fresh = Keys::open(kit, 0x9f);
    let next = Recoverable { spend: fresh.id(), ..second.state };
    let (signing, moved_on) = scene.last.by_hand(kit, 2);
    let inputs = [
        // No caller holds this witness to a caller reference.
        Extra::recovering_asked(kit, second, &next, caller_at(3, false)),
        Extra::recovering_asked(kit, third, &third.state, caller_at(0, true)),
        signing,
        Extra::ordinary(Coin::ordinary(0xee, KAS)),
    ];
    let outputs =
        [second.back(kit, &next, 0), third.back(kit, &third.state, 1), moved_on, pay(KAS - FEE)];
    let (mut tx, entries) = raw(&inputs, &outputs);
    // The second level finds the third, which receives the reference to the second, and passes
    // before anything is signed. The third level asks the key chain's controller, which has no
    // witness yet.
    tx.assert_passes(&entries, 0);
    assert!(tx.run(&entries, 1).is_err());
    assert!(tx.run(&entries, 2).is_err());
    scene.last.sign_exactly(kit, &mut tx, &entries, 2, 0, caller_at(1, true));
    assert_eq!(tx.inputs.len(), 4);
    tx.assert_accepted(&entries);

    // The third level's own key chain does not sign that repair: asked about a change, the third
    // level's spend path refuses.
    let (signing, moved_on) = scene.third.keys.by_hand(kit, 2);
    let inputs = [
        Extra::recovering_asked(kit, second, &next, caller_at(3, false)),
        Extra::spending_asked(kit, third, caller_at(0, true)),
        signing,
        Extra::ordinary(Coin::ordinary(0xee, KAS)),
    ];
    let outputs = [outputs[0].clone(), outputs[1].clone(), moved_on, pay(KAS - FEE)];
    let (mut tx, entries) = raw(&inputs, &outputs);
    scene.third.keys.sign_exactly(kit, &mut tx, &entries, 2, 0, caller_at(1, false));
    tx.assert_refused_by(&entries, &[1]);
}

#[test]
fn what_the_key_chain_of_each_level_does_in_one_transaction() {
    // A thief holds one key chain. The key chain of each level pays out what the account holds, and
    // does no more: it does not move the account and replaces no name, not of the levels above it
    // and not of its own. The key chain the last level names for recovery does all of it in one
    // transaction. Each chain signs exactly what is run. A second transaction adds nothing: what a
    // chain reaches depends on the controllers that name it, and the three change none of those.
    let scene = chained(0x4d);
    let kit = &scene.kit;
    let theirs = Keys::open(kit, 0xb1);
    let levels = [&scene.first, &scene.second, &scene.third];
    let taken = |level: &Level| level.renamed(kit, &theirs).1;
    let moving = |plan: Plan| plan.change_controller(theirs.id());
    let answers_none = |at: usize| {
        format!("policy {at} of the path is asked about a change, and its witness answers none")
    };

    for (at, level) in levels.iter().enumerate() {
        let keys = &level.keys;
        // It pays.
        let (tx, entries) = keys.signed(kit, &scene.paying(keys, scene.way_to(at + 1)));
        tx.assert_accepted(&entries);

        // Moving the account: the library refuses to sign it, and the level's spend path refuses
        // it.
        let plan = moving(scene.paying(keys, scene.way_to(at + 1)));
        assert_eq!(plan.message(kit).unwrap_err().to_string(), answers_none(at));
        let (tx, entries) = keys.signed_unrun(kit, &plan);
        tx.assert_refused_by(&entries, &[at + 1]);

        // Replacing the name of a level above it: the same.
        for above in 0..at {
            let mut path = scene.way_to(at + 1);
            path[above] = taken(levels[above]);
            let plan = scene.keeping(keys, path);
            assert_eq!(plan.message(kit).unwrap_err().to_string(), answers_none(at));
            let (tx, entries) = keys.signed_unrun(kit, &plan);
            tx.assert_refused_by(&entries, &[at + 1]);
        }

        // Replacing its own level's name: that level's recovery path asks the controller below it,
        // which is not this key chain's.
        let mut path = scene.way_to(at + 1);
        path[at] = taken(level);
        let plan = scene.keeping(keys, path);
        assert_eq!(
            plan.message(kit).unwrap_err().to_string(),
            format!("policy {at} of the path does not ask for the controller after it")
        );
        let (tx, entries) = keys.signed_unrun(kit, &plan);
        tx.assert_refused_by(&entries, &[at + 1]);
    }

    // The key chain the last level names for recovery pays, with every level as it is.
    let last = &scene.last;
    let (tx, entries) = last.signed(kit, &scene.paying(last, scene.way_to_the_last()));
    tx.assert_accepted(&entries);
    // And it takes every level and the account in one transaction.
    let all: Vec<Policy> = levels.iter().map(|level| taken(level)).collect();
    let plan = moving(scene.paying(last, all));
    let (tx, entries) = last.signed(kit, &plan);
    tx.assert_accepted(&entries);
    let (account, _) = plan.successors(&tx).unwrap();
    assert_eq!(account.state.controller, theirs.id());
}

#[test]
fn what_a_repair_costs() {
    // Printed with `--nocapture`: inputs, outputs, bytes and the script units of each input.
    let size = |tx: &Transaction, entries: &[UtxoEntry]| {
        let units: Vec<u64> =
            (0..entries.len()).map(|index| tx.run(entries, index).unwrap()).collect();
        (tx.inputs.len(), tx.outputs.len(), transaction_estimated_serialized_size(tx), units)
    };
    let scene = chained(0x49);
    let kit = &scene.kit;
    println!(
        "scripts: recovery policy {} bytes, one-time-signature sigscheme {} bytes",
        Recoverable::script_len(scripts()).unwrap(),
        Ots::script_len(ots_scripts()).unwrap()
    );

    // An account that names the key chain's controller itself, for comparison: no policy at all.
    let alone = Keys::open(kit, 0xd1);
    let bare = kit.open_account(0xd1, alone.id());
    let coin = kit.deposit(bare.id, 0xd1, 10 * KAS);
    let direct = alone.plan(
        &bare,
        vec![],
        vec![coin],
        vec![pay(4 * KAS), kit.change(bare.id, 6 * KAS - FEE)],
    );
    let (tx, entries) = alone.signed(kit, &direct);
    let direct_bytes = transaction_estimated_serialized_size(&tx);
    println!(
        "a payment of an account that names the key chain directly: {:?}",
        size(&tx, &entries)
    );

    // The same payment behind one recovery policy, and through one and two levels above the one
    // whose key chain signs.
    let outputs = || vec![pay(4 * KAS), kit.change(scene.account.id, 6 * KAS - FEE)];
    let mut bytes = vec![];
    for (level, keys) in [(1, &scene.first.keys), (2, &scene.second.keys), (3, &scene.third.keys)] {
        let payment =
            keys.plan(&scene.account, scene.way_to(level), vec![scene.coin.clone()], outputs());
        let (tx, entries) = keys.signed(kit, &payment);
        bytes.push(transaction_estimated_serialized_size(&tx));
        println!("the same payment by the key chain of level {level}: {:?}", size(&tx, &entries));
    }
    println!("one level adds {} bytes to a payment", bytes[0] - direct_bytes);

    // The last key chain repairs the first level, and all three.
    let fresh = [Keys::open(kit, 0x9d), Keys::open(kit, 0xa5), Keys::open(kit, 0xa7)];
    let mut path = scene.way_to_the_last();
    path[0] = scene.first.renamed(kit, &fresh[0]).1;
    let (tx, entries) = scene.last.signed(kit, &scene.keeping(&scene.last, path.clone()));
    let repair_bytes = transaction_estimated_serialized_size(&tx);
    println!("the last key chain repairs the first level: {:?}", size(&tx, &entries));
    path[1] = scene.second.renamed(kit, &fresh[1]).1;
    path[2] = scene.third.renamed(kit, &fresh[2]).1;
    let (tx, entries) = scene.last.signed(kit, &scene.keeping(&scene.last, path));
    let all_bytes = transaction_estimated_serialized_size(&tx);
    println!("the last key chain repairs all three levels: {:?}", size(&tx, &entries));

    // A signature is the same size whatever it signs, so these sizes are fixed. The documents quote
    // them. A level costs one input, one output and a script that checks no signature.
    assert_eq!(
        (direct_bytes, bytes, repair_bytes, all_bytes),
        (9_466, vec![9_904, 10_408, 10_912], 10_926, 10_926)
    );
}
