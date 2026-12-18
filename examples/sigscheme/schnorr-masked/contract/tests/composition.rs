//! The masked Schnorr sigscheme behind a recovery policy of kaa-examples-policy-recovery-contract,
//! in either of its two slots.
//!
//! A recovery policy holds no key. It names a spend controller and a recovery controller and is
//! spent only beside one of them. Here a masked Schnorr sigscheme stands in a slot: the account at
//! input 0, the recovery policy at input 1 on the path, the masked Schnorr sigscheme at input 2,
//! and the coin at input 3. Both libraries work through one kit over the apps of both.
//!
//! These tests sit in a file of their own because they depend on the recovery policy's script. The
//! witness of each controller starts with the reference to the input before it: the account asks
//! the recovery policy, and the recovery policy asks the masked Schnorr sigscheme. Every key is a
//! public test value, and every input runs in Rusty Kaspa's script engine. Nothing is submitted
//! anywhere.

use kaa_core_account::{
    Account,
    AccountOperation::{ChangeController, Keep},
    CallerRef,
};
use kaa_devkit_argent::{Error as DevkitError, Kit, LiveExt, Spend};
use kaa_devkit_wallet::{Coin, Live, Policy, TransactionExt};
use kaa_examples_policy_recovery_contract::{Recovery, RecoveryPolicy, RecoveryPolicyExt};
use kaa_examples_policy_recovery_testing::scripts as recovery_scripts;
use kaa_examples_sigscheme_schnorr_masked_contract::SchnorrMasked;
use kaa_examples_sigscheme_schnorr_masked_testing::*;
use kaa_testing::Measurement;
use kaspa_consensus_core::tx::TransactionOutput;

/// The kit over this crate's app and the recovery crate's, which both libraries work through.
fn kit_with_recovery() -> Kit<'static> {
    Kit::new(&[scripts(), recovery_scripts()]).unwrap()
}

/// A recovery policy that names `spend` and `recovery`, opened and verified, and an account that
/// names it with one coin of 10 KAS.
struct Scene {
    kit: Kit<'static>,
    controller: Live<RecoveryPolicy>,
    account: Live<Account>,
    coin: Coin,
    spender: Live<SchnorrMasked>,
    recoverer: Live<SchnorrMasked>,
}

fn scene() -> Scene {
    let kit = kit_with_recovery();
    let spender = open_controller(&kit, 0x30, SPEND_KEY);
    let recoverer = open_controller(&kit, 0x40, RECOVERY_KEY);
    let state = RecoveryPolicy { spend: spender.id, recovery: Recovery::Controller(recoverer.id) };
    let controller = kit.open(0x50, 2, state);
    let account = kit.open_account(0x51, controller.id);
    let coin = kit.deposit(account.id, 0x52, 10 * KAS);
    Scene { kit, controller, account, coin, spender, recoverer }
}

/// A spend of `coin` with `policy` between the account and `sigscheme`, which installs the
/// commitment of `next`.
fn through(
    account: &Live<Account>,
    policy: Policy,
    sigscheme: &Live<SchnorrMasked>,
    next: Key,
    coin: Coin,
    outputs: Vec<TransactionOutput>,
) -> Plan {
    Plan::new(Spend::new(account, sigscheme, next.state()).path(vec![policy]).coins(vec![coin]))
        .outputs(outputs)
}

/// A payment of 6 KAS from `coin` with the rest less the fee back at the account's address.
fn payment_outputs(kit: &Kit<'_>, account: &Live<Account>, coin: &Coin) -> Vec<TransactionOutput> {
    vec![pay(6 * KAS), kit.change(account.id, coin.utxo.amount - 6 * KAS - FEE)]
}

