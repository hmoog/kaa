//! The Schnorr controller in a slot of a recoverable controller.
//!
//! kaa-controller-recoverable is a dev-dependency here. Its controller is
//! a step: it holds no key, names a spend controller and a recovery
//! controller, and is spent only beside one of them. Its library hands it
//! out as a `Step`, on its spend path or on its recovery path, and this
//! library lays the step between the account and the Schnorr controller
//! that signs. Neither library knows the other. Each builds a kit of its
//! own over the same apps.
//!
//! The layout is the one this library builds: the account at input 0, the
//! recoverable controller right after it at input 1, the Schnorr
//! controller that signs at input 2, the asset at input 3. The
//! recoverable controller's spend path holds the input right before it,
//! where the account stands. These tests sit in a file of their own
//! because they depend on the recoverable controller's script.
//!
//! Every transaction runs in Rusty Kaspa's script engine with covenant
//! rules on. That is local execution, not acceptance by a node. Every key
//! is a public test value.

mod common;

use std::sync::OnceLock;

use common::*;
use kaa_account::{Account, Coin, Output};
use kaa_controller_recoverable::{self as recoverable, Recoverable, RecoverableKit, RecoverableState, verify_recoverable_genesis};
use kaa_controller_schnorr::{SchnorrController, SchnorrKit, Spend};

/// Where the Schnorr controller stands behind one step.
const AT_SIGNER: usize = 2;

