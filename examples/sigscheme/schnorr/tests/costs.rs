//! What the benchmark's reference payment costs with this controller.
//!
//! The payment is the one `examples/sigscheme/ots/examples/bench.rs` measures for the
//! one-time-signature sigscheme, with this controller in its place: the account and the controller
//! hold 20 KAS each, the account holds one coin of 100 KAS, 60 KAS go to a payee and the rest, less
//! a fee of 5,000,000 sompi, back to the account's address. The account names the controller
//! directly.
//!
//! The library assembles it, runs every input in Rusty Kaspa's script engine under its committed
//! budget and commits the storage mass. The masses are kaa-core-account's `Measurement::take` with
//! the pinned mainnet parameters. These are offline measurements: nothing is submitted anywhere.
//!
//! Run with `cargo test -p kaa-examples-sigscheme-schnorr --test costs -- --nocapture` to see the
//! table. The test fails if a number changes: read the change, then record the new number here and
//! in `README.md`.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, TransactionExt};
use kaa_examples_sigscheme_schnorr::{Schnorr, SchnorrState, Spend};
use kaa_testing::Measurement;
use kaspa_consensus_core::tx::{ScriptPublicKey, TransactionOutput};

const RESERVE_20: u64 = 20 * KAS;
const COIN_100: u64 = 100 * KAS;

/// What the run measured, recorded.
struct Recorded {
    script_bytes: usize,
    /// The opening of the controller: transaction bytes, compute, transient and storage mass.
    opening: (u64, u64, u64, u64),
    witness_bytes: [usize; 3],
    script_units: [u64; 3],
    tx_bytes: u64,
    compute_mass: u64,
    transient_mass: u64,
    storage_mass: u64,
    relay_fee_floor: u64,
    per_block: u64,
}

const RECORDED: Recorded = Recorded {
    script_bytes: 137,
    opening: (301, 1_671, 1_204, 1_502),
    witness_bytes: [123, 242, 35],
    script_units: [783, 101_399, 102],
    tx_bytes: 935,
    compute_mass: 3_405,
    transient_mass: 3_740,
    storage_mass: 2_631,
    relay_fee_floor: 340_500,
    per_block: 146,
};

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

#[test]
fn what_the_reference_payment_costs() {
    let kit = kit();
    let owner = key(0x61);
    let state = SchnorrState { key: public(0x61) };

    // The two openings, measured as the benchmark measures them.
    let controller_coin = Coin::funding(0x61, 1, RESERVE_20 + FEE);
    let controller_tx = Schnorr::genesis(
        &kit,
        &controller_coin,
        InputSigScript::ordinary(),
        &state,
        RESERVE_20,
        &[],
    )
    .unwrap();
    let controller = Schnorr::verify_genesis(&controller_tx, &kit, &state).unwrap();
    let opening =
        Measurement::take(&controller_tx, std::slice::from_ref(&controller_coin.utxo)).unwrap();
    let account_coin = Coin::funding(0x61, 3, RESERVE_20 + FEE);
    let account_state = kit.framework.account(controller.id).unwrap();
    let account_tx = AccountCoin::genesis(
        &kit,
        &account_coin,
        InputSigScript::ordinary(),
        &account_state,
        RESERVE_20,
        &[],
    )
    .unwrap();
    let account = AccountCoin::verify_genesis(&account_tx, &account_state).unwrap();
    let coin = kit.deposit(account.id, 0x62, COIN_100);

    let plan = Plan {
        spend: Spend {
            account: account.clone(),
            path: vec![],
            repair: false,
            signer: controller.clone(),
            next_controller: None,
            close: false,
            next: SchnorrState { key: state.key },
            coins: vec![coin],
            transfers: vec![],
        },
        outputs: vec![
            TransactionOutput::new(60 * KAS, ScriptPublicKey::ordinary()),
            TransactionOutput::new(
                COIN_100 - 60 * KAS - FEE,
                kit.framework.address(account.id).unwrap().script_public_key(),
            ),
        ],
        lock_time: 0,
        output_order: vec![],
    };
    let signature = plan.sign(&kit, &owner).unwrap();
    let mut tx = plan.prove(&kit, &signature).unwrap();
    // `prove` committed the storage mass already. Committing it again changes nothing.
    let committed = tx.storage_mass();
    tx.commit_storage_mass(&plan.entries()).unwrap();
    assert_eq!(tx.storage_mass(), committed);
    let measured = Measurement::take(&tx, &plan.entries()).unwrap();
    measured.check_relay_fee().unwrap();
    assert_eq!((measured.inputs, measured.outputs), (3, 4));
    assert_eq!(measured.fee_sompi, FEE);

    let script_bytes = scripts().script_len().unwrap();
    println!("| What | Measured |\n| --- | ---: |");
    println!("| Script of the Schnorr sigscheme | {} bytes |", thousands(script_bytes as u64));
    println!(
        "| Opening of the controller: transaction bytes | {} |",
        thousands(opening.estimated_tx_bytes)
    );
    println!(
        "| Opening of the controller: compute, transient, storage mass | {} / {} / {} |",
        thousands(opening.compute_mass),
        thousands(opening.transient_mass),
        thousands(opening.storage_mass)
    );
    println!("| Payment: inputs, outputs | {}, {} |", measured.inputs, measured.outputs);
    println!(
        "| Payment: transaction bytes (estimated serialized size) | {} |",
        thousands(measured.estimated_tx_bytes)
    );
    for (index, name) in ["account", "Schnorr sigscheme", "address"].iter().enumerate() {
        println!(
            "| Payment: input {index}, the {name}: witness bytes, script units | {}, {} |",
            thousands(measured.input_script_bytes[index] as u64),
            thousands(measured.script_units[index])
        );
    }
    println!("| Payment: compute mass | {} |", thousands(measured.compute_mass));
    println!("| Payment: transient mass | {} |", thousands(measured.transient_mass));
    println!("| Payment: storage mass | {} |", thousands(measured.storage_mass));
    println!("| Payment: fee | {} sompi |", thousands(measured.fee_sompi));
    println!("| Payment: relay fee floor | {} sompi |", thousands(measured.relay_fee_floor_sompi));
    println!(
        "| Payment: transactions per block, by mass alone | {} |",
        measured.mass_only_txs_per_block
    );

    assert_eq!(script_bytes, RECORDED.script_bytes);
    assert_eq!(
        (
            opening.estimated_tx_bytes,
            opening.compute_mass,
            opening.transient_mass,
            opening.storage_mass
        ),
        RECORDED.opening
    );
    assert_eq!(measured.input_script_bytes, RECORDED.witness_bytes);
    assert_eq!(measured.script_units, RECORDED.script_units);
    assert_eq!(measured.estimated_tx_bytes, RECORDED.tx_bytes);
    assert_eq!(measured.compute_mass, RECORDED.compute_mass);
    assert_eq!(measured.transient_mass, RECORDED.transient_mass);
    assert_eq!(measured.storage_mass, RECORDED.storage_mass);
    assert_eq!(measured.relay_fee_floor_sompi, RECORDED.relay_fee_floor);
    assert_eq!(measured.mass_only_txs_per_block, RECORDED.per_block);
}
