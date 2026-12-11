//! The two paths with a real signature scheme in the slots.
//!
//! The other tests of this crate name a fixture that checks nothing
//! wherever a recovery policy takes a spend controller or a recovery
//! controller, so that every refusal there is the recovery policy's
//! own. Here the slots hold sigschemes that check a signature:
//! one-time-signature sigschemes of kaa-sigscheme-ots, each with a key
//! chain of its own. So these tests show what the two scripts enforce
//! together.
//!
//! Neither library knows the other. The recovery policy hands itself out
//! as a `Policy`, on its spend path or on its recovery path, and the
//! signing library lays the policies between the account and the controller
//! that signs. A payment, a repair and a move of the account are the same
//! assembly with other policies.
//!
//! - A payment runs three scripts beside the coin, and one of them checks a signature.
//! - Only the key chain that is named opens a path, however good another one's signature is.
//! - The key chain that spends cannot move the account, cannot change the two names, cannot take
//!   the controller's value, cannot give the controller a second output or none and does not open
//!   the recovery path, although its signature covers each of those transactions exactly. It may
//!   put the outputs of a payment in any order.
//! - A signature for one account is not good for another whose controller names the same key chain.
//! - The key chain that is named for recovery repairs the account. It is also a master key: it can
//!   pay out what the account holds and move the account.
//! - An account that named a key chain directly moves behind a recovery policy by one signature of
//!   that chain.
//! - This library makes a policy only of a controller that is what it says, and the signing journal
//!   runs the whole path before it binds a key. It signs for a policy that comes back changed only
//!   when the spend says that it is a repair.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Every key is a public test
//! value.

mod common;
mod keys;

use common::*;
use kaa_devkit_argent::{AccountCoin, Coin, Controller, Policy};
use kaa_policy_recovery::{Recoverable, RecoverableState, Recovery};
use kaa_sigscheme_ots::{Beside, OtsState, Spend, Wallet};
use kaspa_consensus_core::tx::{CovenantBinding, Transaction};
use keys::*;

/// Where the signing controller stands behind one policy.
const AT_SIGNER: usize = 2;

/// An account whose controller names one key chain to spend and a second
/// key chain to recover. It holds one coin of 10 KAS.
struct Pair {
    kits: Kits,
    spending: Keys,
    rescue: Keys,
    controller: Recoverable,
    account: AccountCoin,
    coin: Coin,
}

fn pair(tag: u8) -> Pair {
    let kits = kits();
    let spending = Keys::open(&kits, tag);
    let rescue = Keys::open(&kits, tag + 0x08);
    let controller = recoverable(&kits, tag, spending.id(), Recovery::Controller(rescue.id()));
    let account = open_account_naming(&kits.rec, tag, controller.id);
    let coin = deposit(&kits.rec, account.id, tag, 10 * KAS);
    Pair { kits, spending, rescue, controller, account, coin }
}

impl Pair {
    /// The whole coin paid out, less the fee, signed for by `keys` with
    /// `path` between the account and them.
    fn paying(&self, keys: &Keys, path: Vec<Policy>) -> Spend {
        keys.plan(&self.account, path, vec![self.coin.clone()], vec![paid_out(10 * KAS - FEE)])
    }

    /// The honest payment: the key chain that spends, behind the
    /// controller on its spend path.
    fn payment(&self) -> Spend {
        self.paying(&self.spending, vec![agreeing(&self.kits, &self.controller)])
    }

    /// The coin back at the account's address, less the fee, signed for by
    /// `keys` with `path` between the account and them.
    fn keeping(&self, keys: &Keys, path: Vec<Policy>) -> Spend {
        keys.plan(
            &self.account,
            path,
            vec![self.coin.clone()],
            vec![to_the_account(&self.kits, &self.account, 10 * KAS - FEE)],
        )
    }
}

// ---------------------------------------------------------------------------
// The spend path
// ---------------------------------------------------------------------------

#[test]
fn a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature() {
    let scene = pair(0x10);
    let kits = &scene.kits;
    let controller = &scene.controller;
    let plan = scene.payment();
    assert_eq!((plan.signer_index(), plan.first_free()), (AT_SIGNER, 3));
    let (tx, entries) = scene.spending.signed(kits, &plan);
    assert_eq!(entries.len(), 4);
    assert_accepted(&tx, &entries);

    // The recovery policy's witness holds no secret and nothing about
    // the transaction: it is the same bytes for every payment, and anybody
    // can write it.
    assert_eq!(
        tx.inputs[AT_CONTROLLER].signature_script,
        Recoverable::unlock_spend(&kits.rec, &controller.state).unwrap()
    );

    // It comes back with the same script and the same value.
    assert_eq!(tx.outputs[AT_CONTROLLER].script_public_key, controller.coin.utxo.script_public_key);
    assert_eq!(tx.outputs[AT_CONTROLLER].value, controller.coin.utxo.amount);
    let (account, _) = plan.successors(&tx).unwrap();
    controller
        .successor(&controller.state, &tx, AT_CONTROLLER)
        .unwrap()
        .check_named_by(&kits.rec, &account)
        .unwrap();

    // The work is in the controller that signs.
    let units: Vec<u64> =
        (0..entries.len()).map(|index| run(&tx, &entries, index).unwrap()).collect();
    assert!(units[AT_SIGNER] > 50 * units[AT_CONTROLLER], "{units:?}");
}

