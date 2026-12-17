//! The Schnorr sigscheme in a slot of a recovery policy.
//!
//! kaa-examples-policy-recovery is a dev-dependency here. Its controller is a policy: it holds no
//! key, names a spend controller and a recovery controller, and is spent only beside one of them.
//! Its library hands it out as a `Policy`, on its spend path or on its recovery path, and this
//! library lays the policy between the account and the Schnorr sigscheme that signs. Neither
//! library knows the other. Each builds a kit of its own over the same apps.
//!
//! The layout is the one this library builds: the account at input 0, the recovery policy at
//! input 1, the Schnorr sigscheme that signs at input 2, the coin at input 3. The witness of each
//! controller starts with the request of the input before it: the account asks the recovery policy,
//! and the recovery policy asks the Schnorr sigscheme. With a second recovery policy in the first
//! one's recovery slot the path has two policies, in that order. These tests sit in a file of their
//! own because they depend on the recovery policy's script.
//!
//! Every transaction runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node. Every key is a public test value.

mod common;

use std::sync::OnceLock;

use argent_runtime::InputSigScript;
use common::*;
use kaa_core_account::Request;
use kaa_devkit_argent::{Compiled, Controller, Kit};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh};
use kaa_examples_policy_recovery::{self as recovery, Recoverable, RecoverableState, Recovery};
use kaa_examples_sigscheme_schnorr::{Schnorr, SchnorrState, Spend};
use kaspa_consensus_core::tx::TransactionOutput;

/// Where the Schnorr sigscheme stands behind one policy.
const AT_SIGNER: usize = 2;

fn recovery_scripts() -> &'static Compiled {
    static BUILT: OnceLock<Compiled> = OnceLock::new();
    BUILT.get_or_init(|| {
        recovery::Recoverable::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap()
    })
}

/// One kit of each library over the same apps: the framework's two, the recovery policy, and the
/// Schnorr sigscheme.
struct Kits {
    rec: Kit<'static>,
    schnorr: Kit<'static>,
}

fn kits() -> Kits {
    Kits {
        rec: recovery_scripts().kit(&[&scripts().artifact]).unwrap(),
        schnorr: scripts().kit(&[&recovery_scripts().artifact]).unwrap(),
    }
}

/// An account behind a recovery policy that names one Schnorr sigscheme to spend and another to
/// recover. It holds one coin.
struct Behind {
    kits: Kits,
    spender: Schnorr,
    rescuer: Schnorr,
    controller: Recoverable,
    account: AccountCoin,
    coin: Coin,
}

