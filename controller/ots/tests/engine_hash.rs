//! An experiment: the one-time-signature controller with the engine's
//! signing hash of the transaction in the place of the commitment that
//! `contracts/effects.ag` builds in loops.
//!
//! The script is the test fixture `tests/contracts/engine_hash.ag`. Its
//! witness carries a value `m` and a Schnorr signature by a public helper
//! key, the key of the private key 1. The script checks that signature
//! with `OpCheckSig`, against the engine's own signing hash of the
//! controller's input with hash type "all", and with
//! `OpCheckSigFromStack`, against `m`. The one-time key signs `m` where
//! the shipped controller signs its commitment.
//!
//! Every transaction here is run in Rusty Kaspa's script engine. These
//! tests show what the engine accepts and refuses for the cases below.
//! The argument that one helper signature passes both checks only when
//! `m` is the engine's hash has not been reviewed.

mod common;

use std::{path::Path, sync::OnceLock};

use argent_runtime::{ArtifactValue, execute_transaction_with_covenants, state};
use common::*;
use kaa_account::{
    framework::entry_witness,
    genesis::verify_account_genesis,
    vm::{Measurement, commit_storage_mass},
};
use kaa_controller_ots::{
    Account, AccountState, Bounds, Coin, OtsController, OtsKit, OtsState, Output, Scripts, SigningKey, Spend, SpendMessage, Word,
    verify_ots_controller_genesis,
};
use kaspa_consensus_core::{
    Hash,
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::SIG_HASH_ALL,
    },
    subnets::SubnetworkId,
    tx::{PopulatedTransaction, Transaction, UtxoEntry},
};
use kaspa_txscript::{opcodes::codes, parse_script};

/// The fixture, relative to this package.
const SOURCE: &str = "tests/contracts/engine_hash.ag";
const OTS_CONTRACT: &str = "OtsController";
/// The helper key's private key. It is public by design.
const HELPER_SECRET: Word = one();
/// What the benchmark's payment uses (`src/bin/bench.rs`), so that the
/// shipped numbers here are the benchmark's.
const BENCH_RESERVE: u64 = 20 * KAS;
const DEPOSIT: u64 = 100 * KAS;

