//! How much one signature can cover.
//!
//! The controller's script rebuilds what was signed in loops the compiler
//! unrolls, so the most inputs and outputs a signature can cover is part
//! of the script. The shipped type signs up to 16 inputs and 8 outputs,
//! the account, the controller and their two successors included. Here
//! the account names the controller directly, and that leaves 14 assets
//! and 6 outputs of the owner's choosing.
//!
//! A signature covers the whole transaction, so the same numbers bound the
//! transaction: the script counts its inputs and outputs and refuses one
//! more of either.
//!
//! Inputs are run in Rusty Kaspa's script engine, here under the compute
//! budgets the transaction commits to. Nothing is submitted anywhere, and
//! every key here is a public test value. One-time keys sign raw, with no
//! journal.
//!
//! Observed with the pinned compiler and the shipped bounds (a script of
//! 7,604 bytes), as the first test prints them under `--nocapture`:
//!
//!   14 assets, 1 payee    12,018 tx bytes   controller 228,314 script units
//!   1 asset, 6 payees     10,731 tx bytes   controller 203,864 script units
//!   14 assets, 6 payees   12,278 tx bytes   controller 241,579 script units
//!
//! The account uses 1,594 units and each asset 192, whatever the spend.
//! The relay floor of the first and of the third follows from their size:
//! 2,403,600 and 2,455,600 sompi. That of the second is 4,176,700 sompi
//! and follows from storage mass: two outputs of 2 KAS come back, and one
//! large asset beside them offsets little of it. The fixtures' fee of
//! 5,000,000 sompi covers all three. The numbers are measurements, not
//! limits the tests assert.

mod common;

use common::*;
use kaa_account::vm::Measurement;
use kaa_controller_ots::{
    Account, Bounds, Coin, OtsController, OtsKit, OtsState, Output, Scripts, Spend, message::MessageError,
    verify_ots_controller_genesis,
};
use kaspa_consensus_core::tx::{Transaction, UtxoEntry};
use kaspa_txscript_errors::TxScriptError;

const SHIPPED: Bounds = Bounds::SHIPPED;
/// What the bounds leave after the account, the controller and their
/// successors.
const ASSETS: usize = SHIPPED.inputs - FIRST_FREE;
const PAYEES: usize = SHIPPED.outputs - FIRST_FREE;

/// `count` deposits that together hold 70 KAS, so that no payment is a
/// small output.
fn deposits(kit: &OtsKit<'_>, account: &Account, count: usize) -> Vec<Coin> {
    (0..count).map(|i| deposit(kit, account.id, 0x80 + i as u8, 70 * KAS / count as u64)).collect()
}

/// `count` payments that together take everything `assets` hold but the
/// fixtures' fee.
fn payments(assets: &[Coin], count: usize) -> Vec<Output> {
    let total: u64 = assets.iter().map(|asset| asset.utxo.amount).sum::<u64>() - FEE;
    let each = total / count as u64;
    let mut outputs: Vec<Output> = (0..count).map(|_| pay(each)).collect();
    outputs[0].value += total - each * count as u64;
    outputs
}

/// An account on a two-key chain, and the controller it names.
struct Scene {
    chain: Chain,
    account: Account,
    signer: OtsController,
}

impl Scene {
    fn new(kit: &OtsKit<'_>) -> Self {
        let chain = Chain::new(0x10, 2);
        let (account, signer) = open_account(kit, 0x71, chain.head());
        Self { chain, account, signer }
    }

    /// A spend of `assets` deposits to `outputs` payees, for the fixtures'
    /// fee.
    fn plan(&self, kit: &OtsKit<'_>, assets: usize, outputs: usize) -> Spend {
        let assets = deposits(kit, &self.account, assets);
        let outputs = payments(&assets, outputs);
        spend(&self.account, &self.signer, self.chain.after(0), assets, outputs)
    }
}

/// Assert that the controller refuses `tx` by a failed `require`, and that
/// it is the only input that refuses.
#[track_caller]
fn only_the_controller_refuses(tx: &Transaction, entries: &[UtxoEntry]) {
    for index in (0..entries.len()).filter(|index| *index != AT_OTS_CONTROLLER) {
        run(tx, entries, index).unwrap_or_else(|error| panic!("input {index} failed: {error}"));
    }
    assert!(matches!(run(tx, entries, AT_OTS_CONTROLLER), Err(TxScriptError::VerifyError)));
}

