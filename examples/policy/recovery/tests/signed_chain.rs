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
//! policies between the account and the controller that signs, and each carries the request of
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
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{AccountCoin, Coin, Policy};
use kaa_examples_policy_recovery::{Recoverable, RecoverableState, Recovery};
use kaspa_consensus_core::{
    mass::transaction_estimated_serialized_size,
    tx::{Transaction, UtxoEntry},
};
use keys::{Plan, *};

/// One level of a chain: a key chain, and the controller that names it and the level below.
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

    /// The level on its recovery path, coming back naming `fresh` for spending and its recovery
    /// controller as before.
    fn renamed(&self, kits: &Kits, fresh: &Keys) -> (RecoverableState, Policy) {
        let next = RecoverableState { spend: fresh.id(), ..self.controller.state };
        (next, repaired(kits, &self.controller, &next))
    }
}

/// An account behind three levels. Each level names a key chain of its own for spending and the
/// next level for recovery, and the last names the key chain `last` for recovery.
struct Chained {
    kits: Kits,
    first: Level,
    second: Level,
    third: Level,
    last: Keys,
    account: AccountCoin,
    coin: Coin,
}

fn chained(tag: u8) -> Chained {
    let kits = kits();
    let last = Keys::open(&kits, tag + 0x30);
    let third = Level::open(&kits, tag + 0x20, Recovery::Controller(last.id()));
    let second = Level::open(&kits, tag + 0x10, Recovery::Controller(third.controller.id));
    let first = Level::open(&kits, tag, Recovery::Controller(second.controller.id));
    let account = open_account_naming(&kits.rec, tag, first.controller.id);
    let coin = kits.rec.deposit(account.id, tag, 10 * KAS);
    Chained { kits, first, second, third, last, account, coin }
}

impl Chained {
    /// A transaction that `keys` sign with `path` between the account and them. The coin comes
    /// back at the account's address, less the fee.
    fn keeping(&self, keys: &Keys, path: Vec<Policy>) -> Plan {
        keys.plan(
            &self.account,
            path,
            vec![self.coin.clone()],
            vec![to_the_account(&self.kits, &self.account, 10 * KAS - FEE)],
        )
    }

    /// The same with the coin paid out.
    fn paying(&self, keys: &Keys, path: Vec<Policy>) -> Plan {
        keys.plan(&self.account, path, vec![self.coin.clone()], vec![paid_out(10 * KAS - FEE)])
    }

    /// The path to the key chain of level `level`, counted from 1: every level above it on its
    /// recovery path as it is, and that level on its spend path.
    fn way_to(&self, level: usize) -> Vec<Policy> {
        let kits = &self.kits;
        let levels = [&self.first, &self.second, &self.third];
        let mut path: Vec<Policy> =
            levels[..level - 1].iter().map(|above| passing(kits, &above.controller)).collect();
        path.push(agreeing(kits, &levels[level - 1].controller));
        path
    }

    /// The path to the last key chain: every level on its recovery path as it is.
    fn way_to_the_last(&self) -> Vec<Policy> {
        [&self.first, &self.second, &self.third]
            .iter()
            .map(|level| passing(&self.kits, &level.controller))
            .collect()
    }
}

