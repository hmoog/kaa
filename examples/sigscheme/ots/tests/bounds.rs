//! A signature has no bound on the inputs and outputs it covers.
//!
//! The sigscheme's script signs the engine's signing hash of the transaction, and it reads no input
//! and no output by index but its own successor's. So nothing in it counts the inputs or the
//! outputs of a spend: the mass limits of a transaction bound them, and nothing else.
//!
//! Inputs are run in Rusty Kaspa's script engine, here under the compute budgets the transaction
//! commits to. Nothing is submitted anywhere, and every key here is a public test value. One-time
//! keys sign raw, with no journal.
//!
//! Observed with the pinned compiler, as the first two tests print them under `--nocapture`:
//!
//!   30 coins, 1 payee    32 inputs, 3 outputs    11,820 tx bytes
//!       compute mass 14,620
//!   1 coin, 12 payees    3 inputs, 14 outputs    9,811 tx bytes
//!       compute mass 16,571
//!
//! The sigscheme's script units vary a little with the signature. The numbers are measurements, not
//! limits the tests assert.

mod common;

use common::*;
use kaa_core_account::Account;
use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{Coin, Live};
use kaa_examples_sigscheme_ots::Ots;
use kaa_testing::Measurement;
use kaspa_consensus_core::tx::TransactionOutput;

/// `count` deposits that together hold `total`.
fn deposits(kit: &Kit<'_>, account: &Live<Account>, count: usize, total: u64) -> Vec<Coin> {
    (0..count).map(|i| kit.deposit(account.id, 0x80 + i as u8, total / count as u64)).collect()
}

/// `count` payments that together take everything `coins` hold but the fixtures' fee.
fn payments(coins: &[Coin], count: usize) -> Vec<TransactionOutput> {
    let total: u64 = coins.iter().map(|coin| coin.utxo.amount).sum::<u64>() - FEE;
    let each = total / count as u64;
    let mut outputs: Vec<TransactionOutput> = (0..count).map(|_| pay(each)).collect();
    outputs[0].value += total - each * count as u64;
    outputs
}

/// A spend of `count` deposits holding `total` to `payees` payees, for the fixtures' fee, signed
/// and assembled, and checked as a mempool would: every script under its committed budget, the mass
/// limits and the relay fee floor.
fn proven(kit: &Kit<'_>, count: usize, payees: usize, total: u64) -> Measurement {
    let chain = Chain::new(0x10, 2);
    let (account, signer): (Live<Account>, Live<Ots>) = open_account(kit, 0x71, chain.head());
    let coins = deposits(kit, &account, count, total);
    let outputs = payments(&coins, payees);
    let plan: Plan = spend(&account, &signer, chain.after(0), coins, outputs);
    let tx = plan.prove(kit, &signature(kit, &plan, chain.key(0))).unwrap();
    let measured = Measurement::take(&tx, &plan.entries()).unwrap();
    println!(
        "{count} coins, {payees} payees: {} inputs, {} outputs, {} tx bytes, controller {} script units, compute mass {}, relay floor {} sompi",
        measured.inputs,
        measured.outputs,
        measured.estimated_tx_bytes,
        measured.script_units[AT_OTS],
        measured.compute_mass,
        measured.relay_fee_floor_sompi
    );
    measured
}

#[test]
fn a_spend_of_thirty_two_inputs_passes() {
    let measured = proven(&kit(), 30, 1, 70 * KAS);
    assert_eq!((measured.inputs, measured.outputs), (32, 3));
}

#[test]
fn a_spend_of_fourteen_outputs_passes() {
    // Larger payees than elsewhere, so that small outputs do not raise the relay floor above the
    // fixtures' fee.
    let measured = proven(&kit(), 1, 12, 700 * KAS);
    assert_eq!((measured.inputs, measured.outputs), (3, 14));
}

#[test]
fn the_controller_runs_about_the_same_units_however_large_the_spend() {
    // The engine charges the script the same for the signing hash, whatever the transaction it
    // hashes. What still varies between spends is small: the one-time signature, which differs with
    // what it signs.
    let kit = kit();
    let units: Vec<u64> = [(1, 1), (30, 1), (1, 12)]
        .into_iter()
        .map(|(count, payees)| proven(&kit, count, payees, 700 * KAS).script_units[AT_OTS])
        .collect();
    let (low, high) = (units.iter().min().unwrap(), units.iter().max().unwrap());
    println!("controller script units: {units:?}");
    assert!(high - low < 1_000, "{units:?}");
}