#[test]
fn the_largest_spend_the_bounds_allow_passes() {
    let kit = kit();
    let scene = Scene::new(&kit);
    assert_eq!((SHIPPED.inputs, SHIPPED.outputs), (16, 8));
    assert_eq!((ASSETS, PAYEES), (14, 6));
    let key = || scene.chain.key(0);

    // Every asset the bound allows, to one payee.
    let sweep = scene.plan(&kit, ASSETS, 1);
    let tx = sweep.prove(&kit, &signature(&kit, &sweep, key())).unwrap();
    let swept = Measurement::take(&tx, &sweep.entries()).unwrap();
    assert_eq!((swept.inputs, swept.outputs), (16, 3));

    // One asset, to every output the bound allows. Storage mass sets this
    // one's relay floor: two outputs of 2 KAS come back beside one large
    // input. The fixtures' fee reaches that floor.
    let fan = scene.plan(&kit, 1, PAYEES);
    let tx = fan.prove(&kit, &signature(&kit, &fan, key())).unwrap();
    let fanned = Measurement::take(&tx, &fan.entries()).unwrap();
    assert_eq!((fanned.inputs, fanned.outputs), (3, 8));
    assert_eq!(fanned.relay_fee_floor_sompi, 100 * fanned.storage_mass);
    assert_eq!(fanned.fee_sompi, FEE);
    fanned.check_relay_fee().unwrap();

    // Both at once: the largest transaction one signature covers.
    let largest = scene.plan(&kit, ASSETS, PAYEES);
    let tx = largest.prove(&kit, &signature(&kit, &largest, key())).unwrap();
    let measured = Measurement::take(&tx, &largest.entries()).unwrap();
    assert_eq!((measured.inputs, measured.outputs), (16, 8));
    measured.check_relay_fee().unwrap();

    println!("script, with its state left blank: {:?} bytes", scripts().script_bytes().unwrap());
    for (name, m) in [("14 assets, 1 payee", &swept), ("1 asset, 6 payees", &fanned), ("14 assets, 6 payees", &measured)] {
        println!(
            "{name}: {} tx bytes, controller {} script units, account {}, asset {}, compute mass {}, transient mass {}, storage mass {}, relay floor {} sompi",
            m.estimated_tx_bytes,
            m.script_units[AT_OTS_CONTROLLER],
            m.script_units[AT_ACCOUNT],
            m.script_units[FIRST_FREE],
            m.compute_mass,
            m.transient_mass,
            m.storage_mass,
            m.relay_fee_floor_sompi
        );
    }
    // The three use one key each, raw, from the same guard: they are three
    // alternatives, not a sequence.
}

#[test]
fn one_asset_more_than_the_bound_is_refused() {
    let kit = kit();
    let scene = Scene::new(&kit);
    let plan = scene.plan(&kit, ASSETS + 1, 1);

    // The library refuses before a key is used.
    assert_eq!(plan.effects(&kit).unwrap().commitment(kit.bounds()), Err(MessageError::TooManyInputs(17, 16)));
    assert!(plan.message(&kit).is_err());

    // The owner's key signs it all the same, by hand, over all 17 inputs.
    // The witness holds no count. The script counts the transaction's
    // inputs itself, finds one more than it can rebuild a message over,
    // and refuses. Every other input is content: the account sees the
    // controller it names at input 1, and each of the 15 assets sees the
    // account.
    let raw = Raw::honest(&kit, &plan);
    assert_eq!(raw.entries().len(), 17);
    let tx = raw.owner_signed(&kit, scene.chain.key(0));
    only_the_controller_refuses(&tx, &raw.entries());

    // Nor does a signature over 16 inputs let a 17th ride. The owner signs
    // the largest spend the bound allows, and that passes. Somebody then
    // appends one more asset of the account, which would go to the fee.
    // The controller refuses for two reasons: the transaction is over the
    // bound, and the signature does not cover the input.
    let at_bound = scene.plan(&kit, ASSETS, 1);
    let mut carried = Raw::honest(&kit, &at_bound);
    let signature = signature(&kit, &at_bound, scene.chain.key(0));
    assert_eq!(carried.entries().len(), 16);
    assert_accepted(&carried.build(&kit, &signature), &carried.entries());
    carried.extras.push(Extra::asset(&kit, scene.account.id, deposit(&kit, scene.account.id, 0xa0, KAS)));
    only_the_controller_refuses(&carried.build(&kit, &signature), &carried.entries());
}