#[test]
fn the_key_chain_of_a_lower_level_pays_through_the_levels_above_it() {
    // The first level's chain has stopped. The second level's chain pays: the account stands at
    // input 0, the first level's controller takes its recovery path at input 1 and comes back as
    // it was, the second level's controller takes its spend path at input 2, and the second
    // level's key chain signs the whole transaction at input 3. Two controllers of one script
    // stand in one transaction, and neither is changed.
    let scene = chained(0x41);
    let kits = &scene.kits;
    let payment = scene.paying(&scene.second.keys, scene.way_to(2));
    assert_eq!(
        (payment.account_index(), payment.policy_indexes(), payment.signer_index()),
        (0, vec![1, 2], 3)
    );
    assert!(payment.path.iter().all(|policy| !policy.changed));
    let (tx, entries) = scene.second.keys.signed(kits, &payment);
    assert_eq!(entries.len(), 5);
    tx.assert_accepted(&entries);
    for (policy, at) in payment.path.iter().zip(payment.policy_indexes()) {
        assert_eq!(policy.successor(&tx, at).unwrap().utxo.script_public_key, policy.script);
        assert_eq!(policy.script, entries[at].script_public_key);
    }

    // The third level's chain, one level further down.
    let payment = scene.paying(&scene.third.keys, scene.way_to(3));
    assert_eq!(
        (payment.account_index(), payment.policy_indexes(), payment.signer_index()),
        (0, vec![1, 2, 3], 4)
    );
    let (tx, entries) = scene.third.keys.signed(kits, &payment);
    assert_eq!(entries.len(), 6);
    tx.assert_accepted(&entries);
}

#[test]
fn the_last_key_chain_repairs_every_level_in_one_transaction() {
    // The chains of all three levels have stopped. Every level takes its recovery path and comes
    // back naming a fresh key chain, which passes the change on down to the key chain the last
    // level names for recovery. That one signs at input 4.
    let scene = chained(0x45);
    let kits = &scene.kits;
    let fresh = [Keys::open(kits, 0x95), Keys::open(kits, 0x97), Keys::open(kits, 0x99)];
    let (first_next, first_renamed) = scene.first.renamed(kits, &fresh[0]);
    let (second_next, second_renamed) = scene.second.renamed(kits, &fresh[1]);
    let (_, third_renamed) = scene.third.renamed(kits, &fresh[2]);
    let repair = scene.keeping(&scene.last, vec![first_renamed, second_renamed, third_renamed]);
    assert_eq!(
        (repair.account_index(), repair.policy_indexes(), repair.signer_index()),
        (0, vec![1, 2, 3], 4)
    );
    let (tx, entries) = scene.last.signed(kits, &repair);
    assert_eq!(entries.len(), 6);
    tx.assert_accepted(&entries);

    // The first level works again with its fresh chain.
    let (account, _) = repair.successors(&tx).unwrap();
    let first = scene.first.controller.successor(&first_next, &tx, 1).unwrap();
    assert_eq!(first.state.recovery, Recovery::Controller(scene.second.controller.id));
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = fresh[0].plan(
        &account,
        vec![agreeing(kits, &first)],
        vec![change.clone()],
        vec![paid_out(10 * KAS - 2 * FEE)],
    );
    let (paid, entries) = fresh[0].signed(kits, &payment);
    paid.assert_accepted(&entries);

    // So does the second: its fresh chain pays through the first.
    let second = scene.second.controller.successor(&second_next, &tx, 2).unwrap();
    let through = fresh[1].plan(
        &account,
        vec![passing(kits, &first), agreeing(kits, &second)],
        vec![change],
        vec![paid_out(10 * KAS - 2 * FEE)],
    );
    let (paid, entries) = fresh[1].signed(kits, &through);
    paid.assert_accepted(&entries);
}