/// The two helper checks, as they stand in the fixture.
const ENGINE_CHECK: &str = "        require(checkSig(sig(byte[65](byte[](helper + byte[1](0x01)))), helper_key));\n";
const STACK_CHECK: &str = "        require(checkMsgSig(datasig(helper), m, helper_key));\n";
/// The check of the one-time signature: the verifier, whose encoding
/// rule refuses most digests, and the rule that ties the recovered key to
/// the guard.
const ONE_TIME_CHECK: &str = "        byte[32] digest = blake3(byte[](byte[](\"KOC2/msg\") + salt + message));
        byte[32] pk = recover_key(digest, proof);
        if (blake3(byte[](byte[](\"KOC1/link\") + previous + pk)) != guard) {
            require(blake3(byte[](byte[](\"KOC1/link\") + zero + pk)) == guard);
        }
";

const fn one() -> Word {
    let mut secret = [0; 32];
    secret[31] = 1;
    secret
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The fixture, compiled as it is.
fn variant() -> &'static Scripts {
    static BUILT: OnceLock<Scripts> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let ots = argent::build_file(root().join(SOURCE), directory.path().join("engine_hash")).unwrap();
        // The bounds belong to effects.ag, which this script does not use.
        Scripts { ots, bounds: Bounds::SHIPPED }
    })
}

/// A copy of the fixture with each of `cuts` removed, compiled. The copy
/// is laid out as the fixture's import expects.
fn weakened(cuts: &[&str]) -> &'static Scripts {
    let work = tempfile::tempdir().unwrap();
    let contracts = work.path().join("controller/ots/tests/contracts");
    let upstream = work.path().join("upstream/kaspa-ots-chain/contracts");
    std::fs::create_dir_all(&contracts).unwrap();
    std::fs::create_dir_all(&upstream).unwrap();
    std::fs::copy(root().join("../../upstream/kaspa-ots-chain/contracts/ots.ag"), upstream.join("ots.ag")).unwrap();
    let mut source = std::fs::read_to_string(root().join(SOURCE)).unwrap();
    for cut in cuts {
        assert_eq!(source.matches(cut).count(), 1, "`{cut}` must occur exactly once in the fixture");
        source = source.replace(cut, "");
    }
    std::fs::write(contracts.join("engine_hash.ag"), source).unwrap();
    let ots = argent::build_file(contracts.join("engine_hash.ag"), work.path().join("build"))
        .unwrap_or_else(|error| panic!("the weakened script does not compile: {error}"));
    Box::leak(Box::new(Scripts { ots, bounds: Bounds::SHIPPED }))
}

fn kit_of(scripts: &'static Scripts) -> OtsKit<'static> {
    scripts.kit(framework(), &[]).unwrap()
}

// ---------------------------------------------------------------------------
// The wallet side
// ---------------------------------------------------------------------------

/// The engine's signing hash of input `index` with hash type "all": what
/// `OpCheckSig` checks a signature against.
fn engine_hash(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Word {
    let reused = SigHashReusedValuesUnsync::new();
    calc_schnorr_signature_hash(&PopulatedTransaction::new(tx, entries.to_vec()), index, SIG_HASH_ALL, &reused).as_bytes()
}

/// A BIP-340 signature of `digest` by the key of `secret`, without the
/// hash type byte.
fn schnorr(secret: &Word, digest: Word) -> [u8; 64] {
    let keypair = secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret).unwrap();
    secp256k1::SECP256K1.sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(digest), &keypair).serialize()
}

/// What the controller's witness carries besides `previous`.
#[derive(Clone)]
struct Witness {
    m: Word,
    helper: [u8; 64],
    signature: kaa_controller_ots::Signature,
}

/// The message the one-time key signs: the shipped message with `m`
/// where the shipped controller puts its commitment.
fn message(layout: &Raw, m: Word) -> Vec<u8> {
    SpendMessage {
        controller_id: layout.signer.id.as_bytes(),
        account_id: layout.account.id.as_bytes(),
        guard: layout.signer.state.guard,
        previous: layout.previous,
        effects: m,
    }
    .bytes()
    .unwrap()
    .to_vec()
}

/// The transaction of `layout` with the controller's witness left empty.
/// The engine's hash does not cover witnesses, so this is what the wallet
/// hashes.
fn unsigned(kit: &OtsKit<'_>, layout: &Raw) -> (Transaction, Vec<UtxoEntry>) {
    let mut inputs = vec![
        Extra {
            coin: layout.account.coin.clone(),
            unlock: kit.account_unlock(&layout.account.state, layout.next_controller).unwrap(),
        },
        Extra { coin: layout.signer.coin.clone(), unlock: vec![] },
    ];
    inputs.extend(layout.extras.iter().cloned());
    raw(&inputs, &layout.outputs, &layout.payload, layout.lock_time)
}

/// What an honest wallet signs for `tx`: `m` is the engine's hash of the
/// controller's input, the one-time key signs the message with it, and
/// the helper key signs `m`.
fn honest(tx: &Transaction, entries: &[UtxoEntry], layout: &Raw, key: SigningKey) -> Witness {
    let m = engine_hash(tx, entries, AT_OTS_CONTROLLER);
    Witness { m, helper: schnorr(&HELPER_SECRET, m), signature: key.sign_v2(&message(layout, m)) }
}

/// Put `witness` into the controller's input.
fn put(scripts: &Scripts, tx: &mut Transaction, layout: &Raw, witness: &Witness) {
    let args = [
        ArtifactValue::Bytes(layout.previous.to_vec()),
        ArtifactValue::Bytes(witness.signature.salt.to_vec()),
        ArtifactValue::Bytes(witness.signature.proof.clone()),
        ArtifactValue::Bytes(witness.m.to_vec()),
        ArtifactValue::Bytes(witness.helper.to_vec()),
    ];
    let state = state! { guard: layout.signer.state.guard };
    tx.inputs[AT_OTS_CONTROLLER].signature_script = entry_witness(scripts.app(), OTS_CONTRACT, state, "authorize", &args).unwrap();
    tx.finalize();
}

// ---------------------------------------------------------------------------
// Payments
// ---------------------------------------------------------------------------

/// Open a controller holding `guard` and an account that names it, each
/// holding the benchmark's reserve, and return both verified.
fn open(kit: &OtsKit<'_>, tag: u8, guard: Word) -> (Account, OtsController) {
    let state = OtsState { guard };
    let tx = kit.ots_controller_genesis(&funding(tag, 1, BENCH_RESERVE + FEE), ordinary_unlock(), &state, BENCH_RESERVE, &[]).unwrap();
    let signer = verify_ots_controller_genesis(&tx, kit, &state).unwrap();
    let account_state = AccountState::naming(signer.id);
    let tx =
        kit.account_genesis(&funding(tag, 3, BENCH_RESERVE + FEE), ordinary_unlock(), &account_state, BENCH_RESERVE, &[]).unwrap();
    (verify_account_genesis(&tx, kit, signer.id).unwrap(), signer)
}

/// An ordinary payment of `value` to the account's address, funded by
/// output `index` of the pretended transaction `tag`.
fn deposit_at(kit: &OtsKit<'_>, account: Hash, tag: u8, index: u32, value: u64) -> Coin {
    let coin = funding(tag, index, value + FEE);
    let context = argent_runtime::TxContext::new().input(coin.outpoint, coin.utxo.clone(), ordinary_unlock(), 0).output(
        kit.asset_script(account).unwrap(),
        None,
        value,
    );
    let mut tx = kit.build(&context).unwrap();
    commit_storage_mass(&mut tx, std::slice::from_ref(&coin.utxo)).unwrap();
    Coin::from_output(&tx, 0).unwrap()
}

/// The benchmark's payment: `assets` deposits of 100 KAS, 60 KAS of each
/// paid out in `payees` equal outputs to an ordinary script, the rest back
/// at the account's address less the fee. Returns the plan and the chain
/// whose key 0 signs it.
fn payment(kit: &OtsKit<'_>, tag: u8, assets: usize, payees: usize) -> (Spend, Chain) {
    let chain = Chain::new(tag, 2);
    let (account, signer) = open(kit, tag, chain.head());
    let coins = (0..assets).map(|index| deposit_at(kit, account.id, tag ^ 0x80, index as u32, DEPOSIT)).collect();
    let paid = 60 * KAS * assets as u64;
    let kept = DEPOSIT * assets as u64 - paid;
    let share = paid / payees as u64;
    let mut outputs: Vec<Output> = (0..payees).map(|_| pay(share)).collect();
    outputs.push(change(kit, account.id, kept + paid - share * payees as u64 - FEE));
    (spend(&account, &signer, chain.after(0), coins, outputs), chain)
}

/// A payment signed as an honest wallet signs it for the script of
/// `scripts`.
struct Signed {
    layout: Raw,
    tx: Transaction,
    entries: Vec<UtxoEntry>,
    witness: Witness,
}

fn signed_payment(scripts: &'static Scripts, tag: u8, assets: usize, payees: usize) -> Signed {
    let kit = kit_of(scripts);
    let (plan, chain) = payment(&kit, tag, assets, payees);
    let layout = Raw::honest(&kit, &plan);
    let (mut tx, entries) = unsigned(&kit, &layout);
    let witness = honest(&tx, &entries, &layout, chain.key(0));
    put(scripts, &mut tx, &layout, &witness);
    Signed { layout, tx, entries, witness }
}

/// After signing, the payment's first output goes to another script.
fn redirected(signed: &Signed) -> Transaction {
    let mut tx = signed.tx.clone();
    tx.outputs[FIRST_FREE].script_public_key = other_script();
    tx.finalize();
    tx
}

/// Assert that input `index` is rejected by its own script and every
/// other input passes.
fn assert_rejected_only_at(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    assert_rejected(tx, entries, index);
    for other in (0..entries.len()).filter(|other| *other != index) {
        if let Err(error) = run(tx, entries, other) {
            panic!("input {other} failed as well: {error}");
        }
    }
}

// ---------------------------------------------------------------------------
// What the compiler emits
// ---------------------------------------------------------------------------

/// The opcodes of a compiled script, by value, with their text.
fn opcodes(scripts: &Scripts) -> Vec<(u8, String)> {
    let bytecode = &scripts.ots.sil_abi.contracts.get(OTS_CONTRACT).unwrap().compiled.bytecode;
    parse_script::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(bytecode)
        .map(|opcode| opcode.map(|opcode| (opcode.value(), opcode.to_string())).unwrap())
        .collect()
}

#[test]
fn the_compiler_emits_one_check_against_the_engine_and_one_against_the_stack() {
    let count = |scripts: &Scripts, code: u8| opcodes(scripts).iter().filter(|(value, _)| *value == code).count();
    for code in [codes::OpCheckSig, codes::OpCheckSigFromStack] {
        assert_eq!(count(variant(), code), 1, "opcode {code:#04x} in the variant");
        assert_eq!(count(scripts(), code), 0, "opcode {code:#04x} in the shipped script");
    }
    // Each check is followed by the `OpVerify` of its `require`.
    let ops = opcodes(variant());
    for code in [codes::OpCheckSig, codes::OpCheckSigFromStack] {
        let at = ops.iter().position(|(value, _)| *value == code).unwrap();
        let context: Vec<&str> = ops[at.saturating_sub(8)..=at + 1].iter().map(|(_, text)| text.as_str()).collect();
        println!("{}", context.join(" "));
        assert_eq!(ops[at + 1].0, codes::OpVerify);
    }
}

// ---------------------------------------------------------------------------
// Accepted and refused
// ---------------------------------------------------------------------------

#[test]
fn the_reference_payment_passes() {
    let signed = signed_payment(variant(), 0x10, 1, 1);
    assert_eq!((signed.tx.inputs.len(), signed.tx.outputs.len()), (3, 4));
    assert_accepted(&signed.tx, &signed.entries);
}

#[test]
fn a_redirected_output_with_the_original_witness_is_refused() {
    let signed = signed_payment(variant(), 0x12, 1, 1);
    assert_rejected_only_at(&redirected(&signed), &signed.entries, AT_OTS_CONTROLLER);
}

#[test]
fn a_fresh_helper_signature_with_the_old_m_is_refused() {
    let signed = signed_payment(variant(), 0x14, 1, 1);
    let mut tx = redirected(&signed);
    let new = engine_hash(&tx, &signed.entries, AT_OTS_CONTROLLER);
    assert_ne!(new, signed.witness.m);
    let witness = Witness { helper: schnorr(&HELPER_SECRET, new), ..signed.witness.clone() };
    put(variant(), &mut tx, &signed.layout, &witness);
    assert_rejected_only_at(&tx, &signed.entries, AT_OTS_CONTROLLER);
}

#[test]
fn a_fresh_helper_signature_with_the_new_hash_as_m_is_refused_by_the_one_time_signature() {
    let signed = signed_payment(variant(), 0x16, 1, 1);
    let mut tx = redirected(&signed);
    let new = engine_hash(&tx, &signed.entries, AT_OTS_CONTROLLER);
    let witness = Witness { m: new, helper: schnorr(&HELPER_SECRET, new), ..signed.witness.clone() };
    put(variant(), &mut tx, &signed.layout, &witness);
    assert_rejected_only_at(&tx, &signed.entries, AT_OTS_CONTROLLER);

    // Both helper checks pass for it: without the check of the one-time
    // signature, the same attack goes through.
    let weak = weakened(&[ONE_TIME_CHECK]);
    let signed = signed_payment(weak, 0x16, 1, 1);
    let mut tx = redirected(&signed);
    let new = engine_hash(&tx, &signed.entries, AT_OTS_CONTROLLER);
    let witness = Witness { m: new, helper: schnorr(&HELPER_SECRET, new), ..signed.witness.clone() };
    put(weak, &mut tx, &signed.layout, &witness);
    assert_accepted(&tx, &signed.entries);
}

#[test]
fn a_helper_signature_by_another_key_is_refused() {
    let signed = signed_payment(variant(), 0x18, 1, 1);
    let mut tx = signed.tx.clone();
    let mut other = [0; 32];
    other[31] = 2;
    let witness = Witness { helper: schnorr(&other, signed.witness.m), ..signed.witness.clone() };
    put(variant(), &mut tx, &signed.layout, &witness);
    assert_rejected_only_at(&tx, &signed.entries, AT_OTS_CONTROLLER);
}

#[test]
fn a_field_changed_after_signing_is_refused() {
    // The shipped script fixes the payload, the gas and the subnetwork by
    // rules this script dropped, and the others by its commitment. Here
    // the engine's hash covers each.
    let signed = signed_payment(variant(), 0x1a, 1, 1);
    type Change = (&'static str, fn(&mut Transaction));
    let changes: [Change; 6] = [
        ("payload", |tx| tx.payload = vec![1]),
        ("gas", |tx| tx.gas = 1),
        ("subnetwork", |tx| tx.subnetwork_id = SubnetworkId::from_byte(1)),
        ("lock time", |tx| tx.lock_time = 1),
        ("sequence of an asset", |tx| tx.inputs[FIRST_FREE].sequence = 1),
        ("value of the change", |tx| tx.outputs[FIRST_FREE + 1].value -= 1),
    ];
    for (name, change) in changes {
        let mut tx = signed.tx.clone();
        change(&mut tx);
        tx.finalize();
        assert_ne!(engine_hash(&tx, &signed.entries, AT_OTS_CONTROLLER), signed.witness.m, "{name}");
        assert_rejected(&tx, &signed.entries, AT_OTS_CONTROLLER);
    }
}

#[test]
fn the_hash_leaves_out_the_amounts_of_the_other_inputs() {
    // The shipped commitment repeats every input's value, so that a signer
    // misled about an amount signs something the chain refuses. The
    // engine's hash covers only the amount of the input it is made for.
    // A wallet told a wrong amount for the asset computes the same `m`,
    // and its signature passes.
    let signed = signed_payment(variant(), 0x1c, 1, 1);
    let mut told = signed.entries.clone();
    told[FIRST_FREE] = UtxoEntry::new(told[FIRST_FREE].amount + KAS, told[FIRST_FREE].script_public_key.clone(), 1, false, None);
    assert_eq!(engine_hash(&signed.tx, &told, AT_OTS_CONTROLLER), signed.witness.m);
    assert_accepted(&signed.tx, &signed.entries);
}

// ---------------------------------------------------------------------------
// Each helper check is needed
// ---------------------------------------------------------------------------

#[test]
fn without_the_check_against_the_engine_a_redirected_output_passes() {
    let weak = weakened(&[ENGINE_CHECK]);
    let signed = signed_payment(weak, 0x20, 1, 1);
    assert_accepted(&redirected(&signed), &signed.entries);
}

#[test]
fn without_the_check_against_m_a_fresh_helper_signature_with_the_old_m_passes() {
    let weak = weakened(&[STACK_CHECK]);
    let signed = signed_payment(weak, 0x22, 1, 1);
    let mut tx = redirected(&signed);
    let new = engine_hash(&tx, &signed.entries, AT_OTS_CONTROLLER);
    let witness = Witness { helper: schnorr(&HELPER_SECRET, new), ..signed.witness.clone() };
    put(weak, &mut tx, &signed.layout, &witness);
    assert_accepted(&tx, &signed.entries);
}

// ---------------------------------------------------------------------------
// No bounds
// ---------------------------------------------------------------------------

#[test]
fn a_spend_of_more_than_sixteen_inputs_passes() {
    let signed = signed_payment(variant(), 0x30, 18, 1);
    assert_eq!(signed.tx.inputs.len(), 20);
    assert!(signed.tx.inputs.len() > bounds().inputs);
    assert_accepted(&signed.tx, &signed.entries);
}

#[test]
fn a_spend_of_more_than_eight_outputs_passes() {
    let signed = signed_payment(variant(), 0x32, 1, 10);
    assert_eq!(signed.tx.outputs.len(), 13);
    assert!(signed.tx.outputs.len() > bounds().outputs);
    assert_accepted(&signed.tx, &signed.entries);
}

// ---------------------------------------------------------------------------
// Measured beside the shipped controller
// ---------------------------------------------------------------------------

/// The line that names the helper key.
const HELPER_KEY: &str =
    "        pubkey helper_key = pubkey(byte[32](0x79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798));\n";

/// The benchmark's payment of `assets` assets through the shipped
/// controller, assembled and checked as the benchmark does.
fn measure_shipped(tag: u8, assets: usize) -> Measurement {
    let kit = kit();
    let (plan, chain) = payment(&kit, tag, assets, 1);
    let tx = plan.prove(&kit, &signature(&kit, &plan, chain.key(0))).unwrap();
    Measurement::take(&tx, &plan.entries()).unwrap()
}

/// The same payment through the script of `scripts`, with the compute
/// budgets and the storage mass committed as the library commits them.
fn measure_variant(scripts: &'static Scripts, tag: u8, assets: usize) -> Measurement {
    let mut signed = signed_payment(scripts, tag, assets, 1);
    execute_transaction_with_covenants(&mut signed.tx, signed.entries.clone()).unwrap();
    commit_storage_mass(&mut signed.tx, &signed.entries).unwrap();
    // The committed budgets are not part of the engine's hash at version 1,
    // so `m` still matches.
    assert_eq!(engine_hash(&signed.tx, &signed.entries, AT_OTS_CONTROLLER), signed.witness.m);
    let measured = Measurement::take(&signed.tx, &signed.entries).unwrap();
    measured.check_relay_fee().unwrap();
    measured
}

fn thousands(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

fn row(name: &str, script_bytes: usize, measured: &Measurement) -> String {
    let numbers = [
        script_bytes as u64,
        measured.input_script_bytes[AT_OTS_CONTROLLER] as u64,
        measured.estimated_tx_bytes,
        measured.script_units[AT_OTS_CONTROLLER],
        measured.compute_mass,
        measured.transient_mass,
        measured.storage_mass,
        measured.relay_fee_floor_sompi,
    ];
    let cells: Vec<String> = numbers.into_iter().map(thousands).collect();
    format!("| {} | {name} | {} |", measured.inputs, cells.join(" | "))
}

/// Prints the table with `cargo test --offline -p kaa-controller-ots --test
/// engine_hash -- --nocapture measured`. Every number comes from the run.
#[test]
fn measured_beside_the_shipped_controller() {
    let shipped_bytes = scripts().script_bytes().unwrap();
    let variant_bytes = variant().script_bytes().unwrap();
    println!(
        "| Inputs | Controller | Script bytes | Controller witness bytes | Estimated tx bytes | Controller script units | Compute mass | Transient mass | Storage mass | Relay fee floor (sompi) |"
    );
    println!("| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    // The account and the controller are inputs of every spend, the rest
    // are assets. 16 inputs is the shipped bound.
    for (index, assets) in [1, 6, 14].into_iter().enumerate() {
        let tag = 0x40 + 4 * index as u8;
        println!("{}", row("shipped", shipped_bytes, &measure_shipped(tag, assets)));
        println!("{}", row("engine hash", variant_bytes, &measure_variant(variant(), tag + 1, assets)));
    }
    println!("{}", row("engine hash", variant_bytes, &measure_variant(variant(), 0x50, 18)));

    // What the two helper checks cost: the reference payment through a
    // copy without them. That copy checks nothing about `m`; it is
    // measured here and nowhere else.
    let unchecked = weakened(&[HELPER_KEY, ENGINE_CHECK, STACK_CHECK]);
    let with = measure_variant(variant(), 0x54, 1);
    let without = measure_variant(unchecked, 0x54, 1);
    println!("{}", row("engine hash without the two helper checks", unchecked.script_bytes().unwrap(), &without));
    println!(
        "\nThe two helper checks: {} script bytes, {} script units and {} compute mass in the reference payment.",
        variant_bytes - unchecked.script_bytes().unwrap(),
        with.script_units[AT_OTS_CONTROLLER] - without.script_units[AT_OTS_CONTROLLER],
        with.compute_mass - without.compute_mass
    );
}