#[test]
fn one_output_more_than_the_bound_is_refused() {
    let kit = kit();
    let scene = Scene::new(&kit);
    let plan = scene.plan(&kit, 1, PAYEES + 1);

    // The library refuses before a key is used.
    assert_eq!(plan.effects(&kit).unwrap().commitment(kit.bounds()), Err(MessageError::TooManyOutputs(9, 8)));
    assert!(plan.message(&kit).is_err());

    // Signed by hand over all nine outputs, the script counts them and
    // refuses. The account and the asset are content.
    let raw = Raw::honest(&kit, &plan);
    assert_eq!(raw.outputs.len(), 9);
    let tx = raw.owner_signed(&kit, scene.chain.key(0));
    only_the_controller_refuses(&tx, &raw.entries());

    // Nor does a signature over eight outputs let a ninth follow. The
    // owner signs the spend without the last payee, which leaves that
    // payee's sompi to the fee, and that passes. Nobody can add an output
    // to it and take that fee: the transaction would be over the bound,
    // and the signature does not cover the output.
    let mut short = raw.clone();
    let last = short.outputs.pop().unwrap();
    let signature = scene.chain.key(0).sign_v2(&short.message());
    assert_eq!(short.outputs.len(), 8);
    assert_accepted(&short.build(&kit, &signature), &short.entries());
    short.outputs.push(last);
    only_the_controller_refuses(&short.build(&kit, &signature), &short.entries());
}

#[test]
fn other_bounds_are_another_type() {
    let work = tempfile::tempdir().unwrap();
    let wider = Bounds { inputs: 20, outputs: 10 };
    let larger = Scripts::compile_with_bounds(wider, work.path()).unwrap();
    let (kit, larger_kit) = (kit(), larger.kit(framework(), &[]).unwrap());
    assert_eq!(*larger_kit.bounds(), wider);
    // The script holds the bounds, so it grows with them.
    assert!(larger.script_bytes().unwrap() > scripts().script_bytes().unwrap());

    // The same guard under the two scripts is two different outputs. A
    // controller is of a type because its genesis holds that type's
    // script, so a controller of one is none of the other.
    let scene = Scene::new(&larger_kit);
    let state = OtsState { guard: scene.chain.head() };
    assert_ne!(kit.ots_controller_script(&state).unwrap(), larger_kit.ots_controller_script(&state).unwrap());
    let opening = kit.ots_controller_genesis(&funding(0x70, 1, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    verify_ots_controller_genesis(&opening, &kit, &state).unwrap();
    assert!(verify_ots_controller_genesis(&opening, &larger_kit, &state).is_err());
    let (account, signer) = (&scene.account, &scene.signer);
    signer.check_named_by(&larger_kit, account).unwrap();
    assert!(signer.check_named_by(&kit, account).is_err());
    // The account that names it and its address are the framework's and do
    // not change.
    assert_eq!(kit.asset_script(account.id).unwrap(), larger_kit.asset_script(account.id).unwrap());
    assert_eq!(kit.account_script(&account.state).unwrap(), larger_kit.account_script(&account.state).unwrap());

    // A controller of the wider type signs what the shipped one cannot:
    // 15 assets and 7 outputs after the successors.
    let plan = scene.plan(&larger_kit, ASSETS + 1, PAYEES + 1);
    let tx = plan.prove(&larger_kit, &signature(&larger_kit, &plan, scene.chain.key(0))).unwrap();
    let measured = Measurement::take(&tx, &plan.entries()).unwrap();
    assert_eq!((measured.inputs, measured.outputs), (17, 9));
    println!(
        "wider bounds (20 inputs, 10 outputs): script {} bytes against {} shipped; 15 assets and 7 payees: {} tx bytes, one-time-signature controller {} script units",
        larger.script_bytes().unwrap(),
        scripts().script_bytes().unwrap(),
        measured.estimated_tx_bytes,
        measured.script_units[AT_OTS_CONTROLLER]
    );
    // The shipped bounds refuse the same plan.
    assert_eq!(plan.effects(&larger_kit).unwrap().commitment(kit.bounds()), Err(MessageError::TooManyInputs(17, 16)));
}