#[test]
fn a_level_is_asked_only_through_the_controller_that_names_it() {
    let scene = chained(0x43);
    let kits = &scene.kits;

    // The second level's key chain without the second level's controller: the first level names the
    // controller, not the key chain behind it. The library says so. Signed past it, the signature
    // is good, and the first level refuses.
    let plan = scene.paying(&scene.second.keys, vec![passing(kits, &scene.first.controller)]);
    assert_eq!(
        plan.message(&kits.ots).unwrap_err().to_string(),
        "policy 0 of the path asks for a controller this spend does not hold"
    );
    let (tx, entries) = scene.second.keys.signed_unrun(kits, &plan);
    tx.assert_refused_by(&entries, &[1]);

    // The second level's controller beside a key chain it does not name: the third level's signs
    // here. The first level's controller finds the second with its request and passes. The second
    // refuses, and one refused input makes the transaction invalid.
    let plan = scene.paying(&scene.third.keys, scene.way_to(2));
    let (tx, entries) = scene.third.keys.signed_unrun(kits, &plan);
    tx.assert_refused_by(&entries, &[2]);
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
    let kits = &scene.kits;
    let kit = &kits.rec;
    let (second, third) = (&scene.second.controller, &scene.third.controller);
    let fresh = Keys::open(kits, 0x9f);
    let next = RecoverableState { spend: fresh.id(), ..second.state };
    let (signing, moved_on) = scene.last.by_hand(kits, 2);
    let inputs = [
        // No caller holds this witness to a request.
        Extra::recovering_asked(kit, second, &next, asked(3, false)),
        Extra::recovering_asked(kit, third, &third.state, asked(0, true)),
        signing,
        Extra::ordinary(Coin::ordinary(0xee, KAS)),
    ];
    let outputs = [
        recoverable_output(kit, second, &next, 0),
        recoverable_output(kit, third, &third.state, 1),
        moved_on,
        pay(KAS - FEE),
    ];
    let (mut tx, entries) = raw(&inputs, &outputs);
    // The second level finds the third with its request, and passes before anything is signed. The
    // third level asks the key chain's controller, which has no witness yet.
    tx.assert_passes(&entries, 0);
    assert!(tx.run(&entries, 1).is_err());
    assert!(tx.run(&entries, 2).is_err());
    scene.last.sign_exactly(kits, &mut tx, &entries, 2, 0, asked(1, true));
    assert_eq!(tx.inputs.len(), 4);
    tx.assert_accepted(&entries);

    // The third level's own key chain does not sign that repair: asked about a change, the third
    // level's spend path refuses.
    let (signing, moved_on) = scene.third.keys.by_hand(kits, 2);
    let inputs = [
        Extra::recovering_asked(kit, second, &next, asked(3, false)),
        Extra::spending_asked(kit, third, asked(0, true)),
        signing,
        Extra::ordinary(Coin::ordinary(0xee, KAS)),
    ];
    let outputs = [outputs[0].clone(), outputs[1].clone(), moved_on, pay(KAS - FEE)];
    let (mut tx, entries) = raw(&inputs, &outputs);
    scene.third.keys.sign_exactly(kits, &mut tx, &entries, 2, 0, asked(1, false));
    tx.assert_refused_by(&entries, &[1]);
}

