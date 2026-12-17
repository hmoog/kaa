//! What the framework's own part of a transaction costs.
//!
//! The controller here is an open controller, a test fixture that checks nothing, so the totals say
//! nothing about a real account. The account's and the address's own numbers do: they are the same
//! under every controller.

mod common;

use common::*;
use kaa_core_account::AccountOperation::Keep;
use kaa_testing::Measurement;

#[test]
fn the_account_and_each_coin_at_the_address_cost_a_fixed_amount_under_every_controller() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x11);
    let coins: Vec<_> =
        (0..3).map(|index| kit.deposit(account.id, 0x20 + index, 5 * KAS)).collect();

    let (one, entries) =
        spend(&kit, &account, &controller, Keep, &coins[..1], &[pay(5 * KAS - FEE)]);
    let one = Measurement::take(&one, &entries).unwrap();
    let (three, entries) = spend(&kit, &account, &controller, Keep, &coins, &[pay(15 * KAS - FEE)]);
    let three = Measurement::take(&three, &entries).unwrap();

    // The account's witness: its 89-byte script, which holds the controller ID, the one it names
    // next, and push framing. No signature.
    assert_eq!(one.input_script_bytes[0], 124);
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
const ACCOUNT_UNITS: u64 = 824;
/// Script units the address's entry uses.
const COIN_UNITS: u64 = 102;
/// Transaction bytes one more coin at the address adds.
const COIN_TX_BYTES: u64 = 89;
