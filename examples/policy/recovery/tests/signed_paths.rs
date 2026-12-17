//! The two paths with a real signature scheme in the slots.
//!
//! The other tests of this crate name a fixture that checks nothing wherever a recovery policy
//! takes a spend controller or a recovery controller, so that every refusal there is the recovery
//! policy's own. Here the slots hold sigschemes that check a signature: one-time-signature
//! sigschemes of kaa-examples-sigscheme-ots, each with a key chain of its own. So these tests show
//! what the two scripts enforce together.
//!
//! Neither library knows the other. The recovery policy hands itself out as a `Policy`, on its
//! spend path or on its recovery path, and the signing library lays the policies between the
//! account and the controller that signs. A payment, a repair and a move of the account are the
//! same assembly with other policies.
//!
//! - A payment runs three scripts beside the coin, and one of them checks a signature.
//! - Only the key chain that is named opens a path, however good another one's signature is.
//! - The key chain that spends cannot move the account, cannot change the two names, cannot give
//!   the controller a second output or none and does not open the recovery path, although its
//!   signature covers each of those transactions exactly. It may put the outputs of a payment in
//!   any order, and it decides what the controller holds.
//! - A signature for one account is not good for another whose controller names the same key chain.
//! - The key chain that is named for recovery repairs the account. It is also a master key: it can
//!   pay out what the account holds and move the account.
//! - An account that named a key chain directly moves behind a recovery policy by one signature of
//!   that chain.
//! - This library makes a policy only of a controller that is what it says, and the signing journal
//!   runs the whole path before it binds a key. It signs for no policy that is asked about a change
//!   and answers none, and for no policy the account does not lead to.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node. Every key is a public test value.

mod common;
mod keys;

use common::*;
use kaa_core_account::{Account, AccountOperation::Keep, Address};
use kaa_devkit_argent::{Controller, Kit, LiveExt, Spend};
use kaa_devkit_wallet::{AccountExt, AddressExt, Coin, Live, P2sh, Policy};
use kaa_examples_policy_recovery::{Recoverable, RecoverableExt, Recovery};
use kaa_examples_sigscheme_ots::{Ots, Wallet};
use kaspa_consensus_core::tx::{CovenantBinding, ScriptPublicKey, Transaction};
use keys::{Plan, *};

/// An account whose controller names one key chain to spend and a second key chain to recover. It
/// holds one coin of 10 KAS.
struct Pair {
    kit: Kit<'static>,
    spending: Keys,
    rescue: Keys,
    controller: Live<Recoverable>,
    account: Live<Account>,
    coin: Coin,
}

fn pair(tag: u8) -> Pair {
    let kit = signing_kit();
    let spending = Keys::open(&kit, tag);
    let rescue = Keys::open(&kit, tag + 0x08);
    let controller = open_recoverable(&kit, tag, spending.id(), Recovery::Controller(rescue.id()));
    let account = kit.open_account(tag, controller.id);
    let coin = kit.deposit(account.id, tag, 10 * KAS);
    Pair { kit, spending, rescue, controller, account, coin }
}

impl Pair {
    /// The whole coin paid out, less the fee, signed for by `keys` with `path` between the account
    /// and them.
    fn paying(&self, keys: &Keys, path: Vec<Policy>) -> Plan {
        keys.plan(&self.account, path, vec![self.coin.clone()], vec![pay(10 * KAS - FEE)])
    }

    /// The honest payment: the key chain that spends, behind the controller on its spend path.
    fn payment(&self) -> Plan {
        self.paying(&self.spending, vec![agreeing(&self.kit, &self.controller)])
    }

    /// The coin back at the account's address, less the fee, signed for by `keys` with `path`
    /// between the account and them.
    fn keeping(&self, keys: &Keys, path: Vec<Policy>) -> Plan {
        keys.plan(
            &self.account,
            path,
            vec![self.coin.clone()],
            vec![self.kit.change(self.account.id, 10 * KAS - FEE)],
        )
    }
}

// ---------------------------------------------------------------------------
// The spend path
// ---------------------------------------------------------------------------

#[test]
fn a_payment_runs_three_scripts_and_only_one_of_them_checks_a_signature() {
    let scene = pair(0x10);
    let kit = &scene.kit;
    let controller = &scene.controller;
    let plan = scene.payment();
    assert_eq!((plan.signer_index(), plan.first_free()), (AT_SIGNER, 3));
    let (tx, entries) = scene.spending.signed(kit, &plan);
    assert_eq!(entries.len(), 4);
    tx.assert_accepted(&entries);

    // The recovery policy's witness holds no secret: the reference to the account, which says where
    // the account stands and that it is only spent. Anybody can write it.
    assert_eq!(
        tx.inputs[AT_CONTROLLER].signature_script,
        controller.state.spend_signature_script(kit, &caller_at(AT_ACCOUNT, false)).unwrap()
    );

    // It comes back with the same script and the same value.
    assert_eq!(tx.outputs[AT_CONTROLLER].script_public_key, controller.coin.utxo.script_public_key);
    assert_eq!(tx.outputs[AT_CONTROLLER].value, controller.coin.utxo.amount);
    let (account, _) = plan.successors(&tx).unwrap();
    controller.successor(&controller.state, &tx).unwrap().check_named_by(kit, &account).unwrap();

    // The work is in the controller that signs.
    let units: Vec<u64> =
        (0..entries.len()).map(|index| tx.run(&entries, index).unwrap()).collect();
    assert!(units[AT_SIGNER] > 50 * units[AT_CONTROLLER], "{units:?}");
}

