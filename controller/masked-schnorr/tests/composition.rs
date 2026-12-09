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
//! account at input 0. Every key is a public test value, and every input
//! runs in Rusty Kaspa's script engine. Nothing is submitted anywhere.

mod common;

use std::sync::OnceLock;

use common::*;
use kaa_account::vm::Measurement;
use kaa_controller_masked_schnorr::{Account, Coin, MaskedSchnorrController, MaskedSchnorrKit, Output, Spend, Step, signing_hash};
use kaa_controller_recoverable::{self as recoverable, Recoverable, RecoverableKit, RecoverableState, verify_recoverable_genesis};

fn recoverable_scripts() -> &'static recoverable::Scripts {
    static BUILT: OnceLock<recoverable::Scripts> = OnceLock::new();
    BUILT.get_or_init(|| recoverable::Scripts::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// One kit of each library over the same apps: the framework's two, the
/// recoverable package's two and this package's one.
struct Kits {
    masked: MaskedSchnorrKit<'static>,
    rec: RecoverableKit<'static>,
}

fn kits() -> Kits {
    Kits {
        masked: scripts().kit(framework(), &recoverable_scripts().apps()).unwrap(),
        rec: recoverable_scripts().kit(framework(), &[scripts().app()]).unwrap(),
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
    let tx = kits.rec.recoverable_genesis(&funding(0x50, 2, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    let controller = verify_recoverable_genesis(&tx, &kits.rec, &state).unwrap();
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
        signer: signer.clone(),
        next_controller: None,
        next_commitment: next.commitment(),
        assets: vec![asset],
        outputs,
        lock_time: 0,
    }
}

/// A payment of 6 KAS from `asset` with the rest less the fee back at the
/// account's address.
fn payment_outputs(kit: &MaskedSchnorrKit<'_>, account: &Account, asset: &Coin) -> Vec<Output> {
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
    assert!(moving.assemble(kit, &SPEND_KEY.public(), &SPEND_KEY.sign(&m)).is_err());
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
    // and the one it replaced opens nothing.
    let scene = scene();
    let kit = &scene.kits.masked;
    let fresh = open_controller(kit, 0x60, Key(0x61));
    let names = RecoverableState { spend: fresh.id, recovery: scene.recoverer.id };
    let step = scene.controller.recovery_step(&scene.kits.rec, &names).unwrap();
    assert!(step.changed());
    let fee_only = vec![change(kit, scene.account.id, scene.asset.utxo.amount - FEE)];
    let repair = through(&scene.account, step, &scene.recoverer, Key(0x42), scene.asset.clone(), fee_only);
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

    // The spend controller it replaced signs the same payment and the
    // recoverable controller refuses: it no longer names that one.
    let old = through(&account, step, &scene.spender, Key(0x32), asset, outputs);
    let m = old.signing_hash(kit).unwrap();
    assert!(old.assemble(kit, &SPEND_KEY.public(), &SPEND_KEY.sign(&m)).is_err());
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
fn the_library_refuses_a_repair_through_a_lower_level() {
    // Shows: this library lays the path out behind the account in its
    // order. When a second level repairs the first, the second stands on
    // its spend path right after the first, which comes back changed. That
    // spend path holds the input before it, so the scripts would refuse
    // the transaction. The library refuses it before anything is signed,
    // and says why.
    let scene = scene();
    let kit = &scene.kits.masked;
    let names = RecoverableState { spend: scene.recoverer.id, recovery: scene.controller.id };
    let tx = scene.kits.rec.recoverable_genesis(&funding(0x70, 2, RESERVE + FEE), ordinary_unlock(), &names, RESERVE, &[]).unwrap();
    let first = verify_recoverable_genesis(&tx, &scene.kits.rec, &names).unwrap();
    let account = open_account_naming(kit, 0x71, first.id);
    let asset = deposit(kit, account.id, 0x72, 10 * KAS);
    let next = RecoverableState { spend: scene.spender.id, ..names };
    let fee_only = vec![change(kit, account.id, asset.utxo.amount - FEE)];
    let step = first.recovery_step(&scene.kits.rec, &next).unwrap();
    let mut repair = through(&account, step, &scene.spender, Key(0x32), asset, fee_only);
    repair.path.push(scene.controller.spend_step(&scene.kits.rec).unwrap());
    let refusal = repair.signing_hash(kit).unwrap_err().to_string();
    assert_eq!(refusal, "the step at input 2 holds the input before it, and that input does not come back with its script");
}
