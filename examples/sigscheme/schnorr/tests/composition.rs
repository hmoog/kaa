//! The Schnorr sigscheme in a slot of a recovery policy.
//!
//! kaa-examples-policy-recovery is a dev-dependency here. Its controller is a policy: it holds no
//! key, names a spend controller and a recovery controller, and is spent only beside one of them.
//! Its library hands it out as a `Policy`, on its spend path or on its recovery path, and this
//! library lays the policy between the account and the Schnorr sigscheme that signs. Neither
//! library knows the other. One kit over the apps of both serves both.
//!
//! The layout is the one this library builds: the account at input 0, the recovery policy at input
//! 1, the Schnorr sigscheme that signs at input 2, the coin at input 3. The witness of each
//! controller starts with the reference to the input before it: the account asks the recovery
//! policy, and the recovery policy asks the Schnorr sigscheme. With a second recovery policy in the
//! first one's recovery slot the path has two policies, in that order. These tests sit in a file of
//! their own because they depend on the recovery policy's script.
//!
//! Every transaction runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node. Every key is a public test value.

mod common;

use std::sync::OnceLock;

use argent_runtime::Artifact;
use common::*;
use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_devkit_argent::{Controller, Kit, LiveExt, Spend};
use kaa_devkit_wallet::{Coin, Live};
use kaa_examples_policy_recovery::{self as recovery, Recoverable, RecoverableExt, Recovery};
use kaa_examples_sigscheme_schnorr::Schnorr;

fn recovery_scripts() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        recovery::Recoverable::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap()
    })
}

/// The kit over the apps of both libraries: the Schnorr sigscheme and the recovery policy.
fn kit_of_both() -> Kit<'static> {
    Kit::new(&[scripts(), recovery_scripts()]).unwrap()
}

/// An account behind a recovery policy that names one Schnorr sigscheme to spend and another to
/// recover. It holds one coin.
struct Behind {
    kit: Kit<'static>,
    spender: Live<Schnorr>,
    rescuer: Live<Schnorr>,
    controller: Live<Recoverable>,
    account: Live<Account>,
    coin: Coin,
}

fn behind(tag: u8) -> Behind {
    let kit = kit_of_both();
    let spender = open_controller(&kit, tag, public(tag));
    let rescuer = open_controller(&kit, tag + 1, public(tag + 1));
    let names = Recoverable { spend: spender.id, recovery: Recovery::Controller(rescuer.id) };
    let controller = kit.open(tag, 2, names);
    let account = kit.open_account(tag, controller.id);
    let coin = kit.deposit(account.id, tag, DEPOSIT);
    Behind { kit, spender, rescuer, controller, account, coin }
}

#[test]
fn a_payment_passes_with_the_controller_as_the_spend_controller() {
    // Shows: the Schnorr sigscheme signs a payment from behind a recovery policy on its spend path.
    // Every input passes. The recovery policy's witness holds the reference to the account and
    // nothing of the signature, and in the builder's order the Schnorr sigscheme comes back at the
    // output of its own index, input 2.
    let scene = behind(0x71);
    let kit = &scene.kit;
    let policy = scene.controller.spend_policy(kit).unwrap();
    assert!(!policy.changed && !policy.answers_change);
    let plan = Plan::new(Spend::new(&scene.account, &scene.spender, scene.spender.state))
        .path(vec![policy])
        .coins(vec![scene.coin.clone()])
        .outputs(vec![pay(DEPOSIT - FEE)]);
    assert_eq!(plan.signer_index(), AT_SIGNER);
    let tx = plan.prove(kit, &plan.sign(kit, &key(0x71)).unwrap()).unwrap();
    let entries = plan.entries();
    assert_eq!(entries.len(), 4);
    tx.assert_accepted(&entries);
    let caller_ref = caller_at(0, scene.account.state.is_changed_by(Keep));
    assert_eq!(
        tx.inputs[AT_CONTROLLER].signature_script,
        scene.controller.state.spend_signature_script(kit, &caller_ref).unwrap()
    );
    // The Schnorr sigscheme's witness starts with the reference to the recovery policy: input 1,
    // only spent.
    assert_eq!(
        tx.inputs[AT_SIGNER].signature_script[..3],
        *CallerRef::new(1, false).unwrap().script()
    );
    let (account, spender) = plan.successors(&tx).unwrap();
    assert_eq!(account.state, scene.account.state);
    assert_eq!(spender.state, scene.spender.state);

    // The recovery key's signature over the same payment opens nothing: the recovery policy asks
    // for the spend controller, and that controller refuses another key.
    assert!(plan.assemble(kit, &plan.sign(kit, &key(0x72)).unwrap()).is_err());
}

