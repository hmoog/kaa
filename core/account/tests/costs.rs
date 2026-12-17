//! What the framework's own part of a transaction costs.
//!
//! The controller here is an open controller, a test fixture that checks nothing, so the totals say
//! nothing about a real account. The account's and the address's own numbers do: they are the same
//! under every controller.

mod common;

use common::*;
use kaa_devkit_argent::kcc20::{Token, TokenOutput, TokenState, Transfer};
use kaa_devkit_wallet::P2sh;
use kaa_testing::Measurement;
use kaspa_consensus_core::tx::TransactionOutput;

#[test]
fn the_account_and_each_coin_at_the_address_cost_a_fixed_amount_under_every_controller() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x11);
    let coins: Vec<_> =
        (0..3).map(|index| kit.deposit(account.id, 0x20 + index, 5 * KAS)).collect();

    let (one, entries) =
        spend(&kit, &account, &controller, None, &coins[..1], &[pay(5 * KAS - FEE)]);
    let one = Measurement::take(&one, &entries).unwrap();
    let (three, entries) = spend(&kit, &account, &controller, None, &coins, &[pay(15 * KAS - FEE)]);
    let three = Measurement::take(&three, &entries).unwrap();

    // The account's witness: its 101-byte script, which holds the controller ID, the one it names
    // next, and push framing. No signature.
    assert_eq!(one.input_script_bytes[0], 136);
    assert_eq!(one.script_units[0], three.script_units[0]);
    // The witness of a coin at the address: its 34-byte script and push framing.
    assert_eq!(one.input_script_bytes[2], 35);
    assert_eq!(three.input_script_bytes[2..], [35, 35, 35]);
    assert_eq!(three.script_units[2], three.script_units[4]);

    // Each further coin adds the same to the transaction.
    let per_coin = (three.estimated_tx_bytes - one.estimated_tx_bytes) / 2;
    assert_eq!(one.estimated_tx_bytes + 2 * per_coin, three.estimated_tx_bytes);
    println!(
        "account: {} witness bytes, {} units; coin at the address: {} witness bytes, {} units, {} transaction bytes each",
        one.input_script_bytes[0],
        one.script_units[0],
        one.input_script_bytes[2],
        one.script_units[2],
        per_coin
    );
    assert_eq!(
        (one.script_units[0], one.script_units[2], per_coin),
        (ACCOUNT_UNITS, COIN_UNITS, COIN_TX_BYTES)
    );
}

/// Script units the account's entry uses, as the pinned engine counts them.
const ACCOUNT_UNITS: u64 = 906;
/// Script units the address's entry uses.
const COIN_UNITS: u64 = 102;
/// Transaction bytes one more coin at the address adds.
const COIN_TX_BYTES: u64 = 89;

