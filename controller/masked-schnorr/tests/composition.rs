//! The masked Schnorr controller behind a recoverable controller of
//! kaa-controller-recoverable, in either of its two slots.
//!
//! A recoverable controller holds no key. It names a spend controller and
//! a recovery controller and is spent only beside one of them. Here a
//! masked Schnorr controller stands in a slot: the account at input 0, the
//! recoverable controller at input 1 as a step on the path, the masked
//! Schnorr controller at input 2, and the asset at input 3. Each library
//! takes a kit of its own over the same apps. The recoverable package is
//! a dev-dependency of this one, and its library knows nothing of this
//! package.
//!
//! These tests sit in a file of their own because they depend on the
//! recoverable controller's script, whose spend path holds the input
//! right before it, where the account stands. This library puts the
//! account at input 0, except in a repair through a lower level, which
//! stands in front of the account
//! (`a_repair_through_a_lower_level_passes`). Every key is a public test
//! value, and every input runs in Rusty Kaspa's script engine. Nothing is
//! submitted anywhere.

mod common;

use std::sync::OnceLock;

use common::*;
use kaa_account::{spend::signing_hash, vm::Measurement};
use kaa_controller_masked_schnorr::{
    Account, Coin, Controller, Kit, MaskedSchnorrController, MaskedSchnorrState, Output, Spend, Step,
};
use kaa_controller_recoverable::{self as recoverable, Recoverable, RecoverableState};