#[test]
fn a_repair_passes_with_the_controller_as_the_recovery_controller() {
    // Shows: the Schnorr sigscheme named for recovery signs a repair: the recovery policy takes its
    // recovery path and comes back naming a fresh Schnorr sigscheme for spending. The coin pays the
    // fee and goes back to the account's address. Every input passes: the recovery policy is
    // changed, so it asks the Schnorr sigscheme about a change. The fresh controller then pays from
    // the same account.
    let scene = behind(0x73);
    let kit = &scene.kit;
    let fresh = open_controller(kit, 0x75, public(0x75));
    let next = Recoverable { spend: fresh.id, recovery: Recovery::Controller(scene.rescuer.id) };
    let policy = scene.controller.recovery_policy(kit, &next).unwrap();
    assert!(policy.changed && policy.answers_change);
    let back = kit.change(scene.account.id, DEPOSIT - FEE);
    let repair = Plan::new(Spend::new(&scene.account, &scene.rescuer, scene.rescuer.state))
        .path(vec![policy])
        .coins(vec![scene.coin.clone()])
        .outputs(vec![back]);
    let rescue = key(0x74);
    let tx = repair.prove(kit, &repair.sign(kit, &rescue).unwrap()).unwrap();
    tx.assert_accepted(&repair.entries());
    assert_eq!(
        tx.inputs[AT_SIGNER].signature_script[..3],
        *CallerRef::new(1, true).unwrap().script()
    );

    // The fresh spend controller pays from the same account.
    let (account, _) = repair.successors(&tx).unwrap();
    let controller = scene.controller.successor(&next, &tx).unwrap();
    controller.check_named_by(kit, &account).unwrap();
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = repair
        .account(account)
        .path(vec![controller.spend_policy(kit).unwrap()])
        .signer(fresh.clone())
        .next_state(Schnorr { key: fresh.state.key })
        .coins(vec![change.clone()])
        .outputs(vec![pay(change.utxo.amount - FEE)]);
    let paid = payment.prove(kit, &payment.sign(kit, &key(0x75)).unwrap()).unwrap();
    paid.assert_accepted(&payment.entries());
}

#[test]
fn a_lower_level_pays_through_its_spend_path_and_repairs_through_its_recovery_path() {
    // Shows: a second level behind the first. The account names a first recovery policy, which
    // names a second one for recovery. The second names one Schnorr sigscheme for spending and
    // another for recovery.
    //
    // The second level's spend controller pays from the account as a fallback: the first level
    // takes its recover entry and comes back as it was, so it asks the second about a spend, and
    // the second answers through its spend entry. It cannot change the first level: a first level
    // that is changed asks about a change, which the second level's spend entry does not answer,
    // and the library says so before anything is signed.
    //
    // The second level's recovery controller repairs the first: both levels take their recover
    // entries, the first comes back naming a fresh Schnorr sigscheme for spending, the second comes
    // back as it was. The inputs stand in the order of the path: the account at input 0, the first
    // level at input 1, the second at input 2, the Schnorr sigscheme at input 3. Every input
    // passes, and the fresh controller then pays from the same account.
    let scene = behind(0x7a);
    let kit = &scene.kit;
    let everyday = open_controller(kit, 0x7d, public(0x7d));
    let names =
        Recoverable { spend: everyday.id, recovery: Recovery::Controller(scene.controller.id) };
    let first = kit.open(0x7b, 2, names);
    let account = kit.open_account(0x7b, first.id);
    let coin = kit.deposit(account.id, 0x7b, DEPOSIT);
    let fresh = open_controller(kit, 0x7c, public(0x7c));
    let next = Recoverable { spend: fresh.id, ..names };
    let second = &scene.controller;
    let back = |value: u64| kit.change(account.id, value);

    // The fallback: the second level's spend controller pays, and nothing above it changes.
    let fallback = Plan::new(Spend::new(&account, &scene.spender, scene.spender.state))
        .path(vec![first.recovery_policy(kit, &names).unwrap(), second.spend_policy(kit).unwrap()])
        .coins(vec![coin.clone()])
        .outputs(vec![pay(DEPOSIT - FEE)]);
    assert_eq!(
        (fallback.account_index(), fallback.policy_indexes(), fallback.signer_index()),
        (0, vec![1, 2], 3)
    );
    let tx = fallback.prove(kit, &fallback.sign(kit, &key(0x7a)).unwrap()).unwrap();
    tx.assert_accepted(&fallback.entries());
    for (index, asked) in [(1, 0), (2, 1), (3, 2)] {
        assert_eq!(
            tx.inputs[index].signature_script[..3],
            *CallerRef::new(asked, false).unwrap().script()
        );
    }
    // The same key over a first level that comes back changed, or over an account that moves.
    let refused = "policy 1 of the path is asked about a change, and its witness answers none";
    let rewriting = fallback
        .clone()
        .path(vec![first.recovery_policy(kit, &next).unwrap(), second.spend_policy(kit).unwrap()])
        .outputs(vec![back(DEPOSIT - FEE)]);
    assert_eq!(rewriting.check(kit).unwrap_err().to_string(), refused);
    assert!(rewriting.sign(kit, &key(0x7a)).is_err());
    let moving = fallback.clone().change_controller(fresh.id);
    assert_eq!(moving.check(kit).unwrap_err().to_string(), refused);

    // The repair: the second level's recovery controller signs, through both recover entries.
    let repair = Plan::new(Spend::new(&account, &scene.rescuer, scene.rescuer.state))
        .path(vec![
            first.recovery_policy(kit, &next).unwrap(),
            second.recovery_policy(kit, &second.state).unwrap(),
        ])
        .coins(vec![coin])
        .outputs(vec![back(DEPOSIT - FEE)]);
    assert_eq!(
        (repair.account_index(), repair.policy_indexes(), repair.signer_index()),
        (0, vec![1, 2], 3)
    );
    let tx = repair.prove(kit, &repair.sign(kit, &key(0x7b)).unwrap()).unwrap();
    let entries = repair.entries();
    assert_eq!(entries.len(), 5);
    tx.assert_accepted(&entries);
    // The account is only spent, the first level is changed, and the second passes that on.
    for (index, asked, changed) in [(1, 0, false), (2, 1, true), (3, 2, true)] {
        assert_eq!(
            tx.inputs[index].signature_script[..3],
            *CallerRef::new(asked, changed).unwrap().script()
        );
    }

    // The first level now names the fresh controller for spending and still names the second for
    // recovery. The fresh controller pays.
    let (account, _) = repair.successors(&tx).unwrap();
    let first = first.successor(&next, &tx).unwrap();
    assert_eq!(first.state, next);
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = Plan::new(Spend::new(&account, &fresh, fresh.state))
        .path(vec![first.spend_policy(kit).unwrap()])
        .coins(vec![change.clone()])
        .outputs(vec![pay(change.utxo.amount - FEE)]);
    assert_eq!(payment.account_index(), 0);
    let paid = payment.prove(kit, &payment.sign(kit, &key(0x7c)).unwrap()).unwrap();
    paid.assert_accepted(&payment.entries());
}