fn behind(tag: u8) -> Behind {
    let kits = kits();
    let spender = open_controller(&kits.schnorr, tag, public(tag));
    let rescuer = open_controller(&kits.schnorr, tag + 1, public(tag + 1));
    let names = RecoverableState { spend: spender.id, recovery: Recovery::Controller(rescuer.id) };
    let opening = Recoverable::genesis(
        &kits.rec,
        &Coin::funding(tag, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        &names,
        RESERVE,
        &[],
    )
    .unwrap();
    let controller = Recoverable::verify_genesis(&opening, &kits.rec, &names).unwrap();
    let account = open_account_naming(&kits.schnorr, tag, controller.id);
    let coin = kits.schnorr.deposit(account.id, tag, DEPOSIT);
    Behind { kits, spender, rescuer, controller, account, coin }
}

#[test]
fn a_payment_passes_with_the_controller_as_the_spend_controller() {
    // Shows: the Schnorr sigscheme signs a payment from behind a recovery policy on its spend path.
    // Every input passes. The recovery policy's witness holds the account's request and nothing of
    // the signature, and in the builder's order the Schnorr sigscheme comes back at the output of
    // its own index, input 2.
    let scene = behind(0x71);
    let kits = &scene.kits;
    let policy = scene.controller.spend_policy(&kits.rec).unwrap();
    assert!(!policy.changed && !policy.answers_change);
    let plan = Plan {
        spend: Spend {
            account: scene.account.clone(),
            path: vec![policy],
            signer: scene.spender.clone(),
            next_controller: None,
            close: false,
            next: SchnorrState { key: scene.spender.state.key },
            coins: vec![scene.coin.clone()],
            transfers: vec![],
        },
        outputs: vec![paid_out(DEPOSIT - FEE)],
        lock_time: 0,
        output_order: vec![],
    };
    assert_eq!(plan.signer_index(), AT_SIGNER);
    let tx = plan.prove(&kits.schnorr, &plan.sign(&kits.schnorr, &key(0x71)).unwrap()).unwrap();
    let entries = plan.entries();
    assert_eq!(entries.len(), 4);
    tx.assert_accepted(&entries);
    let request = scene.account.account.request(0, scene.account.account.controller).unwrap();
    assert_eq!(
        tx.inputs[AT_CONTROLLER].signature_script,
        Recoverable::unlock_spend(&kits.rec, &scene.controller.state, &request).unwrap()
    );
    // The Schnorr sigscheme's witness starts with the recovery policy's request: input 1, a spend.
    assert_eq!(
        tx.inputs[AT_SIGNER].signature_script[..3],
        *Request::new(1, false).unwrap().script()
    );
    let (account, spender) = plan.successors(&tx).unwrap();
    assert_eq!(account.account, scene.account.account);
    assert_eq!(spender.state, scene.spender.state);

    // The recovery key's signature over the same payment opens nothing: the recovery policy asks
    // for the spend controller, and that controller refuses another key.
    assert!(plan.assemble(&kits.schnorr, &plan.sign(&kits.schnorr, &key(0x72)).unwrap()).is_err());
}

#[test]
fn a_repair_passes_with_the_controller_as_the_recovery_controller() {
    // Shows: the Schnorr sigscheme named for recovery signs a repair: the recovery policy takes its
    // recovery path and comes back naming a fresh Schnorr sigscheme for spending. The coin pays the
    // fee and goes back to the account's address. Every input passes: the recovery policy is
    // changed, so it asks the Schnorr sigscheme about a change. The fresh controller then pays from
    // the same account.
    let scene = behind(0x73);
    let kits = &scene.kits;
    let fresh = open_controller(&kits.schnorr, 0x75, public(0x75));
    let next =
        RecoverableState { spend: fresh.id, recovery: Recovery::Controller(scene.rescuer.id) };
    let policy = scene.controller.recovery_policy(&kits.rec, &next).unwrap();
    assert!(policy.changed && policy.answers_change);
    let back = TransactionOutput::new(
        DEPOSIT - FEE,
        kits.schnorr.framework.address(scene.account.id).unwrap().script_public_key(),
    );
    let repair = Plan {
        spend: Spend {
            account: scene.account.clone(),
            path: vec![policy],
            signer: scene.rescuer.clone(),
            next_controller: None,
            close: false,
            next: SchnorrState { key: scene.rescuer.state.key },
            coins: vec![scene.coin.clone()],
            transfers: vec![],
        },
        outputs: vec![back],
        lock_time: 0,
        output_order: vec![],
    };
    let rescue = key(0x74);
    let tx = repair.prove(&kits.schnorr, &repair.sign(&kits.schnorr, &rescue).unwrap()).unwrap();
    tx.assert_accepted(&repair.entries());
    assert_eq!(
        tx.inputs[AT_SIGNER].signature_script[..3],
        *Request::new(1, true).unwrap().script()
    );

    // The fresh spend controller pays from the same account.
    let (account, _) = repair.successors(&tx).unwrap();
    let controller = scene.controller.successor(&next, &tx, AT_CONTROLLER).unwrap();
    controller.check_named_by(&kits.rec, &account).unwrap();
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = repair
        .account(account)
        .path(vec![controller.spend_policy(&kits.rec).unwrap()])
        .signer(fresh.clone())
        .next(SchnorrState { key: fresh.state.key })
        .coins(vec![change.clone()])
        .outputs(vec![paid_out(change.utxo.amount - FEE)]);
    let paid =
        payment.prove(&kits.schnorr, &payment.sign(&kits.schnorr, &key(0x75)).unwrap()).unwrap();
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
    let kits = &scene.kits;
    let everyday = open_controller(&kits.schnorr, 0x7d, public(0x7d));
    let names = RecoverableState {
        spend: everyday.id,
        recovery: Recovery::Controller(scene.controller.id),
    };
    let opening = Recoverable::genesis(
        &kits.rec,
        &Coin::funding(0x7b, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        &names,
        RESERVE,
        &[],
    )
    .unwrap();
    let first = Recoverable::verify_genesis(&opening, &kits.rec, &names).unwrap();
    let account = open_account_naming(&kits.schnorr, 0x7b, first.id);
    let coin = kits.schnorr.deposit(account.id, 0x7b, DEPOSIT);
    let fresh = open_controller(&kits.schnorr, 0x7c, public(0x7c));
    let next = RecoverableState { spend: fresh.id, ..names };
    let second = &scene.controller;
    let back = |value: u64| {
        TransactionOutput::new(
            value,
            kits.schnorr.framework.address(account.id).unwrap().script_public_key(),
        )
    };

    // The fallback: the second level's spend controller pays, and nothing above it changes.
    let fallback = Plan::new(account.clone().spend(scene.spender.clone(), scene.spender.state))
        .path(vec![
            first.recovery_policy(&kits.rec, &names).unwrap(),
            second.spend_policy(&kits.rec).unwrap(),
        ])
        .coins(vec![coin.clone()])
        .outputs(vec![paid_out(DEPOSIT - FEE)]);
    assert_eq!(
        (fallback.account_index(), fallback.policy_indexes(), fallback.signer_index()),
        (0, vec![1, 2], 3)
    );
    let tx =
        fallback.prove(&kits.schnorr, &fallback.sign(&kits.schnorr, &key(0x7a)).unwrap()).unwrap();
    tx.assert_accepted(&fallback.entries());
    for (index, asked) in [(1, 0), (2, 1), (3, 2)] {
        assert_eq!(
            tx.inputs[index].signature_script[..3],
            *Request::new(asked, false).unwrap().script()
        );
    }
    // The same key over a first level that comes back changed, or over an account that moves.
    let refused = "policy 1 of the path is asked about a change, and its witness answers none";
    let rewriting = fallback
        .clone()
        .path(vec![
            first.recovery_policy(&kits.rec, &next).unwrap(),
            second.spend_policy(&kits.rec).unwrap(),
        ])
        .outputs(vec![back(DEPOSIT - FEE)]);
    assert_eq!(rewriting.check(&kits.schnorr).unwrap_err().to_string(), refused);
    assert!(rewriting.sign(&kits.schnorr, &key(0x7a)).is_err());
    let moving = fallback.clone().next_controller(Some(fresh.id));
    assert_eq!(moving.check(&kits.schnorr).unwrap_err().to_string(), refused);

    // The repair: the second level's recovery controller signs, through both recover entries.
    let repair = Plan::new(account.spend(scene.rescuer.clone(), scene.rescuer.state))
        .path(vec![
            first.recovery_policy(&kits.rec, &next).unwrap(),
            second.recovery_policy(&kits.rec, &second.state).unwrap(),
        ])
        .coins(vec![coin])
        .outputs(vec![back(DEPOSIT - FEE)]);
    assert_eq!(
        (repair.account_index(), repair.policy_indexes(), repair.signer_index()),
        (0, vec![1, 2], 3)
    );
    let tx = repair.prove(&kits.schnorr, &repair.sign(&kits.schnorr, &key(0x7b)).unwrap()).unwrap();
    let entries = repair.entries();
    assert_eq!(entries.len(), 5);
    tx.assert_accepted(&entries);
    // The account is only spent, the first level is changed, and the second passes that on.
    for (index, asked, changed) in [(1, 0, false), (2, 1, true), (3, 2, true)] {
        assert_eq!(
            tx.inputs[index].signature_script[..3],
            *Request::new(asked, changed).unwrap().script()
        );
    }

    // The first level now names the fresh controller for spending and still names the second for
    // recovery. The fresh controller pays.
    let (account, _) = repair.successors(&tx).unwrap();
    let first = first.successor(&next, &tx, repair.policy_indexes()[0]).unwrap();
    assert_eq!(first.state, next);
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = Plan::new(account.spend(fresh.clone(), fresh.state))
        .path(vec![first.spend_policy(&kits.rec).unwrap()])
        .coins(vec![change.clone()])
        .outputs(vec![paid_out(change.utxo.amount - FEE)]);
    assert_eq!(payment.account_index(), 0);
    let paid =
        payment.prove(&kits.schnorr, &payment.sign(&kits.schnorr, &key(0x7c)).unwrap()).unwrap();
    paid.assert_accepted(&payment.entries());
}

#[test]
fn only_what_opens_the_recovery_path_closes_an_account_behind_a_recovery_policy() {
    // Shows: the spend entry answers no caller that is changed, so the spend controller cannot
    // close the account, and the library says so before anything is signed. The recovery
    // controller closes it: the policy comes back as it was, the account has no successor, and
    // its reserve and its coin leave wherever the signature sends them. A policy that names no
    // recovery controller yet leaves that to the spend controller.
    let scene = behind(0x7a);
    let kits = &scene.kits;
    let everything = vec![paid_out(RESERVE + DEPOSIT - FEE)];
    let spending = Plan {
        spend: Spend {
            account: scene.account.clone(),
            path: vec![scene.controller.spend_policy(&kits.rec).unwrap()],
            signer: scene.spender.clone(),
            next_controller: None,
            close: true,
            next: SchnorrState { key: scene.spender.state.key },
            coins: vec![scene.coin.clone()],
            transfers: vec![],
        },
        outputs: everything.clone(),
        lock_time: 0,
        output_order: vec![],
    };
    assert_eq!(
        spending.check(&kits.schnorr).unwrap_err().to_string(),
        "policy 0 of the path is asked about a change, and its witness answers none"
    );

    let policy = scene.controller.recovery_policy(&kits.rec, &scene.controller.state).unwrap();
    assert!(!policy.changed && policy.answers_change);
    let closing = spending
        .path(vec![policy])
        .signer(scene.rescuer.clone())
        .next(SchnorrState { key: scene.rescuer.state.key });
    let tx =
        closing.prove(&kits.schnorr, &closing.sign(&kits.schnorr, &key(0x7b)).unwrap()).unwrap();
    let entries = closing.entries();
    tx.assert_accepted(&entries);
    scene.account.check_closed(&tx, &entries, 0).unwrap();
    assert_eq!(tx.outputs.len(), 3);
    assert_eq!(
        tx.outputs[closing.output_index(closing.first_output()).unwrap()].value,
        RESERVE + DEPOSIT - FEE
    );
    let controller =
        scene.controller.successor(&scene.controller.state, &tx, AT_CONTROLLER).unwrap();
    assert_eq!(controller.state, scene.controller.state);

    // No recovery controller yet: the spend controller takes the recovery path, and closes.
    let kits = self::kits();
    let spender = open_controller(&kits.schnorr, 0x7c, public(0x7c));
    let names = RecoverableState { spend: spender.id, recovery: Recovery::NotYet };
    let opening = Recoverable::genesis(
        &kits.rec,
        &Coin::funding(0x7c, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        &names,
        RESERVE,
        &[],
    )
    .unwrap();
    let controller = Recoverable::verify_genesis(&opening, &kits.rec, &names).unwrap();
    let account = open_account_naming(&kits.schnorr, 0x7d, controller.id);
    let coin = kits.schnorr.deposit(account.id, 0x7d, DEPOSIT);
    let closing = Plan {
        spend: Spend {
            account: account.clone(),
            path: vec![controller.recovery_policy(&kits.rec, &names).unwrap()],
            signer: spender.clone(),
            next_controller: None,
            close: true,
            next: SchnorrState { key: spender.state.key },
            coins: vec![coin],
            transfers: vec![],
        },
        outputs: everything,
        lock_time: 0,
        output_order: vec![],
    };
    let tx =
        closing.prove(&kits.schnorr, &closing.sign(&kits.schnorr, &key(0x7c)).unwrap()).unwrap();
    tx.assert_accepted(&closing.entries());
    account.check_closed(&tx, &closing.entries(), 0).unwrap();
}