#[test]
fn a_token_transfer_costs_what_the_token_program_costs() {
    let kit = token_kit();
    let (account, controller) = open_account(&kit, 0x11);
    let coin = kit.deposit(account.id, 0x12, 10 * KAS);
    let mut minter = Minter::launch(&kit, 0x13);
    let at_address =
        |amount| TokenState::held_at(&kit, account.id, amount, Token::EXTENSION).unwrap();
    let by_id = |amount| TokenState::held_by(account.id, amount, Token::EXTENSION);
    let bob = |amount| TokenState::key_held(&[0xb2; 32], amount);
    // The account's transaction with one coin and its change, and the same with `transfers` behind
    // it. The fee is the same 0.15 KAS in all.
    let fee = 3 * FEE;
    let measure = |transfers: &[Transfer]| {
        let (spent, created): (usize, usize) =
            transfers.iter().fold((0, 0), |(spent, created), transfer| {
                (spent + transfer.inputs.len(), created + transfer.outputs.len())
            });
        let back = 10 * KAS - fee + spent as u64 * TokenOutput::SOMPI
            - created as u64 * TokenOutput::SOMPI;
        let change = TransactionOutput::new(
            back,
            kit.framework.address(account.id).unwrap().script_public_key(),
        );
        let (tx, entries) = token_spend(
            &kit,
            &account,
            &controller,
            std::slice::from_ref(&coin),
            &[change],
            transfers,
        );
        Measurement::take(&tx, &entries).unwrap()
    };
    let plain = measure(&[]);

    // One token output in, one out, in each form.
    let held = minter.mint(&kit, 0x14, at_address(500));
    let one = measure(&[Transfer {
        inputs: vec![held.clone()],
        outputs: vec![TokenOutput::of(bob(500))],
    }]);
    let held_by_id = minter.mint(&kit, 0x15, by_id(500));
    let one_by_id = measure(&[Transfer {
        inputs: vec![held_by_id.clone()],
        outputs: vec![TokenOutput::of(bob(500))],
    }]);
    // One in, two out: a payment with the rest kept.
    let two_out = measure(&[Transfer {
        inputs: vec![held.clone()],
        outputs: vec![TokenOutput::of(bob(300)), TokenOutput::of(at_address(200))],
    }]);
    // Two in, one out: the second input is a delegator.
    let second = minter.mint(&kit, 0x16, at_address(100));
    let merged = measure(&[Transfer {
        inputs: vec![held.clone(), second],
        outputs: vec![TokenOutput::of(bob(600))],
    }]);
    let second = minter.mint(&kit, 0x17, by_id(100));
    let merged_by_id = measure(&[Transfer {
        inputs: vec![held_by_id, second],
        outputs: vec![TokenOutput::of(bob(600))],
    }]);

    let program = Token::reference().artifact.sil_abi.contracts["KCC20"].compiled.bytecode.len();
    let numbers = Numbers {
        program,
        leader_witness: one.input_script_bytes[3],
        leader_units: one.script_units[3],
        leader_witness_by_id: one_by_id.input_script_bytes[3],
        leader_units_by_id: one_by_id.script_units[3],
        delegator_witness: merged.input_script_bytes[4],
        delegator_units: merged.script_units[4],
        delegator_witness_by_id: merged_by_id.input_script_bytes[4],
        delegator_units_by_id: merged_by_id.script_units[4],
        transfer_tx_bytes: one.estimated_tx_bytes - plain.estimated_tx_bytes,
        output_tx_bytes: two_out.estimated_tx_bytes - one.estimated_tx_bytes,
        delegator_tx_bytes: merged.estimated_tx_bytes - one.estimated_tx_bytes,
    };
    println!("{numbers:#?}");
    println!(
        "account transaction, one coin: {} bytes, compute mass {}, relay floor {} sompi; with one token output moved: {} bytes, \
         compute mass {}, transient mass {}, storage mass {}, relay floor {} sompi, {} per block by mass",
        plain.estimated_tx_bytes,
        plain.compute_mass,
        plain.relay_fee_floor_sompi,
        one.estimated_tx_bytes,
        one.compute_mass,
        one.transient_mass,
        one.storage_mass,
        one.relay_fee_floor_sompi,
        one.mass_only_txs_per_block
    );
    // The account and the coin cost what they cost without tokens.
    assert_eq!((one.script_units[0], one.script_units[2]), (ACCOUNT_UNITS, COIN_UNITS));
    // The fee of these fixtures reaches the default relay floor.
    for measured in [&one, &one_by_id, &two_out, &merged, &merged_by_id] {
        measured.check_relay_fee().unwrap();
    }
    assert_eq!(numbers, TOKEN_NUMBERS);
}

/// What moving tokens of the KCC-20 reference program adds to a transaction of an account, as the
/// pinned compiler and engine give it. The program is not this project's: another token costs what
/// its own program costs.
#[derive(Debug, PartialEq, Eq)]
struct Numbers {
    /// The token program's script.
    program: usize,
    /// The first token input of a transfer, held at the address: its witness with one new state in
    /// it, and the script units it uses.
    leader_witness: usize,
    leader_units: u64,
    /// The same, held by covenant ID.
    leader_witness_by_id: usize,
    leader_units_by_id: u64,
    /// A further token input of the same transfer.
    delegator_witness: usize,
    delegator_units: u64,
    delegator_witness_by_id: usize,
    delegator_units_by_id: u64,
    /// Transaction bytes that one token input and one token output add.
    transfer_tx_bytes: u64,
    /// Transaction bytes each further token output adds.
    output_tx_bytes: u64,
    /// Transaction bytes each further token input adds.
    delegator_tx_bytes: u64,
}

const TOKEN_NUMBERS: Numbers = Numbers {
    program: 4031,
    leader_witness: 4154,
    leader_units: 26324,
    leader_witness_by_id: 4153,
    leader_units_by_id: 26192,
    delegator_witness: 4040,
    delegator_units: 36983,
    delegator_witness_by_id: 4040,
    delegator_units_by_id: 36855,
    transfer_tx_bytes: 4295,
    output_tx_bytes: 193,
    delegator_tx_bytes: 4094,
};