#[test]
fn only_what_opens_the_recovery_path_closes_an_account_behind_a_recovery_policy() {
    // Shows: the spend entry answers no caller that is changed, so the spend controller cannot
    // close the account, and the library says so before anything is signed. The recovery controller
    // closes it: the policy comes back as it was, the account has no successor, and its reserve and
    // its coin leave wherever the signature sends them. A policy that names no recovery controller
    // yet leaves that to the spend controller.
    let scene = behind(0x7a);
    let kit = &scene.kit;
    let everything = vec![pay(RESERVE + DEPOSIT - FEE)];
    let spending = Plan::new(Spend::new(&scene.account, &scene.spender, scene.spender.state))
        .path(vec![scene.controller.spend_policy(kit).unwrap()])
        .close()
        .coins(vec![scene.coin.clone()])
        .outputs(everything.clone());
    assert_eq!(
        spending.check(kit).unwrap_err().to_string(),
        "policy 0 of the path is asked about a change, and its witness answers none"
    );

    let policy = scene.controller.recovery_policy(kit, &scene.controller.state).unwrap();
    assert!(!policy.changed && policy.answers_change);
    let closing = spending
        .path(vec![policy])
        .signer(scene.rescuer.clone())
        .next_state(Schnorr { key: scene.rescuer.state.key });
    let tx = closing.prove(kit, &closing.sign(kit, &key(0x7b)).unwrap()).unwrap();
    let entries = closing.entries();
    tx.assert_accepted(&entries);
    scene.account.check_closed(&tx, &entries, 0).unwrap();
    assert_eq!(tx.outputs.len(), 3);
    assert_eq!(
        tx.outputs[closing.output_index(closing.first_output()).unwrap()].value,
        RESERVE + DEPOSIT - FEE
    );
    let controller = scene.controller.successor(&scene.controller.state, &tx).unwrap();
    assert_eq!(controller.state, scene.controller.state);

    // No recovery controller yet: the spend controller takes the recovery path, and closes.
    let spender = open_controller(kit, 0x7c, public(0x7c));
    let names = Recoverable { spend: spender.id, recovery: Recovery::NotYet };
    let controller = kit.open(0x7c, 2, names);
    let account = kit.open_account(0x7d, controller.id);
    let coin = kit.deposit(account.id, 0x7d, DEPOSIT);
    let closing = Plan::new(Spend::new(&account, &spender, spender.state))
        .path(vec![controller.recovery_policy(kit, &names).unwrap()])
        .close()
        .coins(vec![coin])
        .outputs(everything);
    let tx = closing.prove(kit, &closing.sign(kit, &key(0x7c)).unwrap()).unwrap();
    tx.assert_accepted(&closing.entries());
    account.check_closed(&tx, &closing.entries(), 0).unwrap();
}

/// Where the Schnorr sigscheme stands behind one policy.
const AT_SIGNER: usize = 2;