#[test]
fn a_payment_passes_with_the_controller_as_the_spend_controller() {
    // Shows: the account names a recovery policy, which names this controller for spending. The key
    // signs a payment with four inputs: the account, the recovery policy on its spend path, this
    // controller and the coin. Every input passes under the budget the library commits. The account
    // and the recovery policy come back as they were, and this controller holds the next
    // commitment.
    let scene = scene();
    let kit = &scene.kit;
    let policy = scene.controller.on_spend_path(kit).unwrap();
    assert!(!policy.changed && !policy.answers_change);
    let plan = through(
        &scene.account,
        policy,
        &scene.spender,
        Key(0x32),
        scene.coin.clone(),
        payment_outputs(kit, &scene.account, &scene.coin),
    );
    assert_eq!(plan.sigscheme_index(), 2);
    let tx = signed(kit, &plan, SPEND_KEY);
    let entries = plan.entries();
    tx.assert_accepted(&entries);
    let measured = Measurement::take(&tx, &entries).unwrap();
    measured.check_relay_fee().unwrap();
    println!(
        "payment behind a recovery policy: {} inputs, {} outputs, {} bytes, script units {:?}",
        measured.inputs, measured.outputs, measured.estimated_tx_bytes, measured.script_units
    );

    let (account, spender) = plan.successors(&tx).unwrap();
    assert_eq!(account.state, scene.account.state);
    assert_eq!(spender.state, Key(0x32).state());
    let controller = scene.controller.successor(&scene.controller.state, &tx).unwrap();
    assert_eq!(
        controller.coin.utxo.script_public_key,
        scene.controller.coin.utxo.script_public_key
    );

    // The key that spends cannot move the account. The library refuses to sign it and says why: the
    // account is changed, and the recovery policy's spend entry answers no caller that is changed.
    // With the account's successor naming another controller, the key signs exactly that
    // transaction all the same, and the scripts refuse.
    let moving = through(
        &scene.account,
        scene.controller.on_spend_path(kit).unwrap(),
        &scene.spender,
        Key(0x32),
        scene.coin.clone(),
        payment_outputs(kit, &scene.account, &scene.coin),
    )
    .change_controller(scene.spender.id);
    assert_refused!(moving.signing_hash(kit), DevkitError::PolicyAnswersNoChange(0));
    let m = moving.unsigned(kit).unwrap().signing_hash(&moving.entries(), 2).unwrap();
    assert!(moving.assemble(kit, &SPEND_KEY.signed(&m)).is_err());
    // The same transaction by hand: the account's witness names the other controller, and the key
    // signs it. With the reference to the account in the recovery policy's witness, which says the
    // account is changed, only the recovery policy refuses. With a reference that says the account
    // is only spent, the recovery policy passes and the account refuses: that reference is not the
    // one to it.
    for (caller_ref, refuses) in [(CHANGED, 1), (ONLY_SPENT, 0)] {
        let policy = &moving.path[0];
        let (mut by_hand, entries) = Layout {
            inputs: vec![
                Input::account(&scene.account, ChangeController(scene.spender.id)),
                Input {
                    coin: policy.coin.clone(),
                    signature_script: policy.signature_script(&caller_ref),
                },
                Input::unsigned(scene.spender.coin.clone()),
                Input::address(scene.account.id, scene.coin.clone()),
            ],
            outputs: moving.unsigned(kit).unwrap().outputs,
        }
        .build();
        sign_controller_asked(
            kit,
            &mut by_hand,
            &entries,
            2,
            &scene.spender.state,
            SPEND_KEY,
            &Key(0x32).state(),
            &FROM_POLICY,
        );
        assert_eq!(by_hand.signing_hash(&entries, 2).unwrap(), m);
        by_hand.assert_refused_by(&entries, &[refuses]);
    }
}

#[test]
fn a_repair_passes_with_the_controller_as_the_recovery_controller() {
    // Shows: the recovery policy names this controller for recovery. Its key signs a repair: the
    // account, the recovery policy on its recovery path coming back naming a fresh spend
    // controller, this controller, and the coin, which pays the fee. Every input passes. The fresh
    // spend controller, another masked Schnorr sigscheme, then pays through the recovery policy,
    // and the one it replaced opens nothing.
    let scene = scene();
    let kit = &scene.kit;
    let fresh = open_controller(kit, 0x60, Key(0x61));
    let names =
        RecoveryPolicy { spend: fresh.id, recovery: Recovery::Controller(scene.recoverer.id) };
    let policy = scene.controller.on_recovery_path(kit, &names).unwrap();
    assert!(policy.changed && policy.answers_change);
    let fee_only = vec![kit.change(scene.account.id, scene.coin.utxo.amount - FEE)];
    let repair =
        through(&scene.account, policy, &scene.recoverer, Key(0x42), scene.coin.clone(), fee_only);
    let tx = signed(kit, &repair, RECOVERY_KEY);
    let entries = repair.entries();
    tx.assert_accepted(&entries);
    let measured = Measurement::take(&tx, &entries).unwrap();
    measured.check_relay_fee().unwrap();
    println!(
        "repair by this controller as the recovery controller: {} inputs, {} outputs, {} bytes, script units {:?}",
        measured.inputs, measured.outputs, measured.estimated_tx_bytes, measured.script_units
    );

    let (account, recoverer) = repair.successors(&tx).unwrap();
    assert_eq!(recoverer.state, Key(0x42).state());
    let controller = scene.controller.successor(&names, &tx).unwrap();
    controller.check(kit).unwrap();

    // The fresh spend controller pays from the same account.
    let coin = Coin::from_output(&tx, 3).unwrap();
    let policy = controller.on_spend_path(kit).unwrap();
    let outputs = payment_outputs(kit, &account, &coin);
    let payment =
        through(&account, policy.clone(), &fresh, Key(0x62), coin.clone(), outputs.clone());
    let paid = signed(kit, &payment, Key(0x61));
    paid.assert_accepted(&payment.entries());

    // The library refuses to sign the same payment for the spend controller it replaced: the
    // `Policy` the recovery policy hands out asks for the fresh one. Signed by hand, the recovery
    // policy refuses: it no longer names that one.
    let old = through(&account, policy, &scene.spender, Key(0x32), coin, outputs);
    assert_refused!(old.signing_hash(kit), DevkitError::PolicyAsksElsewhere(0));
    let (mut by_hand, entries) = Layout {
        inputs: vec![
            Input::account(&account, Keep),
            Input {
                coin: old.path[0].coin.clone(),
                signature_script: old.path[0].signature_script(&caller_at(0, false)),
            },
            Input::unsigned(scene.spender.coin.clone()),
            Input::address(account.id, old.coins[0].clone()),
        ],
        outputs: old.unsigned(kit).unwrap().outputs,
    }
    .build();
    sign_controller_asked(
        kit,
        &mut by_hand,
        &entries,
        2,
        &scene.spender.state,
        SPEND_KEY,
        &Key(0x32).state(),
        &FROM_POLICY,
    );
    by_hand.assert_refused_by(&entries, &[1]);
}

const SPEND_KEY: Key = Key(0x31);
const RECOVERY_KEY: Key = Key(0x41);

/// The reference to a recovery policy at input 1 that is only spent: what the witness of the
/// controller it asks starts with.
const FROM_POLICY: CallerRef = CallerRef::new(1, false).unwrap();