fn recoverable_scripts() -> &'static recoverable::Scripts {
    static BUILT: OnceLock<recoverable::Scripts> = OnceLock::new();
    BUILT.get_or_init(|| recoverable::Scripts::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// One kit of each library over the same apps: the framework's two, the
/// recoverable controller and its placeholder, and the Schnorr controller.
struct Kits {
    rec: RecoverableKit<'static>,
    schnorr: SchnorrKit<'static>,
}

fn kits() -> Kits {
    Kits {
        rec: recoverable_scripts().kit(framework(), &[scripts().app()]).unwrap(),
        schnorr: scripts().kit(framework(), &recoverable_scripts().apps()).unwrap(),
    }
}

/// An account behind a recoverable controller that names one Schnorr
/// controller to spend and another to recover. It holds one asset.
struct Behind {
    kits: Kits,
    spender: SchnorrController,
    rescuer: SchnorrController,
    controller: Recoverable,
    account: Account,
    asset: Coin,
}

fn behind(tag: u8) -> Behind {
    let kits = kits();
    let spender = open_controller(&kits.schnorr, tag, public(tag));
    let rescuer = open_controller(&kits.schnorr, tag + 1, public(tag + 1));
    let names = RecoverableState { spend: spender.id, recovery: rescuer.id };
    let opening = kits.rec.recoverable_genesis(&funding(tag, 2, RESERVE + FEE), ordinary_unlock(), &names, RESERVE, &[]).unwrap();
    let controller = verify_recoverable_genesis(&opening, &kits.rec, &names).unwrap();
    let account = open_account_naming(&kits.schnorr, tag, controller.id);
    let asset = deposit(&kits.schnorr, account.id, tag, DEPOSIT);
    Behind { kits, spender, rescuer, controller, account, asset }
}

#[test]
fn a_payment_passes_with_the_controller_as_the_spend_controller() {
    // Shows: the Schnorr controller signs a payment from behind a
    // recoverable controller on its spend path. Every input passes. The
    // recoverable controller's witness holds nothing of the signature,
    // and the Schnorr controller comes back at the output of its own
    // index, input 2.
    let scene = behind(0x71);
    let kits = &scene.kits;
    let step = scene.controller.spend_step(&kits.rec).unwrap();
    assert!(!step.changed());
    let plan = Spend {
        account: scene.account.clone(),
        path: vec![step],
        repair: false,
        signer: scene.spender.clone(),
        next_controller: None,
        next_key: scene.spender.state.key,
        assets: vec![scene.asset.clone()],
        outputs: vec![paid_out(DEPOSIT - FEE)],
        lock_time: 0,
    };
    assert_eq!(plan.signer_index(), AT_SIGNER);
    let tx = plan.prove(&kits.schnorr, &plan.sign(&kits.schnorr, &key(0x71)).unwrap()).unwrap();
    let entries = plan.entries();
    assert_eq!(entries.len(), 4);
    assert_accepted(&tx, &entries);
    assert_eq!(tx.inputs[AT_CONTROLLER].signature_script, kits.rec.recoverable_unlock_spend(&scene.controller.state).unwrap());
    let (account, spender) = plan.successors(&tx).unwrap();
    assert_eq!(account.state, scene.account.state);
    assert_eq!(spender.state, scene.spender.state);

    // The recovery key's signature over the same payment opens nothing:
    // the recoverable controller asks for the spend controller, and that
    // controller refuses another key.
    assert!(plan.assemble(&kits.schnorr, &plan.sign(&kits.schnorr, &key(0x72)).unwrap()).is_err());
}

#[test]
fn a_repair_passes_with_the_controller_as_the_recovery_controller() {
    // Shows: the Schnorr controller named for recovery signs a repair: the
    // recoverable controller takes its recovery path and comes back naming
    // a fresh Schnorr controller for spending. The asset pays the fee and
    // goes back to the account's address. Every input passes. The fresh
    // controller then pays from the same account. The library signs for
    // the changed step only in a spend that says it is a repair.
    let scene = behind(0x73);
    let kits = &scene.kits;
    let fresh = open_controller(&kits.schnorr, 0x75, public(0x75));
    let next = RecoverableState { spend: fresh.id, recovery: scene.rescuer.id };
    let step = scene.controller.recovery_step(&kits.rec, &next).unwrap();
    assert!(step.changed());
    let back = Output::unbound(DEPOSIT - FEE, kits.schnorr.asset_script(scene.account.id).unwrap());
    let repair = Spend {
        account: scene.account.clone(),
        path: vec![step],
        repair: true,
        signer: scene.rescuer.clone(),
        next_controller: None,
        next_key: scene.rescuer.state.key,
        assets: vec![scene.asset.clone()],
        outputs: vec![back],
        lock_time: 0,
    };
    assert!(Spend { repair: false, ..repair.clone() }.sighash(&kits.schnorr).is_err());
    let rescue = key(0x74);
    let tx = repair.prove(&kits.schnorr, &repair.sign(&kits.schnorr, &rescue).unwrap()).unwrap();
    assert_accepted(&tx, &repair.entries());

    // The fresh spend controller pays from the same account.
    let (account, _) = repair.successors(&tx).unwrap();
    let controller = scene.controller.successor(&next, &tx, AT_CONTROLLER).unwrap();
    controller.check_named_by(&kits.rec, &account).unwrap();
    let change = Coin::from_output(&tx, repair.first_free() as u32).unwrap();
    let payment = Spend {
        account,
        path: vec![controller.spend_step(&kits.rec).unwrap()],
        repair: false,
        signer: fresh.clone(),
        next_key: fresh.state.key,
        assets: vec![change.clone()],
        outputs: vec![paid_out(change.utxo.amount - FEE)],
        ..repair
    };
    let paid = payment.prove(&kits.schnorr, &payment.sign(&kits.schnorr, &key(0x75)).unwrap()).unwrap();
    assert_accepted(&paid, &payment.entries());
}

#[test]
fn the_library_refuses_a_repair_through_a_lower_level() {
    // Shows: this library lays the path out behind the account in its
    // order. When a second level repairs the first, the second stands on
    // its spend path right after the first, which comes back changed. That
    // spend path holds the input before it, so the scripts would refuse
    // the transaction. The library refuses it before anything is signed,
    // and says why.
    let scene = behind(0x7a);
    let kits = &scene.kits;
    let names = RecoverableState { spend: scene.rescuer.id, recovery: scene.controller.id };
    let opening = kits.rec.recoverable_genesis(&funding(0x7b, 2, RESERVE + FEE), ordinary_unlock(), &names, RESERVE, &[]).unwrap();
    let first = verify_recoverable_genesis(&opening, &kits.rec, &names).unwrap();
    let account = open_account_naming(&kits.schnorr, 0x7b, first.id);
    let asset = deposit(&kits.schnorr, account.id, 0x7b, DEPOSIT);
    let next = RecoverableState { spend: scene.spender.id, ..names };
    let repair = Spend {
        account,
        path: vec![first.recovery_step(&kits.rec, &next).unwrap(), scene.controller.spend_step(&kits.rec).unwrap()],
        repair: true,
        signer: scene.spender.clone(),
        next_controller: None,
        next_key: scene.spender.state.key,
        assets: vec![asset],
        outputs: vec![paid_out(DEPOSIT - FEE)],
        lock_time: 0,
    };
    let refusal = repair.sign(&kits.schnorr, &key(0x7a)).unwrap_err().to_string();
    assert_eq!(refusal, "the step at input 2 holds the input before it, and that input does not come back with its script");
}