#[test]
fn what_the_key_chain_of_each_level_does_in_one_transaction() {
    // A thief holds one key chain. The key chain of each level pays out what the account holds,
    // and does no more: it does not move the account and replaces no name, not of the levels above
    // it and not of its own. The key chain the last level names for recovery does all of it in one
    // transaction. Each chain signs exactly what is run. A second transaction adds nothing: what a
    // chain reaches depends on the controllers that name it, and the three change none of those.
    let scene = chained(0x4d);
    let kits = &scene.kits;
    let theirs = Keys::open(kits, 0xb1);
    let levels = [&scene.first, &scene.second, &scene.third];
    let taken = |level: &Level| level.renamed(kits, &theirs).1;
    let moving = |plan: Plan| plan.next_controller(Some(theirs.id()));
    let answers_none = |at: usize| {
        format!("policy {at} of the path is asked about a change, and its witness answers none")
    };

    for (at, level) in levels.iter().enumerate() {
        let keys = &level.keys;
        // It pays.
        let (tx, entries) = keys.signed(kits, &scene.paying(keys, scene.way_to(at + 1)));
        tx.assert_accepted(&entries);

        // Moving the account: the library refuses to sign it, and the level's spend path refuses
        // it.
        let plan = moving(scene.paying(keys, scene.way_to(at + 1)));
        assert_eq!(plan.message(&kits.ots).unwrap_err().to_string(), answers_none(at));
        let (tx, entries) = keys.signed_unrun(kits, &plan);
        tx.assert_refused_by(&entries, &[at + 1]);

        // Replacing the name of a level above it: the same.
        for above in 0..at {
            let mut path = scene.way_to(at + 1);
            path[above] = taken(levels[above]);
            let plan = scene.keeping(keys, path);
            assert_eq!(plan.message(&kits.ots).unwrap_err().to_string(), answers_none(at));
            let (tx, entries) = keys.signed_unrun(kits, &plan);
            tx.assert_refused_by(&entries, &[at + 1]);
        }

        // Replacing its own level's name: that level's recovery path asks the controller below it,
        // which is not this key chain's.
        let mut path = scene.way_to(at + 1);
        path[at] = taken(level);
        let plan = scene.keeping(keys, path);
        assert_eq!(
            plan.message(&kits.ots).unwrap_err().to_string(),
            format!("policy {at} of the path asks for a controller this spend does not hold")
        );
        let (tx, entries) = keys.signed_unrun(kits, &plan);
        tx.assert_refused_by(&entries, &[at + 1]);
    }

    // The key chain the last level names for recovery pays, with every level as it is.
    let last = &scene.last;
    let (tx, entries) = last.signed(kits, &scene.paying(last, scene.way_to_the_last()));
    tx.assert_accepted(&entries);
    // And it takes every level and the account in one transaction.
    let all: Vec<Policy> = levels.iter().map(|level| taken(level)).collect();
    let plan = moving(scene.paying(last, all));
    let (tx, entries) = last.signed(kits, &plan);
    tx.assert_accepted(&entries);
    let (account, _) = plan.successors(&tx).unwrap();
    assert_eq!(account.account.controller, theirs.id());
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
    let kits = &scene.kits;
    println!(
        "scripts: recovery policy {} bytes, one-time-signature sigscheme {} bytes",
        scripts().script_len().unwrap(),
        ots_scripts().script_len().unwrap()
    );

    // An account that names the key chain's controller itself, for comparison: no policy at all.
    let alone = Keys::open(kits, 0xd1);
    let bare = open_account_naming(&kits.rec, 0xd1, alone.id());
    let coin = kits.rec.deposit(bare.id, 0xd1, 10 * KAS);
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

    // The same payment behind one recovery policy, and through one and two levels above the one
    // whose key chain signs.
    let outputs = || vec![paid_out(4 * KAS), to_the_account(kits, &scene.account, 6 * KAS - FEE)];
    let mut bytes = vec![];
    for (level, keys) in [(1, &scene.first.keys), (2, &scene.second.keys), (3, &scene.third.keys)] {
        let payment =
            keys.plan(&scene.account, scene.way_to(level), vec![scene.coin.clone()], outputs());
        let (tx, entries) = keys.signed(kits, &payment);
        bytes.push(transaction_estimated_serialized_size(&tx));
        println!("the same payment by the key chain of level {level}: {:?}", size(&tx, &entries));
    }
    println!("one level adds {} bytes to a payment", bytes[0] - direct_bytes);

    // The last key chain repairs the first level, and all three.
    let fresh = [Keys::open(kits, 0x9d), Keys::open(kits, 0xa5), Keys::open(kits, 0xa7)];
    let mut path = scene.way_to_the_last();
    path[0] = scene.first.renamed(kits, &fresh[0]).1;
    let (tx, entries) = scene.last.signed(kits, &scene.keeping(&scene.last, path.clone()));
    let repair_bytes = transaction_estimated_serialized_size(&tx);
    println!("the last key chain repairs the first level: {:?}", size(&tx, &entries));
    path[1] = scene.second.renamed(kits, &fresh[1]).1;
    path[2] = scene.third.renamed(kits, &fresh[2]).1;
    let (tx, entries) = scene.last.signed(kits, &scene.keeping(&scene.last, path));
    let all_bytes = transaction_estimated_serialized_size(&tx);
    println!("the last key chain repairs all three levels: {:?}", size(&tx, &entries));

    // A signature is the same size whatever it signs, so these sizes are fixed. The documents quote
    // them. A level costs one input, one output and a script that checks no signature.
    assert_eq!(
        (direct_bytes, bytes, repair_bytes, all_bytes),
        (9_473, vec![9_911, 10_415, 10_919], 10_933, 10_933)
    );
}