#[test]
fn without_the_controller_that_signs_the_account_is_not_spent() {
    // The account, its recovery policy and a coin, and nobody who signs. Anybody can build this.
    let scene = pair(0x11);
    let kit = &scene.kit;
    let inputs = [
        Extra::account(&scene.account, Keep),
        Extra::spending(kit, &scene.controller),
        Extra::address(scene.account.id, scene.coin.clone()),
    ];
    let outputs = [
        scene.account.successor_output(&scene.account.state, AT_ACCOUNT).unwrap(),
        scene.controller.back(kit, &scene.controller.state, AT_CONTROLLER),
        pay(10 * KAS - FEE),
    ];
    let (tx, entries) = raw(&inputs, &outputs);
    // The account sees its controller, and the coin sees its account.
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn another_key_chain_does_not_open_the_spend_path() {
    // A stranger opens a controller of the same signing script with a chain of their own, and signs
    // a transaction that pays the account's coin to themselves. Their signature is good for their
    // own controller. The account's recovery policy does not name it.
    //
    // The signing library refuses to sign it: the policy says which controller it asks for, and
    // that one is not the controller that signs. A policy that does not say so is refused by its
    // own script, and the library runs every script when it assembles, so it does not hand out this
    // transaction either.
    let scene = pair(0x12);
    let kit = &scene.kit;
    let stranger = Keys::open(kit, 0xa0);
    let plan = scene.paying(&stranger, vec![agreeing(kit, &scene.controller)]);
    assert_eq!(
        plan.check(kit).unwrap_err().to_string(),
        "policy 0 of the path does not ask for the controller after it"
    );
    let silent = plan.clone().path(vec![Policy { asks_for: None, ..plan.path[0].clone() }]);
    silent.check(kit).unwrap();
    assert!(silent.assemble(kit, &stranger.signature(kit, &silent)).is_err());
    let (tx, entries) = stranger.signed_unrun(kit, &plan);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn the_key_chain_that_spends_cannot_move_the_account() {
    // The owner's own key signs a transaction in which the account comes back naming another
    // controller. The account's script allows that: its controller decides. The signature covers
    // it. The account asks its controller about a change, and the recovery policy's spend path
    // answers none. The signing library refuses to sign it first: the spend policy says that it
    // answers no change. The policy on its recovery path says that it does.
    let scene = pair(0x13);
    let kit = &scene.kit;
    let elsewhere =
        open_recoverable(kit, 0xb1, scene.spending.id(), Recovery::Controller(scene.rescue.id()));
    let plan = scene.payment().change_controller(elsewhere.id);
    assert!(!plan.path[0].answers_change);
    assert!(repaired(kit, &scene.controller, &scene.controller.state).answers_change);
    let refusal = plan.message(kit).unwrap_err().to_string();
    assert_eq!(
        refusal,
        "policy 0 of the path is asked about a change, and its witness answers none"
    );
    let (mut tx, entries) = scene.spending.signed_unrun(kit, &plan);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // The caller reference is covered by no signature. With the reference to an account that is
    // only spent in the policy's witness, and the same transaction signed again, the policy passes,
    // and the account refuses: that reference is not the one to it.
    tx.inputs[AT_CONTROLLER].signature_script =
        plan.path[0].signature_script(&caller_at(AT_ACCOUNT, false));
    let caller_ref = caller_at(AT_CONTROLLER, false);
    scene.spending.sign_exactly(kit, &mut tx, &entries, AT_SIGNER, AT_ACCOUNT, caller_ref);
    tx.assert_refused_by(&entries, &[AT_ACCOUNT]);
}

#[test]
fn the_key_chain_that_spends_cannot_change_the_two_names() {
    let scene = pair(0x14);
    let kit = &scene.kit;
    let controller = &scene.controller;
    let other = Keys::open(kit, 0xb2);
    let unnamed = Keys::open(kit, 0xb4).id();
    let honest = scene.payment();
    let (tx, entries) = scene.spending.signed(kit, &honest);
    tx.assert_accepted(&entries);

    // Another spend controller, another recovery controller, or both: the key would name its own
    // successor, or choose who may repair the account. Or no controller at all where the successor
    // stands: an ordinary script, or the account's receive address. The policy is the spend path's
    // witness with another script for its successor.
    let renamed = |names: Recoverable| names.script_public_key(kit).unwrap();
    for script in [
        renamed(Recoverable { spend: other.id(), ..controller.state }),
        renamed(Recoverable { recovery: Recovery::Controller(unnamed), ..controller.state }),
        renamed(Recoverable { spend: other.id(), recovery: Recovery::Controller(unnamed) }),
        ScriptPublicKey::ordinary(),
        Address::try_new(scene.account.id).unwrap().script_public_key(),
    ] {
        let policy = Policy { next_script_public_key: script, ..agreeing(kit, controller) };
        let plan = scene.paying(&scene.spending, vec![policy]);
        let (tx, entries) = scene.spending.signed_unrun(kit, &plan);
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_key_chain_that_spends_decides_what_the_controller_holds() {
    // The policy has no rule on its own value. The key chain signs exactly a payment that takes 1
    // KAS out of the controller, and one that puts 1 KAS into it, and every input passes.
    let scene = pair(0x15);
    let kit = &scene.kit;
    let honest = scene.payment();
    for taken in [true, false] {
        let (mut tx, entries) = scene.spending.signed_unrun(kit, &honest);
        let (from, to) = if taken {
            (AT_CONTROLLER, honest.first_free())
        } else {
            (honest.first_free(), AT_CONTROLLER)
        };
        tx.outputs[from].value -= KAS;
        tx.outputs[to].value += KAS;
        let caller_ref = caller_at(AT_CONTROLLER, false);
        scene.spending.sign_exactly(kit, &mut tx, &entries, AT_SIGNER, AT_ACCOUNT, caller_ref);
        tx.assert_accepted(&entries);
    }
}

#[test]
fn a_payment_passes_in_every_order_of_its_outputs_and_the_controller_stays_one_output() {
    // A payment to a payee with change: five outputs. The signing library builds it in each of
    // their 120 orders, the owner's key signs each, and every input passes: each successor is the
    // output bound to its input, wherever it stands. The library finds each successor there. A
    // signature does not stand in for the rules of the other scripts: the recovery policy comes
    // back as one output, and a transaction that gives it a second output or none is refused by it,
    // although the key signs it exactly.
    let scene = pair(0x16);
    let kit = &scene.kit;
    let honest = scene.spending.plan(
        &scene.account,
        vec![agreeing(kit, &scene.controller)],
        vec![scene.coin.clone()],
        vec![pay(4 * KAS), kit.change(scene.account.id, 6 * KAS - FEE)],
    );
    let (payee, id) = (honest.first_free(), scene.controller.id);
    let policy = &honest.path[0];
    let mut passed = 0;
    for order in orders(honest.output_count()) {
        let plan = honest.clone().output_order(order.clone());
        let (tx, entries) = scene.spending.signed(kit, &plan);
        assert_eq!((entries.len(), tx.outputs.len()), (4, 5));
        tx.assert_accepted(&entries);
        let at = |builder: usize| order.iter().position(|place| *place == builder).unwrap() as u32;
        let (account, signer) = plan.successors(&tx).unwrap();
        assert_eq!(account.coin.outpoint.index, at(AT_ACCOUNT));
        assert_eq!(signer.coin.outpoint.index, at(AT_SIGNER));
        assert_eq!(policy.successor(&tx).unwrap().outpoint.index, at(AT_CONTROLLER));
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
        let (mut tx, entries) = scene.spending.signed_unrun(kit, &honest);
        change(&mut tx);
        let caller_ref = caller_at(AT_CONTROLLER, false);
        scene.spending.sign_exactly(kit, &mut tx, &entries, AT_SIGNER, AT_ACCOUNT, caller_ref);
        println!("{what}: refused by the controller");
        tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
    }
}

#[test]
fn the_key_chain_that_spends_does_not_open_the_recovery_path() {
    // The owner's key signs a transaction that is complete and exact, in which the recovery policy
    // takes its recovery path and comes back with another name for spending. That path asks for the
    // output named for recovery, and the controller of the spending chain is not it.
    let scene = pair(0x15);
    let kit = &scene.kit;
    let other = Keys::open(kit, 0xb5);
    let next = Recoverable { spend: other.id(), ..scene.controller.state };
    let plan = scene.paying(&scene.spending, vec![repaired(kit, &scene.controller, &next)]);
    let (tx, entries) = scene.spending.signed_unrun(kit, &plan);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn a_signature_for_one_account_is_not_good_for_another_behind_the_same_key_chain() {
    // Two accounts, each behind a recovery policy of its own, and both controllers name one key
    // chain for spending. Nothing in a script forbids it: a controller names whatever its opener
    // chose.
    let scene = pair(0x71);
    let kit = &scene.kit;
    let second_controller =
        open_recoverable(kit, 0x72, scene.spending.id(), Recovery::Controller(scene.rescue.id()));
    let second = kit.open_account(0x72, second_controller.id);
    assert_eq!(second_controller.state, scene.controller.state);
    assert_ne!(second_controller.id, scene.controller.id);
    assert_ne!(second.id, scene.account.id);

    // The owner signs a payment out of the first.
    let plan = scene.payment();
    let signature = scene.spending.signature(kit, &plan);
    let (tx, entries) = scene.spending.built_with(kit, &plan, &signature);
    tx.assert_accepted(&entries);

    // Before it confirms, somebody presents the same witness beside the second pair: the same
    // output of the key chain's controller, the same guard, the same payee and amount, and a
    // deposit of the second account of the same size.
    let other = scene.spending.plan(
        &second,
        vec![agreeing(kit, &second_controller)],
        vec![kit.deposit(second.id, 0x74, 10 * KAS)],
        vec![pay(10 * KAS - FEE)],
    );
    // The message names the account. Its words before the signing hash are otherwise the same. The
    // hash differs too: it covers the outpoints of the account and of its recovery policy, and the
    // outpoint of the key chain's controller is the only one the two transactions share.
    let message = |plan: &Plan| plan.message(kit).unwrap().bytes().unwrap();
    let (signed, presented) = (message(&plan), message(&other));
    assert_eq!(presented[..32], signed[..32]);
    assert_ne!(presented[32..64], signed[32..64]);
    assert_eq!(presented[64..128], signed[64..128]);
    assert_ne!(presented[128..], signed[128..]);
    let inputs = |plan: &Plan| {
        plan.unsigned(kit)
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

    // The second account finds the controller it names, and that controller finds the key chain's
    // controller it names, each with the reference to its caller. The key chain's controller does
    // not see what it signed.
    let (tx, entries) = scene.spending.built_with(kit, &other, &signature);
    tx.assert_refused_by(&entries, &[AT_SIGNER]);
    // The owner could sign it. The layout itself is fine.
    let (tx, entries) = scene.spending.signed(kit, &other);
    tx.assert_accepted(&entries);
}

#[test]
fn the_two_libraries_meet_over_the_same_scripts() {
    // The two libraries take one kit over both apps. Neither library knows the other's scripts, so
    // what a kit gives either has to be the same bytes whichever app it is given first. Here are
    // two kits over the same apps, one in each order.
    let policy_first = Kit::new(&[scripts(), ots_scripts()]).unwrap();
    let signer_first = Kit::new(&[ots_scripts(), scripts()]).unwrap();
    let id = kaspa_consensus_core::Hash::from_bytes([0x5a; 32]);
    assert_eq!(Account::try_new(id).unwrap(), Account::try_new(id).unwrap());
    assert_eq!(
        Address::try_new(id).unwrap().script_public_key(),
        Address::try_new(id).unwrap().script_public_key()
    );

    // So is each library's own script: a kit finds an actor by its app, wherever that app stands.
    let names = Recoverable {
        spend: id,
        recovery: Recovery::Controller(kaspa_consensus_core::Hash::from_bytes([0xa5; 32])),
    };
    let script = names.script_public_key(&policy_first).unwrap();
    assert_eq!(names.script_public_key(&signer_first).unwrap(), script);
    let guard = Ots { guard: [0x3c; 32] };
    assert_eq!(
        guard.script_public_key(&policy_first).unwrap(),
        guard.script_public_key(&signer_first).unwrap()
    );

    // The recovery policy's script does not change with what stands in its slots: it is the same
    // without the signing scheme in the kit, and the same beside a signing script compiled from an
    // edited copy, which is another script and so another sigscheme.
    assert_eq!(names.script_public_key(&kit()).unwrap(), script);
    let wider = Ots::CONTRACTS
        .compile_edited(tempfile::tempdir().unwrap().path(), |_, source| {
            Ok(source.replace(" + previous + m);", " + previous + m + m);"))
        })
        .unwrap();
    assert_ne!(Ots::script_len(&wider).unwrap(), Ots::script_len(ots_scripts()).unwrap());
    assert_eq!(names.script_public_key(&Kit::new(&[scripts(), &wider]).unwrap()).unwrap(), script);

    // The signing scheme's app is another app than this crate's.
    assert_ne!(scripts().app, ots_scripts().app);
}

// ---------------------------------------------------------------------------
// The recovery path
// ---------------------------------------------------------------------------

#[test]
fn a_second_key_chain_named_for_recovery_repairs_a_stopped_account() {
    // The first chain has stopped: say its journal is lost. The second chain signs a transaction in
    // which the controller takes its recovery path and comes back naming a fresh key chain for
    // spending. The account, its ID and its address stay.
    let scene = pair(0x61);
    let kit = &scene.kit;
    let fresh = Keys::open(kit, 0x81);
    let next = Recoverable { spend: fresh.id(), recovery: Recovery::Controller(scene.rescue.id()) };
    let repair = scene.keeping(&scene.rescue, vec![repaired(kit, &scene.controller, &next)]);
    let (tx, entries) = scene.rescue.signed(kit, &repair);
    tx.assert_accepted(&entries);

    // The fresh chain pays from the same account.
    let (account, _) = repair.successors(&tx).unwrap();
    let controller = scene.controller.successor(&next, &tx).unwrap();
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    assert_eq!(account.id, scene.account.id);
    let payment = fresh.plan(
        &account,
        vec![agreeing(kit, &controller)],
        vec![change.clone()],
        vec![pay(10 * KAS - 2 * FEE)],
    );
    let (paid, entries) = fresh.signed(kit, &payment);
    paid.assert_accepted(&entries);

    // The chain that was replaced opens nothing afterwards. Its own script still accepts its key.
    // The recovery policy does not name it.
    let stale = scene.spending.plan(
        &account,
        vec![agreeing(kit, &controller)],
        vec![change],
        vec![pay(10 * KAS - 2 * FEE)],
    );
    let (tx, entries) = scene.spending.signed_unrun(kit, &stale);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn the_key_chain_named_for_recovery_is_a_master_key() {
    // The recovery path does not look at the rest of the transaction, so the chain named for
    // recovery can do more than repair. Here it leaves both names as they are and pays the coin at
    // the account's address to an ordinary address: nothing is changed, and it is asked about a
    // spend. Whoever holds it holds the account.
    let scene = pair(0x63);
    let kit = &scene.kit;
    let names = scene.controller.state;
    let taking = scene.paying(&scene.rescue, vec![repaired(kit, &scene.controller, &names)]);
    let (tx, entries) = scene.rescue.signed(kit, &taking);
    tx.assert_accepted(&entries);

    // It also moves the account to a controller of its choosing: the recovery path answers an
    // account that is changed, and the signature covers it.
    let own = Keys::open(kit, 0xc3);
    let moving = scene
        .keeping(&scene.rescue, vec![repaired(kit, &scene.controller, &names)])
        .change_controller(own.id());
    let (tx, entries) = scene.rescue.signed(kit, &moving);
    tx.assert_accepted(&entries);
    let (moved, _) = moving.successors(&tx).unwrap();
    own.signer.check_named_by(kit, &moved).unwrap();

    // It does not open the spend path: the controller asks there for the output it names for
    // spending, and that is the other chain's.
    let (tx, entries) = scene
        .rescue
        .signed_unrun(kit, &scene.paying(&scene.rescue, vec![agreeing(kit, &scene.controller)]));
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);
}

#[test]
fn a_payment_signed_before_a_repair_is_void_after_it() {
    // A payment and a repair both spend the account's output and the recovery policy's. One of them
    // confirms. A payment signed before a repair names outputs that are gone after it. Each passes
    // the script engine by itself: that an output is spent once is the rule of the UTXO set, which
    // no script run shows.
    let scene = pair(0x67);
    let kit = &scene.kit;
    let (paid, entries) = scene.spending.signed(kit, &scene.payment());
    paid.assert_accepted(&entries);

    let fresh = Keys::open(kit, 0x87);
    let next = Recoverable { spend: fresh.id(), recovery: Recovery::Controller(scene.rescue.id()) };
    let repair = scene.keeping(&scene.rescue, vec![repaired(kit, &scene.controller, &next)]);
    let (repaired, entries) = scene.rescue.signed(kit, &repair);
    repaired.assert_accepted(&entries);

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
    // An account can name the controller of a key chain itself. Then two scripts run beside a coin,
    // the key chain decides everything, and a stopped chain is the end of the account. Such an
    // account gets a recovery path later without a new address: a recovery policy is opened that
    // names the same key chain for spending and a second one for recovery, and the key chain signs
    // the account over to it.
    let kit = &signing_kit();
    let (daily, rescue) = (Keys::open(kit, 0x30), Keys::open(kit, 0x38));
    let account = kit.open_account(0x30, daily.id());
    let coin = kit.deposit(account.id, 0x30, 10 * KAS);
    let controller = open_recoverable(kit, 0x30, daily.id(), Recovery::Controller(rescue.id()));

    // No path: the account names the controller that signs.
    let back = vec![kit.change(account.id, 10 * KAS - FEE)];
    let moving = daily.plan(&account, vec![], vec![coin], back).change_controller(controller.id);
    let (tx, entries) = daily.signed(kit, &moving);
    assert_eq!(entries.len(), 3);
    tx.assert_accepted(&entries);
    let change = Coin::from_output(&tx, moving.first_free() as u32).unwrap();
    let (moved, _) = moving.successors(&tx).unwrap();
    assert_eq!(moved.id, account.id);
    controller.check_named_by(kit, &moved).unwrap();
    let daily = daily.after(&moving, &tx);

    // The key chain does not open the account by itself afterwards.
    let direct = daily.plan(&moved, vec![], vec![change.clone()], vec![pay(10 * KAS - 2 * FEE)]);
    assert_eq!(
        direct.message(kit).unwrap_err().to_string(),
        "the account does not name this controller"
    );

    // Behind the controller it pays as before, and it cannot move the account back out.
    let path = || vec![agreeing(kit, &controller)];
    let payment = daily.plan(&moved, path(), vec![change.clone()], vec![pay(10 * KAS - 2 * FEE)]);
    let (paid, entries) = daily.signed(kit, &payment);
    assert_eq!(entries.len(), 4);
    paid.assert_accepted(&entries);
    let leaving = payment.clone().change_controller(daily.id());
    let (tx, entries) = daily.signed_unrun(kit, &leaving);
    tx.assert_refused_by(&entries, &[AT_CONTROLLER]);

    // And the second chain repairs it from now on.
    let fresh = Keys::open(kit, 0x3c);
    let next = Recoverable { spend: fresh.id(), recovery: Recovery::Controller(rescue.id()) };
    let repair = rescue.plan(
        &moved,
        vec![repaired(kit, &controller, &next)],
        vec![change],
        vec![kit.change(moved.id, 10 * KAS - 2 * FEE)],
    );
    let (tx, entries) = rescue.signed(kit, &repair);
    tx.assert_accepted(&entries);
}

// ---------------------------------------------------------------------------
// What the two libraries check
// ---------------------------------------------------------------------------

#[test]
fn a_policy_is_made_only_of_a_controller_that_is_what_it_says() {
    // The signing library takes a policy as it is given, and reads only what the policy says of
    // itself. So this crate's library makes a policy only of a controller that is the live output
    // it claims to be, and no repair whose names could not open its paths for their controllers
    // alone.
    fn refusal<T, E: std::fmt::Display>(result: Result<T, E>) -> String {
        match result {
            Ok(_) => panic!("not refused"),
            Err(error) => error.to_string(),
        }
    }
    let scene = pair(0x18);
    let kit = &scene.kit;
    let controller = &scene.controller;
    let other = Keys::open(kit, 0xb8);
    let twin =
        open_recoverable(kit, 0xb9, scene.spending.id(), Recovery::Controller(scene.rescue.id()));

    // Another ID than its output carries, and other names than its script holds.
    let misnamed = Live { id: twin.id, ..controller.clone() };
    let misstated =
        Live { state: Recoverable { spend: other.id(), ..controller.state }, ..controller.clone() };
    for (wrong, why) in [
        (misnamed, "recovery policy UTXO does not carry the stated covenant ID"),
        (misstated, "recovery policy UTXO does not hold its script with the stated state"),
    ] {
        assert_eq!(refusal(wrong.spend_policy(kit)), why);
        assert_eq!(refusal(wrong.recovery_policy(kit, &controller.state)), why);
    }

    // The script would accept the controller's own ID as a name. In the spend slot that closes the
    // spend path for every account, and in the recovery slot it opens the recovery path to anybody.
    for next in [
        Recoverable { spend: controller.id, ..controller.state },
        Recoverable { recovery: Recovery::Controller(controller.id), ..controller.state },
    ] {
        assert_eq!(
            refusal(controller.recovery_policy(kit, &next)),
            "a recovery policy does not name itself"
        );
    }

    // Nor a repair whose names could not be two controllers: zero for spending, which no output
    // carries, zero as a recovery controller, or one output as both. Zero and one output for both
    // have names of their own in the recovery slot, `Recovery::Never` and `Recovery::NotYet`.
    let zero = kaspa_consensus_core::Hash::default();
    let spend_zero = Recoverable { spend: zero, ..controller.state };
    assert_eq!(
        refusal(controller.recovery_policy(kit, &spend_zero)),
        "the spend controller of a recovery policy has a nonzero covenant ID"
    );
    let recovery_zero = Recoverable { recovery: Recovery::Controller(zero), ..controller.state };
    assert_eq!(
        refusal(controller.recovery_policy(kit, &recovery_zero)),
        "a recovery controller has a nonzero covenant ID: Recovery::Never names none"
    );
    let one_for_both =
        Recoverable { spend: other.id(), recovery: Recovery::Controller(other.id()) };
    assert_eq!(
        refusal(controller.recovery_policy(kit, &one_for_both)),
        "the spend controller and the recovery controller are two outputs: Recovery::NotYet leaves recovery to the spend controller"
    );

    // What it is, it hands out.
    agreeing(kit, controller);
    repaired(kit, controller, &Recoverable { spend: other.id(), ..controller.state });
}

#[test]
fn a_repair_that_names_an_account_of_the_spend_is_refused() {
    // Shows: `recovery_policy` makes a policy that installs the account's ID, as it does not know
    // which account the controller serves. The spend knows, and the signing library refuses to sign
    // a policy that comes back naming the account of the spend: an account is no controller, so a
    // path that names it never opens. Signed by hand past the library, every input passes
    // (`a_recovery_that_installs_the_accounts_id_closes_the_spend_path` in paths.rs shows what
    // follows).
    let scene = pair(0x1a);
    let kit = &scene.kit;
    let named = Recoverable { spend: scene.account.id, ..scene.controller.state };
    let plan = scene.keeping(&scene.rescue, vec![repaired(kit, &scene.controller, &named)]);
    let refusal = plan.message(kit).unwrap_err().to_string();
    assert_eq!(refusal, "policy 0 of the path comes back naming the account");
    let (tx, entries) = scene.rescue.signed_unrun(kit, &plan);
    tx.assert_accepted(&entries);
}

#[test]
fn a_way_that_goes_round_in_a_circle_is_refused() {
    // Shows: the signing library holds each policy to the controller that stands after it. Two
    // policies that say they ask for each other lead no account to the signing controller: the
    // second does not ask for it, and the library says so. No recovery policy hands out such
    // policies; a caller who writes them does.
    let scene = pair(0x1b);
    let kit = &scene.kit;
    let twin =
        open_recoverable(kit, 0xbb, scene.spending.id(), Recovery::Controller(scene.rescue.id()));
    let path = vec![
        Policy { asks_for: Some(twin.id), ..agreeing(kit, &scene.controller) },
        Policy { asks_for: Some(scene.controller.id), ..agreeing(kit, &twin) },
    ];
    let refusal = scene.paying(&scene.spending, path).message(kit).unwrap_err().to_string();
    assert_eq!(refusal, "policy 1 of the path does not ask for the controller after it");
}

// ---------------------------------------------------------------------------
// The signing journal
// ---------------------------------------------------------------------------

/// A journal for a chain of four keys with a public test master, and the controller that holds its
/// head.
fn journal(kit: &Kit<'_>, directory: &std::path::Path, tag: u8) -> (Wallet, Live<Ots>) {
    let wallet =
        Wallet::create_with_master(&directory.join(format!("{tag:02x}.journal")), 4, [tag; 32])
            .unwrap();
    let signer = kit.open(tag, 1, Ots { guard: wallet.head() });
    (wallet, signer)
}

#[test]
fn the_journal_runs_the_whole_path_before_it_binds_a_key() {
    // A one-time key is gone once it has signed. The signing library reads what a policy says it
    // asks for, and refuses a policy that asks for a controller the spend does not hold. What a
    // policy does not say, the library cannot read, so its journal signs in memory, runs every
    // input of the assembled transaction and binds the key only if all of them pass. A path that
    // does not lead to the journal's controller costs no key.
    let kit = &signing_kit();
    let directory = tempfile::tempdir().unwrap();
    let (mut wallet, signer) = journal(kit, directory.path(), 0x50);
    let rescue = Keys::open(kit, 0x58);
    let controller = open_recoverable(kit, 0x50, signer.id, Recovery::Controller(rescue.id()));
    let account = kit.open_account(0x50, controller.id);
    let coin = kit.deposit(account.id, 0x50, 10 * KAS);
    let next = wallet.next(&signer.state).unwrap();
    let plan = |path: Vec<Policy>| {
        Plan::new(Spend::new(&account, &signer, next).path(path).coins(vec![coin.clone()]))
            .outputs(vec![pay(10 * KAS - FEE)])
    };
    let free = |wallet: &mut Wallet| !wallet.status(None).unwrap().bound;
    let refusal = |wallet: &mut Wallet, spend: &Plan| match wallet.authorize_plan(kit, spend) {
        Ok(_) => panic!("not refused"),
        Err(error) => error.to_string(),
    };

    // What the library can see, it refuses with a reason: no path, a path that starts with a
    // controller the account does not name, and a spend path that would move the account. The
    // policy says that its witness answers no change, and the account asks about one.
    let elsewhere = open_recoverable(kit, 0x51, signer.id, Recovery::Controller(rescue.id()));
    assert_eq!(refusal(&mut wallet, &plan(vec![])), "the account does not name this controller");
    assert_eq!(
        refusal(&mut wallet, &plan(vec![agreeing(kit, &elsewhere)])),
        "the account does not name the first controller of the path"
    );
    let moving = plan(vec![agreeing(kit, &controller)]).change_controller(elsewhere.id);
    assert_eq!(
        refusal(&mut wallet, &moving),
        "policy 0 of the path is asked about a change, and its witness answers none"
    );
    assert!(free(&mut wallet));

    // The recovery path, which is not this chain's to take: the policy says that it asks for the
    // rescue chain.
    let asks_elsewhere = "policy 0 of the path does not ask for the controller after it";
    let next = Recoverable { spend: rescue.id(), recovery: Recovery::Controller(signer.id) };
    let not_its_own = plan(vec![repaired(kit, &controller, &next)]);
    assert_eq!(refusal(&mut wallet, &not_its_own), asks_elsewhere);
    assert!(free(&mut wallet));

    // A second account stands behind a controller that names another chain for spending, and this
    // journal is asked to sign for it. The policy says what it asks for, and the library refuses.
    let foreign = open_recoverable(kit, 0x52, rescue.id(), Recovery::Controller(signer.id));
    let theirs = kit.open_account(0x52, foreign.id);
    let taking = plan(vec![agreeing(kit, &foreign)])
        .account(theirs.clone())
        .coins(vec![kit.deposit(theirs.id, 0x52, 10 * KAS)]);
    assert_eq!(refusal(&mut wallet, &taking), asks_elsewhere);
    assert!(free(&mut wallet));

    // What only a script can see, the scripts refuse before the key is bound: the same policies,
    // handed over without saying what they ask for. The library has no objection; the policies
    // refuse, and the key stays free.
    for spend in [&not_its_own, &taking] {
        let silent = spend.clone().path(vec![Policy { asks_for: None, ..spend.path[0].clone() }]);
        silent.check(kit).unwrap();
        refusal(&mut wallet, &silent);
        assert!(free(&mut wallet));
    }

    // The honest payment binds the key and comes back executed.
    let honest = plan(vec![agreeing(kit, &controller)]);
    let authorized = wallet.authorize_plan(kit, &honest).unwrap();
    authorized.transaction.assert_accepted(&honest.entries());
    assert!(!free(&mut wallet));
}

#[test]
fn a_payment_repairs_nothing_on_the_side() {
    // One key chain is named for spending by the first account's controller, and for recovery by
    // the controller of a second account. A plan pays from the first account, and carries the
    // second account's controller as a further policy on its recovery path, coming back naming a
    // stranger's chain.
    //
    // The signing library reads what each policy says it asks for, and signs only when every policy
    // is on the way from the spend's account to the signing controller. So a journal changes no
    // controller the account does not lead to. The scripts refuse the transaction as well: a
    // controller's witness starts with one caller reference, so the key chain answers one caller
    // (`one_key_chain_answers_one_caller_in_a_transaction` in callers.rs).
    let kit = &signing_kit();
    let directory = tempfile::tempdir().unwrap();
    let (wallet, daily) = journal(kit, directory.path(), 0x54);
    let (rescue, other, stranger) =
        (Keys::open(kit, 0x56), Keys::open(kit, 0x5a), Keys::open(kit, 0x5c));
    let first = open_recoverable(kit, 0x54, daily.id, Recovery::Controller(rescue.id()));
    let account = kit.open_account(0x54, first.id);
    let coin = kit.deposit(account.id, 0x54, 10 * KAS);
    let second = open_recoverable(kit, 0x55, other.id(), Recovery::Controller(daily.id));
    kit.open_account(0x55, second.id);
    let taken = Recoverable { spend: stranger.id(), recovery: Recovery::Controller(daily.id) };

    let spend = Spend::new(&account, &daily, wallet.next(&daily.state).unwrap())
        .path(vec![agreeing(kit, &first), repaired(kit, &second, &taken)])
        .coins(vec![coin]);
    let plan = Plan::new(spend).outputs(vec![pay(10 * KAS - FEE)]);
    assert_eq!(
        wallet.authorize_plan(kit, &plan).map(|_| ()).unwrap_err().to_string(),
        "policy 0 of the path does not ask for the controller after it"
    );
    assert!(!wallet.status(None).unwrap().bound);
}

#[test]
fn the_journal_assembles_a_repair_like_a_payment() {
    // A repair is the same assembly with the controller on its recovery path. So the journal of the
    // chain that is named for recovery runs the repair before it binds a key, and checks its mass
    // and the default relay fee floor, as it does for a payment.
    let kit = &signing_kit();
    let directory = tempfile::tempdir().unwrap();
    let (wallet, rescue) = journal(kit, directory.path(), 0x70);
    let stopped = Keys::open(kit, 0x78);
    let controller = open_recoverable(kit, 0x70, stopped.id(), Recovery::Controller(rescue.id));
    let account = kit.open_account(0x70, controller.id);
    let coin = kit.deposit(account.id, 0x70, 10 * KAS);
    let fresh = Keys::open(kit, 0x7c);
    let next = Recoverable { spend: fresh.id(), recovery: Recovery::Controller(rescue.id) };
    let spend = Spend::new(&account, &rescue, wallet.next(&rescue.state).unwrap())
        .path(vec![repaired(kit, &controller, &next)])
        .coins(vec![coin]);
    let repair = Plan::new(spend).outputs(vec![kit.change(account.id, 10 * KAS - FEE)]);
    assert!(!wallet.status(None).unwrap().bound);
    let authorized = wallet.authorize_plan(kit, &repair).unwrap();
    authorized.transaction.assert_accepted(&repair.entries());
    assert!(wallet.status(None).unwrap().bound);
    let repaired = controller.successor(&next, &authorized.transaction).unwrap();
    repaired.check(kit).unwrap();
    assert_eq!(repaired.state.spend, fresh.id());
}

/// Where the signing controller stands behind one policy.
const AT_SIGNER: usize = 2;