fn recoverable_scripts() -> &'static recoverable::Scripts {
    static BUILT: OnceLock<recoverable::Scripts> = OnceLock::new();
    BUILT.get_or_init(|| recoverable::Scripts::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// One kit of each library over the same apps: the framework's two, the
/// recoverable package's two and this package's one.
struct Kits {
    masked: Kit<'static>,
    rec: Kit<'static>,
}

fn kits() -> Kits {
    Kits {
        masked: scripts().kit(framework(), &recoverable_scripts().apps()).unwrap(),
        rec: recoverable_scripts().kit(framework(), &scripts().apps()).unwrap(),
    }
}

/// A recoverable controller that names `spend` and `recovery`, opened and
/// verified, and an account that names it with one asset of 10 KAS.
struct Scene {
    kits: Kits,
    controller: Recoverable,
    account: Account,
    asset: Coin,
    spender: MaskedSchnorrController,
    recoverer: MaskedSchnorrController,
}

const SPEND_KEY: Key = Key(0x31);
const RECOVERY_KEY: Key = Key(0x41);

fn scene() -> Scene {
    let kits = kits();
    let spender = open_controller(&kits.masked, 0x30, SPEND_KEY);
    let recoverer = open_controller(&kits.masked, 0x40, RECOVERY_KEY);
    let state = RecoverableState { spend: spender.id, recovery: recoverer.id };
    let tx = Recoverable::genesis(&kits.rec, &funding(0x50, 2, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    let controller = Recoverable::verify_genesis(&tx, &kits.rec, &state).unwrap();
    let account = open_account_naming(&kits.masked, 0x51, controller.id);
    let asset = deposit(&kits.masked, account.id, 0x52, 10 * KAS);
    Scene { kits, controller, account, asset, spender, recoverer }
}

/// A spend of `asset` with `step` between the account and `signer`, which
/// installs the commitment of `next`.
fn through(account: &Account, step: Step, signer: &MaskedSchnorrController, next: Key, asset: Coin, outputs: Vec<Output>) -> Spend {
    Spend {
        account: account.clone(),
        path: vec![step],
        repair: false,
        signer: signer.clone(),
        next_controller: None,
        next: MaskedSchnorrState { commitment: next.commitment() },
        assets: vec![asset],
        outputs,
        transfers: vec![],
        lock_time: 0,
        beside: vec![],
    }
}

/// A payment of 6 KAS from `asset` with the rest less the fee back at the
/// account's address.
fn payment_outputs(kit: &Kit<'_>, account: &Account, asset: &Coin) -> Vec<Output> {
    vec![pay(6 * KAS), change(kit, account.id, asset.utxo.amount - 6 * KAS - FEE)]
}

#[test]
fn as_the_spend_controller_of_a_recoverable_controller_a_payment_passes() {
    // Shows: the account names a recoverable controller, which names this
    // controller for spending. The key signs a payment with four inputs:
    // the account, the recoverable controller on its spend path, this
    // controller and the asset. Every input passes under the budget the
    // library commits. The account and the recoverable controller come
    // back as they were, and this controller holds the next commitment.
    let scene = scene();
    let kit = &scene.kits.masked;
    let step = scene.controller.spend_step(&scene.kits.rec).unwrap();
    assert!(!step.changed());
    let plan = through(
        &scene.account,
        step,
        &scene.spender,
        Key(0x32),
        scene.asset.clone(),
        payment_outputs(kit, &scene.account, &scene.asset),
    );
    assert_eq!(plan.signer_index(), 2);
    let tx = signed(kit, &plan, SPEND_KEY);
    let entries = plan.entries();
    assert_accepted(&tx, &entries);
    let measured = Measurement::take(&tx, &entries).unwrap();
    measured.check_relay_fee().unwrap();
    println!(
        "payment behind a recoverable controller: {} inputs, {} outputs, {} bytes, script units {:?}",
        measured.inputs, measured.outputs, measured.estimated_tx_bytes, measured.script_units
    );

    let (account, spender) = plan.successors(&tx).unwrap();
    assert_eq!(account.state, scene.account.state);
    assert_eq!(spender.state, Key(0x32).state());
    let controller = scene.controller.successor(&scene.controller.state, &tx, 1).unwrap();
    assert_eq!(controller.coin.utxo.script_public_key, scene.controller.coin.utxo.script_public_key);

    // The key that spends cannot move the account. The library refuses to
    // sign it and says why: the recoverable controller's spend path holds
    // the input before it, where the account stands. With the account's
    // successor naming another controller, the key signs exactly that
    // transaction all the same, and the recoverable controller refuses.
    let mut moving = through(
        &scene.account,
        scene.controller.spend_step(&scene.kits.rec).unwrap(),
        &scene.spender,
        Key(0x32),
        scene.asset.clone(),
        payment_outputs(kit, &scene.account, &scene.asset),
    );
    moving.next_controller = Some(scene.spender.id);
    let refusal = moving.signing_hash(kit).unwrap_err().to_string();
    assert_eq!(refusal, "the step at input 1 holds the input before it, and that input does not come back with its script");
    let m = signing_hash(&moving.unsigned(kit).unwrap(), &moving.entries(), 2).unwrap();
    assert!(moving.assemble(kit, &SPEND_KEY.signed(&m)).is_err());
    // The same transaction by hand: the account's witness names the
    // other controller, and the key signs it. Only the recoverable
    // controller refuses.
    let (mut by_hand, entries) = Layout {
        inputs: vec![
            Extra::account(kit, &scene.account, scene.spender.id.as_bytes()),
            Extra { coin: moving.path[0].coin.clone(), unlock: moving.path[0].unlock.clone() },
            Extra::unsigned(scene.spender.coin.clone()),
            Extra::asset(kit, scene.account.id, scene.asset.clone()),
        ],
        outputs: moving.unsigned(kit).unwrap().outputs,
    }
    .build();
    sign_controller(kit, &mut by_hand, &entries, 2, &scene.spender.state, SPEND_KEY, &Key(0x32).state());
    assert_eq!(signing_hash(&by_hand, &entries, 2).unwrap(), m);
    assert_refused_by(&by_hand, &entries, &[1]);
}

#[test]
fn as_the_recovery_controller_of_a_recoverable_controller_a_repair_passes() {
    // Shows: the recoverable controller names this controller for
    // recovery. Its key signs a repair: the account, the recoverable
    // controller on its recovery path coming back naming a fresh spend
    // controller, this controller, and the asset, which pays the fee.
    // Every input passes. The fresh spend controller, another masked
    // Schnorr controller, then pays through the recoverable controller,
    // and the one it replaced opens nothing. The library signs the changed
    // step only in a spend that says it is a repair.
    let scene = scene();
    let kit = &scene.kits.masked;
    let fresh = open_controller(kit, 0x60, Key(0x61));
    let names = RecoverableState { spend: fresh.id, recovery: scene.recoverer.id };
    let step = scene.controller.recovery_step(&scene.kits.rec, &names).unwrap();
    assert!(step.changed());
    let fee_only = vec![change(kit, scene.account.id, scene.asset.utxo.amount - FEE)];
    let repair = Spend { repair: true, ..through(&scene.account, step, &scene.recoverer, Key(0x42), scene.asset.clone(), fee_only) };
    let unsaid = Spend { repair: false, ..repair.clone() }.signing_hash(kit).unwrap_err().to_string();
    assert_eq!(unsaid, "a step comes back changed, and the spend does not say it is a repair");
    let tx = signed(kit, &repair, RECOVERY_KEY);
    let entries = repair.entries();
    assert_accepted(&tx, &entries);
    let measured = Measurement::take(&tx, &entries).unwrap();
    measured.check_relay_fee().unwrap();
    println!(
        "repair by this controller as the recovery controller: {} inputs, {} outputs, {} bytes, script units {:?}",
        measured.inputs, measured.outputs, measured.estimated_tx_bytes, measured.script_units
    );

    let (account, recoverer) = repair.successors(&tx).unwrap();
    assert_eq!(recoverer.state, Key(0x42).state());
    let controller = scene.controller.successor(&names, &tx, 1).unwrap();
    controller.check(&scene.kits.rec).unwrap();

    // The fresh spend controller pays from the same account.
    let asset = Coin::from_output(&tx, 3).unwrap();
    let step = controller.spend_step(&scene.kits.rec).unwrap();
    let outputs = payment_outputs(kit, &account, &asset);
    let payment = through(&account, step.clone(), &fresh, Key(0x62), asset.clone(), outputs.clone());
    let paid = signed(kit, &payment, Key(0x61));
    assert_accepted(&paid, &payment.entries());

    // The library refuses to sign the same payment for the spend
    // controller it replaced: the recoverable controller's step asks for
    // the fresh one. Signed by hand, the recoverable controller refuses:
    // it no longer names that one.
    let old = through(&account, step, &scene.spender, Key(0x32), asset, outputs);
    let refusal = old.signing_hash(kit).unwrap_err().to_string();
    assert_eq!(refusal, "the step at input 1 asks for a controller this spend does not hold");
    let (mut by_hand, entries) = Layout {
        inputs: vec![
            Extra::account(kit, &account, account.state.controller),
            Extra { coin: old.path[0].coin.clone(), unlock: old.path[0].unlock.clone() },
            Extra::unsigned(scene.spender.coin.clone()),
            Extra::asset(kit, account.id, old.assets[0].clone()),
        ],
        outputs: old.unsigned(kit).unwrap().outputs,
    }
    .build();
    sign_controller(kit, &mut by_hand, &entries, 2, &scene.spender.state, SPEND_KEY, &Key(0x32).state());
    assert_refused_by(&by_hand, &entries, &[1]);
}

#[test]
fn a_repair_through_a_lower_level_passes() {
    // Shows: a second level repairs the first. The account names a first
    // recoverable controller, which names the scene's recoverable
    // controller for recovery. That one names the masked Schnorr
    // controller of the spend key for spending. The spend key signs a
    // repair: the second level takes its spend path and comes back
    // unchanged, the first takes its recovery path and comes back naming
    // a fresh masked Schnorr controller for spending. The library puts the
    // second level in front of the account, at input 0: on its spend path
    // it holds the input right before it, and in front of the account
    // that is nothing. The account stands at input 1, the first level at
    // input 2, the masked Schnorr controller at input 3. Every input
    // passes, and the fresh controller then pays from the same account.
    let scene = scene();
    let kit = &scene.kits.masked;
    let names = RecoverableState { spend: scene.recoverer.id, recovery: scene.controller.id };
    let tx = Recoverable::genesis(&scene.kits.rec, &funding(0x70, 2, RESERVE + FEE), ordinary_unlock(), &names, RESERVE, &[]).unwrap();
    let first = Recoverable::verify_genesis(&tx, &scene.kits.rec, &names).unwrap();
    let account = open_account_naming(kit, 0x71, first.id);
    let asset = deposit(kit, account.id, 0x72, 10 * KAS);
    let fresh = open_controller(kit, 0x73, Key(0x74));
    let next = RecoverableState { spend: fresh.id, ..names };
    let path = vec![first.recovery_step(&scene.kits.rec, &next).unwrap(), scene.controller.spend_step(&scene.kits.rec).unwrap()];
    let fee_only = vec![change(kit, account.id, asset.utxo.amount - FEE)];
    let repair = account.spend(scene.spender.clone(), Key(0x32).state()).path(path).repair(true).assets(vec![asset]).outputs(fee_only);
    assert_eq!((repair.account_index(), repair.step_indexes(), repair.signer_index()), (1, vec![2, 0], 3));
    let tx = signed(kit, &repair, SPEND_KEY);
    let entries = repair.entries();
    assert_eq!(entries.len(), 5);
    assert_accepted(&tx, &entries);

    // The first level now names the fresh controller for spending and
    // still names the second for recovery. The fresh controller pays.
    let (account, _) = repair.successors(&tx).unwrap();
    let first = first.successor(&next, &tx, repair.step_indexes()[0]).unwrap();
    assert_eq!(first.state, next);
    let asset = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let outputs = payment_outputs(kit, &account, &asset);
    let payment = through(&account, first.spend_step(&scene.kits.rec).unwrap(), &fresh, Key(0x75), asset, outputs);
    assert_eq!(payment.account_index(), 0);
    let paid = signed(kit, &payment, Key(0x74));
    assert_accepted(&paid, &payment.entries());
}