#[test]
fn without_the_controller_that_signs_the_account_is_not_spent() {
    // The account, its recovery policy and a coin, and nobody who signs.
    // Anybody can build this.
    let scene = pair(0x11);
    let kit = &scene.kits.rec;
    let inputs = [
        Extra::account(&scene.account, scene.account.account.controller),
        Extra::spending(kit, &scene.controller),
        Extra::address(kit, scene.account.id, scene.coin.clone()),
    ];
    let outputs = [
        account_output(&scene.account, &scene.account.account),
        recoverable_output(kit, &scene.controller, &scene.controller.state, AT_CONTROLLER),
        pay(10 * KAS - FEE),
    ];
    let (tx, entries) = raw(&inputs, &outputs);
    // The account sees its controller, and the coin sees its account.
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn another_key_chain_does_not_open_the_spend_path() {
    // A stranger opens a controller of the same signing script with a
    // chain of their own, and signs a transaction that pays the account's
    // coin to themselves. Their signature is good for their own controller.
    // The account's recovery policy does not name it.
    //
    // The signing library refuses to sign it: the policy says which
    // controller it asks for, and that one is not in the spend. A policy
    // that does not say so is refused by its own script, and the library
    // runs every script when it assembles, so it does not hand out this
    // transaction either.
    let scene = pair(0x12);
    let kits = &scene.kits;
    let stranger = Keys::open(kits, 0xa0);
    let plan = scene.paying(&stranger, vec![agreeing(kits, &scene.controller)]);
    assert_eq!(
        plan.check(&kits.ots).unwrap_err().to_string(),
        "the policy at input 1 asks for a controller this spend does not hold"
    );
    let silent =
        Spend { path: vec![Policy { asks_for: None, ..plan.path[0].clone() }], ..plan.clone() };
    silent.check(&kits.ots).unwrap();
    assert!(silent.assemble(&kits.ots, &stranger.signature(kits, &silent)).is_err());
    let (tx, entries) = stranger.signed_unrun(kits, &plan);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn the_key_chain_that_spends_cannot_move_the_account() {
    // The owner's own key signs a transaction in which the account comes
    // back naming another controller. The account's script allows that:
    // its controller decides. The signature covers it. The recovery
    // policy's spend path refuses it. The signing library refuses to
    // sign it first: the spend policy says that it holds the input before
    // it, and the library sees that the account there does not come back
    // with its script. The recovery policy says nothing of the kind.
    let scene = pair(0x13);
    let kits = &scene.kits;
    let elsewhere =
        recoverable(kits, 0xb1, scene.spending.id(), Recovery::Controller(scene.rescue.id()));
    let plan = Spend { next_controller: Some(elsewhere.id), ..scene.payment() };
    assert!(plan.path[0].holds_input_before);
    assert!(!repaired(kits, &scene.controller, &scene.controller.state).holds_input_before);
    let refusal = plan.message(&kits.ots).unwrap_err().to_string();
    assert_eq!(
        refusal,
        "the policy at input 1 holds the input before it, and that input does not come back with its script"
    );
    let (tx, entries) = scene.spending.signed_unrun(kits, &plan);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn the_key_chain_that_spends_cannot_change_the_two_names_or_take_the_controllers_value() {
    let scene = pair(0x14);
    let kits = &scene.kits;
    let controller = &scene.controller;
    let other = Keys::open(kits, 0xb2);
    let unnamed = Keys::open(kits, 0xb4).id();
    let honest = scene.payment();
    let (tx, entries) = scene.spending.signed(kits, &honest);
    assert_accepted(&tx, &entries);

    // Another spend controller, another recovery controller, or both:
    // the key would name its own successor, or choose who may repair the
    // account. Or no controller at all where the successor stands: an
    // ordinary script, or the account's receive address. The policy is the
    // spend path's witness with another script for its successor.
    let renamed = |names: RecoverableState| Recoverable::script(&kits.rec, &names).unwrap();
    for script in [
        renamed(RecoverableState { spend: other.id(), ..controller.state }),
        renamed(RecoverableState { recovery: Recovery::Controller(unnamed), ..controller.state }),
        renamed(RecoverableState { spend: other.id(), recovery: Recovery::Controller(unnamed) }),
        ordinary_script(),
        kits.rec.address(scene.account.id).unwrap().script_public_key(),
    ] {
        let policy = Policy { script, ..agreeing(kits, controller) };
        let plan = scene.paying(&scene.spending, vec![policy]);
        let (tx, entries) = scene.spending.signed_unrun(kits, &plan);
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }

    // Nor does a payment take anything out of the controller's own
    // value, or put anything into it.
    for taken in [true, false] {
        let (mut tx, entries) = scene.spending.signed_unrun(kits, &honest);
        let (from, to) = if taken {
            (AT_CONTROLLER, honest.first_free())
        } else {
            (honest.first_free(), AT_CONTROLLER)
        };
        tx.outputs[from].value -= KAS;
        tx.outputs[to].value += KAS;
        scene.spending.sign_exactly(kits, &mut tx, &entries, AT_SIGNER, AT_ACCOUNT);
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn a_payment_passes_in_every_order_of_its_outputs_and_the_controller_stays_one_output() {
    // A payment to a payee with change: five outputs. The signing library
    // builds it in each of their 120 orders, the owner's key signs each,
    // and every input passes: each successor is the output bound to its
    // input, wherever it stands. The library finds each successor there. A
    // signature does not stand in for the rules of the other scripts: the
    // recovery policy comes back as one output, and a transaction that
    // gives it a second output or none is refused by it, although the key
    // signs it exactly.
    let scene = pair(0x16);
    let kits = &scene.kits;
    let honest = scene.spending.plan(
        &scene.account,
        vec![agreeing(kits, &scene.controller)],
        vec![scene.coin.clone()],
        vec![paid_out(4 * KAS), to_the_account(kits, &scene.account, 6 * KAS - FEE)],
    );
    let (payee, id) = (honest.first_free(), scene.controller.id);
    let policy = &honest.path[0];
    let mut passed = 0;
    for order in orders(honest.output_count()) {
        let plan = honest.clone().output_order(order.clone());
        let (tx, entries) = scene.spending.signed(kits, &plan);
        assert_eq!((entries.len(), tx.outputs.len()), (4, 5));
        assert_accepted(&tx, &entries);
        let at = |builder: usize| order.iter().position(|place| *place == builder).unwrap() as u32;
        let (account, signer) = plan.successors(&tx).unwrap();
        assert_eq!(account.coin.outpoint.index, at(AT_ACCOUNT));
        assert_eq!(signer.coin.outpoint.index, at(AT_SIGNER));
        assert_eq!(policy.successor(&tx, AT_CONTROLLER).unwrap().outpoint.index, at(AT_CONTROLLER));
        assert_eq!(plan.output_index(payee).unwrap() as u32, at(payee));
        passed += 1;
    }
    assert_eq!(passed, 120);

    type Change = Box<dyn Fn(&mut Transaction)>;
    let cases: [(&str, Change); 2] = [
        (
            "the payee's output is a second output of the controller's lineage",
            Box::new(move |tx| {
                tx.outputs[payee].covenant = Some(CovenantBinding::new(AT_CONTROLLER as u16, id))
            }),
        ),
        (
            "the controller's successor leaves its lineage",
            Box::new(|tx| tx.outputs[AT_CONTROLLER].covenant = None),
        ),
    ];
    for (what, change) in cases {
        let (mut tx, entries) = scene.spending.signed_unrun(kits, &honest);
        change(&mut tx);
        scene.spending.sign_exactly(kits, &mut tx, &entries, AT_SIGNER, AT_ACCOUNT);
        println!("{what}: refused by the controller");
        assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_key_chain_that_spends_does_not_open_the_recovery_path() {
    // The owner's key signs a transaction that is complete and exact, in
    // which the recovery policy takes its recovery path and comes back
    // with another name for spending. That path asks for the output named
    // for recovery, and the controller of the spending chain is not it.
    let scene = pair(0x15);
    let kits = &scene.kits;
    let other = Keys::open(kits, 0xb5);
    let next = RecoverableState { spend: other.id(), ..scene.controller.state };
    let plan = scene.paying(&scene.spending, vec![repaired(kits, &scene.controller, &next)]);
    let (tx, entries) = scene.spending.signed_unrun(kits, &plan);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain() {
    // Two accounts, each behind a recovery policy of its own, and both
    // controllers name one key chain for spending. Nothing in a script
    // forbids it: a controller names whatever its opener chose.
    let scene = pair(0x71);
    let kits = &scene.kits;
    let second_controller =
        recoverable(kits, 0x72, scene.spending.id(), Recovery::Controller(scene.rescue.id()));
    let second = open_account_naming(&kits.rec, 0x72, second_controller.id);
    assert_eq!(second_controller.state, scene.controller.state);
    assert_ne!(second_controller.id, scene.controller.id);
    assert_ne!(second.id, scene.account.id);

    // The owner signs a payment out of the first.
    let plan = scene.payment();
    let signature = scene.spending.signature(kits, &plan);
    let (tx, entries) = scene.spending.built_with(kits, &plan, &signature);
    assert_accepted(&tx, &entries);

    // Before it confirms, somebody presents the same witness beside the
    // second pair: the same output of the key chain's controller, the
    // same guard, the same payee and amount, and a deposit of the second
    // account of the same size.
    let other = scene.spending.plan(
        &second,
        vec![agreeing(kits, &second_controller)],
        vec![deposit(&kits.rec, second.id, 0x74, 10 * KAS)],
        vec![paid_out(10 * KAS - FEE)],
    );
    // The message names the account. Its words before the signing hash
    // are otherwise the same. The hash differs too: it covers the
    // outpoints of the account and of its recovery policy, and the
    // outpoint of the key chain's controller is the only one the two
    // transactions share.
    let message = |plan: &Spend| plan.message(&kits.ots).unwrap().bytes().unwrap();
    let (signed, presented) = (message(&plan), message(&other));
    assert_eq!(presented[..32], signed[..32]);
    assert_ne!(presented[32..64], signed[32..64]);
    assert_eq!(presented[64..128], signed[64..128]);
    assert_ne!(presented[128..], signed[128..]);
    let inputs = |plan: &Spend| {
        plan.unsigned(&kits.ots)
            .unwrap()
            .inputs
            .iter()
            .map(|input| input.previous_outpoint)
            .collect::<Vec<_>>()
    };
    let (first_inputs, second_inputs) = (inputs(&plan), inputs(&other));
    assert_ne!(second_inputs[AT_ACCOUNT], first_inputs[AT_ACCOUNT]);
    assert_ne!(second_inputs[AT_CONTROLLER], first_inputs[AT_CONTROLLER]);
    assert_eq!(second_inputs[AT_SIGNER], first_inputs[AT_SIGNER]);

    // The second account sees the controller it names, and that
    // controller sees the key chain's controller it names. The key
    // chain's controller does not see what it signed.
    let (tx, entries) = scene.spending.built_with(kits, &other, &signature);
    assert_refused_by(&tx, &entries, &[AT_SIGNER]);
    // The owner could sign it. The layout itself is fine.
    let (tx, entries) = scene.spending.signed(kits, &other);
    assert_accepted(&tx, &entries);
}

#[test]
fn the_two_libraries_meet_over_the_same_scripts() {
    // Each library takes a kit of its own, and the two kits are built
    // over the same apps. Neither library knows the other's scripts, so
    // what the two share has to be the same bytes through either kit.
    let kits = kits();
    let id = kaspa_consensus_core::Hash::from_bytes([0x5a; 32]);
    assert_eq!(kits.rec.account(id).unwrap(), kits.ots.account(id).unwrap());
    assert_eq!(
        kits.rec.address(id).unwrap().script_public_key(),
        kits.ots.address(id).unwrap().script_public_key()
    );

    // The recovery policy's script does not change with what stands in
    // its slots: it is the same without the signing scheme in the kit, and
    // the same beside a signing script compiled from an edited copy, which
    // is another script and so another sigscheme.
    let names = RecoverableState {
        spend: id,
        recovery: Recovery::Controller(kaspa_consensus_core::Hash::from_bytes([0xa5; 32])),
    };
    let script = Recoverable::script(&kits.rec, &names).unwrap();
    assert_eq!(Recoverable::script(&kit(), &names).unwrap(), script);
    let wider = kaa_sigscheme_ots::Scripts::compile_edited(
        tempfile::tempdir().unwrap().path(),
        |_, source| Ok(source.replace(" + previous + m);", " + previous + m + m);")),
    )
    .unwrap();
    assert_ne!(wider.script_bytes().unwrap(), ots_scripts().script_bytes().unwrap());
    assert_eq!(
        Recoverable::script(&scripts().kit(&wider.apps()).unwrap(), &names).unwrap(),
        script
    );

    // The signing scheme's app is another app than this crate's.
    let own: Vec<String> = scripts().apps().iter().map(|artifact| artifact.app.clone()).collect();
    assert!(!own.contains(&ots_scripts().apps()[0].app), "{own:?}");
}

// ---------------------------------------------------------------------------
// The recovery path
// ---------------------------------------------------------------------------

#[test]
fn a_second_key_chain_named_for_recovery_repairs_a_stopped_account() {
    // The first chain has stopped: say its journal is lost. The second
    // chain signs a transaction in which the controller takes its
    // recovery path and comes back naming a fresh key chain for spending.
    // The account, its ID and its address stay.
    let scene = pair(0x61);
    let kits = &scene.kits;
    let fresh = Keys::open(kits, 0x81);
    let next =
        RecoverableState { spend: fresh.id(), recovery: Recovery::Controller(scene.rescue.id()) };
    let repair = scene.keeping(&scene.rescue, vec![repaired(kits, &scene.controller, &next)]);
    let (tx, entries) = scene.rescue.signed(kits, &repair);
    assert_accepted(&tx, &entries);

    // The fresh chain pays from the same account.
    let (account, _) = repair.successors(&tx).unwrap();
    let controller = scene.controller.successor(&next, &tx, AT_CONTROLLER).unwrap();
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    assert_eq!(account.id, scene.account.id);
    let payment = fresh.plan(
        &account,
        vec![agreeing(kits, &controller)],
        vec![change.clone()],
        vec![paid_out(10 * KAS - 2 * FEE)],
    );
    let (paid, entries) = fresh.signed(kits, &payment);
    assert_accepted(&paid, &entries);

    // The chain that was replaced opens nothing afterwards. Its own
    // script still accepts its key. The recovery policy does not name it.
    let stale = scene.spending.plan(
        &account,
        vec![agreeing(kits, &controller)],
        vec![change],
        vec![paid_out(10 * KAS - 2 * FEE)],
    );
    let (tx, entries) = scene.spending.signed_unrun(kits, &stale);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn the_key_chain_named_for_recovery_is_a_master_key() {
    // The recovery path does not look at the rest of the transaction, so
    // the chain named for recovery can do more than repair. Here it
    // leaves both names as they are and pays the coin at the account's
    // address to an ordinary address. Whoever holds it holds the account.
    let scene = pair(0x63);
    let kits = &scene.kits;
    let names = scene.controller.state;
    let taking = scene.paying(&scene.rescue, vec![repaired(kits, &scene.controller, &names)]);
    let (tx, entries) = scene.rescue.signed(kits, &taking);
    assert_accepted(&tx, &entries);

    // It also moves the account to a controller of its choosing: the
    // recovery path leaves output 0 open, and the signature covers it.
    let own = Keys::open(kits, 0xc3);
    let moving = Spend {
        next_controller: Some(own.id()),
        ..scene.keeping(&scene.rescue, vec![repaired(kits, &scene.controller, &names)])
    };
    let (tx, entries) = scene.rescue.signed(kits, &moving);
    assert_accepted(&tx, &entries);
    let (moved, _) = moving.successors(&tx).unwrap();
    own.signer.check_named_by(&kits.ots, &moved).unwrap();

    // It does not open the spend path: the controller asks there for the
    // output it names for spending, and that is the other chain's.
    let (tx, entries) = scene
        .rescue
        .signed_unrun(kits, &scene.paying(&scene.rescue, vec![agreeing(kits, &scene.controller)]));
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);
}

#[test]
fn a_payment_signed_before_a_repair_is_void_after_it() {
    // A payment and a repair both spend the account's output and the
    // recovery policy's. One of them confirms. A payment signed before a
    // repair names outputs that are gone after it. Each passes the script
    // engine by itself: that an output is spent once is the rule of the
    // UTXO set, which no script run shows.
    let scene = pair(0x67);
    let kits = &scene.kits;
    let (paid, entries) = scene.spending.signed(kits, &scene.payment());
    assert_accepted(&paid, &entries);

    let fresh = Keys::open(kits, 0x87);
    let next =
        RecoverableState { spend: fresh.id(), recovery: Recovery::Controller(scene.rescue.id()) };
    let repair = scene.keeping(&scene.rescue, vec![repaired(kits, &scene.controller, &next)]);
    let (repaired, entries) = scene.rescue.signed(kits, &repair);
    assert_accepted(&repaired, &entries);

    for index in [AT_ACCOUNT, AT_CONTROLLER] {
        assert_eq!(paid.inputs[index].previous_outpoint, repaired.inputs[index].previous_outpoint);
    }
    assert_eq!(paid.inputs[AT_CONTROLLER].previous_outpoint, scene.controller.coin.outpoint);
}

// ---------------------------------------------------------------------------
// Composing the other way round
// ---------------------------------------------------------------------------

#[test]
fn an_account_that_names_a_key_chain_directly_moves_behind_a_recovery_policy() {
    // An account can name the controller of a key chain itself. Then two
    // scripts run beside a coin, the key chain decides everything, and a
    // stopped chain is the end of the account. Such an account gets a
    // recovery path later without a new address: a recovery policy is
    // opened that names the same key chain for spending and a second one
    // for recovery, and the key chain signs the account over to it.
    let kits = kits();
    let (daily, rescue) = (Keys::open(&kits, 0x30), Keys::open(&kits, 0x38));
    let account = open_account_naming(&kits.rec, 0x30, daily.id());
    let coin = deposit(&kits.rec, account.id, 0x30, 10 * KAS);
    let controller = recoverable(&kits, 0x30, daily.id(), Recovery::Controller(rescue.id()));

    // No path: the account names the controller that signs.
    let back = vec![to_the_account(&kits, &account, 10 * KAS - FEE)];
    let moving = Spend {
        next_controller: Some(controller.id),
        ..daily.plan(&account, vec![], vec![coin], back)
    };
    let (tx, entries) = daily.signed(&kits, &moving);
    assert_eq!(entries.len(), 3);
    assert_accepted(&tx, &entries);
    let change = Coin::from_output(&tx, moving.first_free() as u32).unwrap();
    let (moved, _) = moving.successors(&tx).unwrap();
    assert_eq!(moved.id, account.id);
    controller.check_named_by(&kits.rec, &moved).unwrap();
    let daily = daily.after(&moving, &tx);

    // The key chain does not open the account by itself afterwards.
    let direct =
        daily.plan(&moved, vec![], vec![change.clone()], vec![paid_out(10 * KAS - 2 * FEE)]);
    assert_eq!(
        direct.message(&kits.ots).unwrap_err().to_string(),
        "the account does not name this controller"
    );

    // Behind the controller it pays as before, and it cannot move the
    // account back out.
    let path = || vec![agreeing(&kits, &controller)];
    let payment =
        daily.plan(&moved, path(), vec![change.clone()], vec![paid_out(10 * KAS - 2 * FEE)]);
    let (paid, entries) = daily.signed(&kits, &payment);
    assert_eq!(entries.len(), 4);
    assert_accepted(&paid, &entries);
    let leaving = Spend { next_controller: Some(daily.id()), ..payment.clone() };
    let (tx, entries) = daily.signed_unrun(&kits, &leaving);
    assert_refused_by(&tx, &entries, &[AT_CONTROLLER]);

    // And the second chain repairs it from now on.
    let fresh = Keys::open(&kits, 0x3c);
    let next = RecoverableState { spend: fresh.id(), recovery: Recovery::Controller(rescue.id()) };
    let repair = rescue.plan(
        &moved,
        vec![repaired(&kits, &controller, &next)],
        vec![change],
        vec![to_the_account(&kits, &moved, 10 * KAS - 2 * FEE)],
    );
    let (tx, entries) = rescue.signed(&kits, &repair);
    assert_accepted(&tx, &entries);
}

// ---------------------------------------------------------------------------
// What the two libraries check
// ---------------------------------------------------------------------------

#[test]
fn a_policy_is_made_only_of_a_controller_that_is_what_it_says() {
    // The signing library takes a policy as it is given, and reads only
    // what the policy says of itself. So this crate's library makes a
    // policy only of a controller that is the live output it claims to be,
    // and no repair whose names could not open its paths for their
    // controllers alone.
    fn refusal<T, E: std::fmt::Display>(result: Result<T, E>) -> String {
        match result {
            Ok(_) => panic!("not refused"),
            Err(error) => error.to_string(),
        }
    }
    let scene = pair(0x18);
    let kits = &scene.kits;
    let controller = &scene.controller;
    let other = Keys::open(kits, 0xb8);
    let twin =
        recoverable(kits, 0xb9, scene.spending.id(), Recovery::Controller(scene.rescue.id()));

    // Another ID than its output carries, and other names than its
    // script holds.
    let misnamed = Recoverable { id: twin.id, ..controller.clone() };
    let misstated = Recoverable {
        state: RecoverableState { spend: other.id(), ..controller.state },
        ..controller.clone()
    };
    for (wrong, why) in [
        (misnamed, "recovery policy UTXO does not carry the stated covenant ID"),
        (misstated, "recovery policy UTXO does not hold its script with the stated state"),
    ] {
        assert_eq!(refusal(wrong.spend_policy(&kits.rec)), why);
        assert_eq!(refusal(wrong.recovery_policy(&kits.rec, &controller.state)), why);
    }

    // The script would accept the controller's own ID as a name, and
    // that path would then be open to anybody.
    for next in [
        RecoverableState { spend: controller.id, ..controller.state },
        RecoverableState { recovery: Recovery::Controller(controller.id), ..controller.state },
    ] {
        assert_eq!(
            refusal(controller.recovery_policy(&kits.rec, &next)),
            "a recovery policy does not name itself"
        );
    }

    // Nor a repair whose names could not be two controllers: zero for
    // spending, which no output carries, zero as a recovery controller,
    // or one output as both. Zero and one output for both have names of
    // their own in the recovery slot, `Recovery::Never` and
    // `Recovery::NotYet`.
    let zero = kaspa_consensus_core::Hash::default();
    let spend_zero = RecoverableState { spend: zero, ..controller.state };
    assert_eq!(
        refusal(controller.recovery_policy(&kits.rec, &spend_zero)),
        "the spend controller of a recovery policy has a nonzero covenant ID"
    );
    let recovery_zero =
        RecoverableState { recovery: Recovery::Controller(zero), ..controller.state };
    assert_eq!(
        refusal(controller.recovery_policy(&kits.rec, &recovery_zero)),
        "a recovery controller has a nonzero covenant ID: Recovery::Never names none"
    );
    let one_for_both =
        RecoverableState { spend: other.id(), recovery: Recovery::Controller(other.id()) };
    assert_eq!(
        refusal(controller.recovery_policy(&kits.rec, &one_for_both)),
        "the spend controller and the recovery controller are two outputs: Recovery::NotYet leaves recovery to the spend controller"
    );

    // What it is, it hands out.
    agreeing(kits, controller);
    repaired(kits, controller, &RecoverableState { spend: other.id(), ..controller.state });
}

#[test]
fn a_repair_that_names_an_account_of_the_spend_is_refused() {
    // Shows: `recovery_policy` makes a policy that installs the account's
    // ID, as it does not know which account the controller serves. The
    // spend knows, and the signing library refuses to sign a policy that
    // comes back naming an account of the spend: a path that names the
    // account asks for nothing but the account, which every payment holds.
    // Signed by hand past the library, every input passes
    // (`a_recovery_that_installs_the_accounts_id_opens_the_account_to_anybody`
    // in paths.rs shows what follows).
    let scene = pair(0x1a);
    let kits = &scene.kits;
    let named = RecoverableState { spend: scene.account.id, ..scene.controller.state };
    let plan = scene.keeping(&scene.rescue, vec![repaired(kits, &scene.controller, &named)]);
    let refusal = plan.message(&kits.ots).unwrap_err().to_string();
    assert_eq!(refusal, "the policy at input 1 comes back naming an account of the spend");
    let (tx, entries) = scene.rescue.signed_unrun(kits, &plan);
    assert_accepted(&tx, &entries);
}

#[test]
fn a_way_that_goes_round_in_a_circle_is_refused() {
    // Shows: the signing library follows each policy to the controller it
    // says it asks for. Two policies that say they ask for each other lead
    // no account to the signing controller, and the library says so. No
    // recovery policy hands out such policies; a caller who writes them
    // does.
    let scene = pair(0x1b);
    let kits = &scene.kits;
    let twin =
        recoverable(kits, 0xbb, scene.spending.id(), Recovery::Controller(scene.rescue.id()));
    let path = vec![
        Policy { asks_for: Some(twin.id), ..agreeing(kits, &scene.controller) },
        Policy { asks_for: Some(scene.controller.id), ..agreeing(kits, &twin) },
    ];
    let refusal = scene.paying(&scene.spending, path).message(&kits.ots).unwrap_err().to_string();
    assert_eq!(refusal, "the way from an account to the signing controller goes round in a circle");
}

// ---------------------------------------------------------------------------
// The signing journal
// ---------------------------------------------------------------------------

/// A journal for a chain of four keys with a public test master, and the
/// controller that holds its head.
fn journal(kits: &Kits, directory: &std::path::Path, tag: u8) -> (Wallet, kaa_sigscheme_ots::Ots) {
    let wallet =
        Wallet::create_with_master(&directory.join(format!("{tag:02x}.journal")), 4, [tag; 32])
            .unwrap();
    let signer = open_signer(kits, tag, wallet.head());
    (wallet, signer)
}

#[test]
fn the_journal_runs_the_whole_path_before_it_binds_a_key() {
    // A one-time key is gone once it has signed. The signing library
    // reads what a policy says it asks for, and refuses a policy that asks
    // for a controller the spend does not hold. What a policy does not say,
    // the library cannot read, so its journal signs in memory, runs every
    // input of the assembled transaction and binds the key only if all of
    // them pass. A path that does not lead to the journal's controller
    // costs no key.
    let kits = kits();
    let directory = tempfile::tempdir().unwrap();
    let (mut wallet, signer) = journal(&kits, directory.path(), 0x50);
    let rescue = Keys::open(&kits, 0x58);
    let controller = recoverable(&kits, 0x50, signer.id, Recovery::Controller(rescue.id()));
    let account = open_account_naming(&kits.rec, 0x50, controller.id);
    let coin = deposit(&kits.rec, account.id, 0x50, 10 * KAS);
    let previous = wallet.previous(wallet.head(), None).unwrap();
    let plan = |path: Vec<Policy>| Spend {
        account: account.clone(),
        path,
        repair: false,
        signer: signer.clone(),
        next_controller: None,
        close: false,
        next: OtsState { guard: previous },
        coins: vec![coin.clone()],
        outputs: vec![paid_out(10 * KAS - FEE)],
        transfers: vec![],
        lock_time: 0,
        beside: vec![],
        output_order: vec![],
    };
    let free = |wallet: &mut Wallet| !wallet.status(None).unwrap().bound;
    let refusal = |wallet: &mut Wallet, spend: &Spend| match wallet.authorize(&kits.ots, spend) {
        Ok(_) => panic!("not refused"),
        Err(error) => error.to_string(),
    };

    // What the library can see, it refuses with a reason: no path, a
    // path that starts with a controller the account does not name, and a
    // spend path that would move the account. The policy says that it holds
    // the input before it, where the account stands.
    let elsewhere = recoverable(&kits, 0x51, signer.id, Recovery::Controller(rescue.id()));
    assert_eq!(refusal(&mut wallet, &plan(vec![])), "the account does not name this controller");
    assert_eq!(
        refusal(&mut wallet, &plan(vec![agreeing(&kits, &elsewhere)])),
        "the account does not name the first controller of the path"
    );
    let moving =
        Spend { next_controller: Some(elsewhere.id), ..plan(vec![agreeing(&kits, &controller)]) };
    assert_eq!(
        refusal(&mut wallet, &moving),
        "the policy at input 1 holds the input before it, and that input does not come back with its script"
    );
    assert!(free(&mut wallet));

    // The recovery path, which is not this chain's to take: the policy says
    // that it asks for the rescue chain.
    let asks_elsewhere = "the policy at input 1 asks for a controller this spend does not hold";
    let next = RecoverableState { spend: rescue.id(), recovery: Recovery::Controller(signer.id) };
    let not_its_own = Spend { repair: true, ..plan(vec![repaired(&kits, &controller, &next)]) };
    assert_eq!(refusal(&mut wallet, &not_its_own), asks_elsewhere);
    assert!(free(&mut wallet));

    // A second account stands behind a controller that names another
    // chain for spending, and this journal is asked to sign for it. The
    // policy says what it asks for, and the library refuses.
    let foreign = recoverable(&kits, 0x52, rescue.id(), Recovery::Controller(signer.id));
    let theirs = open_account_naming(&kits.rec, 0x52, foreign.id);
    let taking = Spend {
        account: theirs.clone(),
        coins: vec![deposit(&kits.rec, theirs.id, 0x52, 10 * KAS)],
        ..plan(vec![agreeing(&kits, &foreign)])
    };
    assert_eq!(refusal(&mut wallet, &taking), asks_elsewhere);
    assert!(free(&mut wallet));

    // What only a script can see, the scripts refuse before the key is
    // bound: the same policies, handed over without saying what they ask
    // for. The library has no objection; the policies refuse, and the key
    // stays free.
    for spend in [&not_its_own, &taking] {
        let silent = Spend {
            path: vec![Policy { asks_for: None, ..spend.path[0].clone() }],
            ..spend.clone()
        };
        silent.check(&kits.ots).unwrap();
        refusal(&mut wallet, &silent);
        assert!(free(&mut wallet));
    }

    // The honest payment binds the key and comes back executed.
    let honest = plan(vec![agreeing(&kits, &controller)]);
    let authorized = wallet.authorize(&kits.ots, &honest).unwrap();
    assert_accepted(&authorized.transaction, &honest.entries());
    assert!(!free(&mut wallet));
}

#[test]
fn a_payment_repairs_nothing_on_the_side() {
    // A policy's script passes wherever the output it names is among the
    // inputs, whether or not the account leads to it. Here one key chain
    // is named for spending by the first account's controller, and for
    // recovery by the controller of a second account. A plan pays from
    // the first account, and carries the second account's controller as
    // a further policy on its recovery path, coming back naming a
    // stranger's chain. Every script of that transaction passes: the key
    // chain is that controller's recovery controller.
    //
    // The signing library reads that a policy comes back changed, and signs
    // for one only when the spend says that it is a repair. It reads what
    // each policy says it asks for, and signs only when every policy is on
    // the way from an account of the spend to the signing controller. So
    // a journal that is asked for a payment changes no controller but its
    // own, and one asked for a repair moves no account the caller did not
    // name.
    let kits = kits();
    let directory = tempfile::tempdir().unwrap();
    let (mut wallet, daily) = journal(&kits, directory.path(), 0x54);
    let (rescue, other, stranger) =
        (Keys::open(&kits, 0x56), Keys::open(&kits, 0x5a), Keys::open(&kits, 0x5c));
    let first = recoverable(&kits, 0x54, daily.id, Recovery::Controller(rescue.id()));
    let account = open_account_naming(&kits.rec, 0x54, first.id);
    let coin = deposit(&kits.rec, account.id, 0x54, 10 * KAS);
    let second = recoverable(&kits, 0x55, other.id(), Recovery::Controller(daily.id));
    let theirs = open_account_naming(&kits.rec, 0x55, second.id);
    let taken = RecoverableState { spend: stranger.id(), recovery: Recovery::Controller(daily.id) };

    let plan = Spend {
        account: account.clone(),
        path: vec![agreeing(&kits, &first), repaired(&kits, &second, &taken)],
        repair: false,
        signer: daily.clone(),
        next_controller: None,
        close: false,
        next: OtsState { guard: wallet.previous(wallet.head(), None).unwrap() },
        coins: vec![coin],
        outputs: vec![paid_out(10 * KAS - FEE)],
        transfers: vec![],
        lock_time: 0,
        beside: vec![],
        output_order: vec![],
    };
    assert_eq!(
        wallet.authorize(&kits.ots, &plan).map(|_| ()).unwrap_err().to_string(),
        "a policy comes back changed, and the spend does not say it is a repair"
    );
    assert!(!wallet.status(None).unwrap().bound);

    // Said to be a repair, the library still refuses: the second
    // controller is on no way from an account of the spend to the
    // journal's controller.
    let said = Spend { repair: true, ..plan };
    assert_eq!(
        wallet.authorize(&kits.ots, &said).map(|_| ()).unwrap_err().to_string(),
        "the policy at input 2 is on no account's way to the signing controller"
    );
    assert!(!wallet.status(None).unwrap().bound);

    // With the second account named as well, it stands right before its
    // controller, the plan is signed and every input passes. The second
    // account now stands behind the stranger's chain. That is what a
    // chain named for recovery can do: it is a master key for every
    // controller that names it, and whoever lets it sign a repair has to
    // read which policies change.
    let named = Spend { beside: vec![Beside::new(theirs.clone())], ..said };
    assert_eq!(
        (named.beside_indexes(), named.policy_indexes(), named.signer_index()),
        (vec![2], vec![1, 3], 4)
    );
    let authorized = wallet.authorize(&kits.ots, &named).unwrap();
    assert_accepted(&authorized.transaction, &named.entries());
    assert!(wallet.status(None).unwrap().bound);
    let second = second.successor(&taken, &authorized.transaction, 3).unwrap();
    second
        .check_named_by(&kits.rec, &named.beside_successors(&authorized.transaction).unwrap()[0])
        .unwrap();
    assert_eq!(second.state.spend, stranger.id());
}

#[test]
fn the_journal_assembles_a_repair_like_a_payment() {
    // A repair is the same assembly with the controller on its recovery
    // path. So the journal of the chain that is named for recovery runs
    // the repair before it binds a key, and checks its mass and the
    // default relay fee floor, as it does for a payment.
    let kits = kits();
    let directory = tempfile::tempdir().unwrap();
    let (mut wallet, rescue) = journal(&kits, directory.path(), 0x70);
    let stopped = Keys::open(&kits, 0x78);
    let controller = recoverable(&kits, 0x70, stopped.id(), Recovery::Controller(rescue.id));
    let account = open_account_naming(&kits.rec, 0x70, controller.id);
    let coin = deposit(&kits.rec, account.id, 0x70, 10 * KAS);
    let fresh = Keys::open(&kits, 0x7c);
    let next = RecoverableState { spend: fresh.id(), recovery: Recovery::Controller(rescue.id) };
    let repair = Spend {
        account: account.clone(),
        path: vec![repaired(&kits, &controller, &next)],
        repair: true,
        signer: rescue.clone(),
        next_controller: None,
        close: false,
        next: OtsState { guard: wallet.previous(wallet.head(), None).unwrap() },
        coins: vec![coin],
        outputs: vec![to_the_account(&kits, &account, 10 * KAS - FEE)],
        transfers: vec![],
        lock_time: 0,
        beside: vec![],
        output_order: vec![],
    };
    // The spend has to say that it is a repair. Asked for the same
    // transaction as a payment, the journal refuses and binds no key.
    let unsaid = Spend { repair: false, ..repair.clone() };
    assert_eq!(
        wallet.authorize(&kits.ots, &unsaid).map(|_| ()).unwrap_err().to_string(),
        "a policy comes back changed, and the spend does not say it is a repair"
    );
    assert!(!wallet.status(None).unwrap().bound);

    let authorized = wallet.authorize(&kits.ots, &repair).unwrap();
    assert_accepted(&authorized.transaction, &repair.entries());
    assert!(wallet.status(None).unwrap().bound);
    let repaired = controller.successor(&next, &authorized.transaction, AT_CONTROLLER).unwrap();
    repaired.check(&kits.rec).unwrap();
    assert_eq!(repaired.state.spend, fresh.id());
}
