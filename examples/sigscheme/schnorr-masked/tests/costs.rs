//! What the benchmark's reference payment costs with this controller.
//!
//! The payment is the one kaa-examples-sigscheme-ots's benchmark measures
//! (`examples/sigscheme/ots/examples/bench.rs`): the account and its controller hold 20 KAS each,
//! one coin of 100 KAS pays 60 KAS to a payee, and 39.95 KAS go back to the account's address as
//! change. The fee is 0.05 KAS. The account names the controller directly.
//!
//! `cargo test -p kaa-examples-sigscheme-schnorr-masked --test costs -- --nocapture` prints the
//! numbers. The test fails if one of them changes. Every key is a public test value, every
//! signature is deterministic, and the transaction is run in Rusty Kaspa's script engine under the
//! budgets the library commits and measured with the pinned mainnet mass parameters. That is
//! offline arithmetic, not a node. Nothing is submitted anywhere.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, TransactionExt};
use kaa_examples_sigscheme_schnorr_masked::SchnorrMasked;
use kaa_testing::Measurement;
use kaspa_consensus_core::tx::TransactionOutput;

const RESERVE_20: u64 = 20 * KAS;
const DEPOSIT: u64 = 100 * KAS;
const PAID: u64 = 60 * KAS;

/// What the test prints, in order, and asserts.
#[derive(Debug, PartialEq, Eq)]
struct Recorded {
    script_bytes: usize,
    controller_witness_bytes: usize,
    tx_bytes: u64,
    controller_script_units: u64,
    compute_mass: u64,
    transient_mass: u64,
    storage_mass: u64,
    relay_fee_floor_sompi: u64,
    txs_per_block: u64,
}

const RECORDED: Recorded = Recorded {
    script_bytes: 170,
    controller_witness_bytes: 311,
    tx_bytes: 1017,
    controller_script_units: 101_864,
    compute_mass: 3487,
    transient_mass: 4068,
    storage_mass: 2631,
    relay_fee_floor_sompi: 348_700,
    txs_per_block: 143,
};

#[test]
fn what_the_reference_payment_costs() {
    let kit = kit();
    let (key, next) = (Key(0x11), Key(0x12));

    let state = key.state();
    let opening = SchnorrMasked::genesis(
        &kit,
        &Coin::funding(0x20, 1, RESERVE_20 + FEE),
        InputSigScript::ordinary(),
        &state,
        RESERVE_20,
        &[],
    )
    .unwrap();
    let signer = SchnorrMasked::verify_genesis(&opening, &kit, &state).unwrap();
    let funding_account = Coin::funding(0x20, 3, RESERVE_20 + FEE);
    let account_opening = AccountCoin::genesis(
        &kit,
        &funding_account,
        InputSigScript::ordinary(),
        &kit.framework.account(signer.id).unwrap(),
        RESERVE_20,
        &[],
    )
    .unwrap();
    let account =
        AccountCoin::verify_genesis(&account_opening, &kit.framework.account(signer.id).unwrap())
            .unwrap();
    let coin = kit.deposit(account.id, 0x21, DEPOSIT);

    let outputs = vec![
        pay(PAID),
        TransactionOutput::new(
            DEPOSIT - PAID - FEE,
            kit.framework.address(account.id).unwrap().script_public_key(),
        ),
    ];
    let plan = plan(&account, &signer, next, vec![coin.clone()], outputs);
    let m = plan.signing_hash(&kit).unwrap();
    let tx = plan.prove(&kit, &key.signed(&m)).unwrap();
    let entries = plan.entries();

    // The library committed the storage mass: committing it again changes nothing.
    let mut again = tx.clone();
    again.commit_storage_mass(&entries).unwrap();
    assert_eq!(again.storage_mass(), tx.storage_mass());
    let measured = Measurement::take(&tx, &entries).unwrap();
    measured.check_relay_fee().unwrap();
    assert_eq!((measured.inputs, measured.outputs), (3, 4));
    assert_eq!(measured.fee_sompi, FEE);
    assert_eq!(Coin::from_output(&tx, AT_CONTROLLER as u32).unwrap().utxo.amount, RESERVE_20);

    let recorded = Recorded {
        script_bytes: scripts().script_len().unwrap(),
        controller_witness_bytes: measured.input_script_bytes[AT_CONTROLLER],
        tx_bytes: measured.estimated_tx_bytes,
        controller_script_units: measured.script_units[AT_CONTROLLER],
        compute_mass: measured.compute_mass,
        transient_mass: measured.transient_mass,
        storage_mass: measured.storage_mass,
        relay_fee_floor_sompi: measured.relay_fee_floor_sompi,
        txs_per_block: measured.mass_only_txs_per_block,
    };
    println!("{recorded:#?}");
    println!("witness bytes of each input, in order: {:?}", measured.input_script_bytes);
    println!("script units of each input, in order: {:?}", measured.script_units);
    println!("fee: {} sompi", measured.fee_sompi);
    for (name, tx, spent) in [
        ("controller opening", &opening, Coin::funding(0x20, 1, RESERVE_20 + FEE).utxo),
        ("account opening", &account_opening, funding_account.utxo.clone()),
    ] {
        let opened = Measurement::take(tx, std::slice::from_ref(&spent)).unwrap();
        println!(
            "{name}: {} bytes, compute mass {}, storage mass {}",
            opened.estimated_tx_bytes, opened.compute_mass, opened.storage_mass
        );
    }
    assert_eq!(recorded, RECORDED);
}
