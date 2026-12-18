//! The account's address: a coin there leaves only beside its account.
//!
//! Every controller here is an open controller, a test fixture that checks nothing. So whatever
//! keeps a coin at the address in place below is the address script and the account's, and nothing
//! else.

use kaa_core_account::AccountOperation::Keep;
use kaa_devkit_wallet::{Coin, Live};
use kaa_testing::{open::*, *};
use kaspa_consensus_core::tx::{ScriptPublicKey, TransactionOutput, UtxoEntry};

/// An output that pays `value` to somebody who is not in the test.
fn taken(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::other())
}

#[test]
fn a_coin_at_the_address_is_spent_only_beside_its_account() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x31);
    let coin = kit.deposit(account.id, 0x32, 5 * KAS);
    let held = Extra::address(account.id, coin.clone());

    // Alone.
    let (tx, entries) = raw(std::slice::from_ref(&held), &[taken(5 * KAS - FEE)]);
    assert_rejected(&tx, &entries, 0);

    // Beside an ordinary coin, in front of it or behind it.
    let ordinary = Extra::ordinary(Coin::ordinary(0x33, KAS));
    let (tx, entries) = raw(&[ordinary.clone(), held.clone()], &[taken(6 * KAS - FEE)]);
    tx.assert_passes(&entries, 0);
    assert_rejected(&tx, &entries, 1);
    let (tx, entries) = raw(&[held.clone(), ordinary], &[taken(6 * KAS - FEE)]);
    assert_rejected(&tx, &entries, 0);

    // Beside the controller its account names, without the account. The controller has no
    // objection: it is an open controller. The coin asks for the account, and not for whatever the
    // account follows.
    let (tx, entries) = raw(
        &[Extra::controller(&controller), held.clone()],
        &[controller_output(&kit, &controller, 0), taken(5 * KAS - FEE)],
    );
    tx.assert_passes(&entries, 0);
    assert_rejected(&tx, &entries, 1);

    // Beside a coin that holds the account's script and is not the account. Anybody can pay to that
    // script. The coin asks for the ID, which a payment cannot put on a coin, and such a coin
    // cannot be spent anyway.
    let copy = Live {
        coin: Coin {
            outpoint: Coin::ordinary(0x34, 0).outpoint,
            utxo: UtxoEntry::new(
                RESERVE,
                account.coin.utxo.script_public_key.clone(),
                0,
                false,
                None,
            ),
        },
        ..account.clone()
    };
    let (tx, entries) = raw(
        &[Extra::account(&copy, Keep), Extra::controller(&controller), held.clone()],
        &[
            TransactionOutput::new(RESERVE, copy.coin.utxo.script_public_key.clone()),
            controller_output(&kit, &controller, 1),
            taken(5 * KAS - FEE),
        ],
    );
    assert_rejected(&tx, &entries, 0);
    assert_rejected(&tx, &entries, 2);

    // Beside another account, in a transaction that is complete without it: the other account, its
    // controller and its own coin. All three pass. The coin of the first account does not.
    let (other, others) = open_account(&kit, 0x35);
    let own = kit.deposit(other.id, 0x36, 3 * KAS);
    let (mut inputs, outputs) =
        honest(&kit, &other, &others, std::slice::from_ref(&own), &[taken(8 * KAS - FEE)]);
    inputs.push(held.clone());
    let (tx, entries) = raw(&inputs, &outputs);
    for index in 0..3 {
        tx.assert_passes(&entries, index);
    }
    assert_rejected(&tx, &entries, 3);

    // The same coin under the other account's witness: the receive script is the hash of one redeem
    // script, and that one names the first account.
    *inputs.last_mut().unwrap() = Extra::address(other.id, coin.clone());
    let (tx, entries) = raw(&inputs, &outputs);
    assert_rejected(&tx, &entries, 3);

    // Beside another account that names the very same controller. A coin belongs to an account, and
    // not to a controller.
    let sibling = kit.open_account(0x37, controller.id);
    let (mut inputs, outputs) = honest(&kit, &sibling, &controller, &[], &[taken(5 * KAS - FEE)]);
    inputs.push(held);
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_passes(&entries, 0);
    tx.assert_passes(&entries, 1);
    assert_rejected(&tx, &entries, 2);

    // Beside its account.
    let (tx, entries) = spend(&kit, &account, &controller, Keep, &[coin], &[pay(5 * KAS - FEE)]);
    tx.assert_accepted(&entries);
}

#[test]
fn one_account_input_releases_many_coins_wherever_they_stand() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x41);
    let coins: Vec<Coin> =
        (0..6).map(|n| kit.deposit(account.id, 0x42 + n, u64::from(n + 1) * KAS)).collect();
    let total = 21 * KAS;
    assert_eq!(coins.iter().map(|coin| coin.utxo.amount).sum::<u64>(), total);

    // Six deposits from six payers leave in one transaction. The account is spent once.
    let (tx, entries) = spend(&kit, &account, &controller, Keep, &coins, &[pay(total - FEE)]);
    tx.assert_accepted(&entries);
    assert_eq!(tx.inputs.len(), 8);
    assert_eq!(entries.iter().filter(|entry| entry.covenant_id == Some(account.id)).count(), 1);

    // A coin has no place of its own. Here ordinary coins stand between the controller and the
    // coins, and between one coin and the next.
    let (mut inputs, outputs) = honest(&kit, &account, &controller, &[], &[taken(5 * KAS - FEE)]);
    inputs.push(Extra::ordinary(Coin::ordinary(0x51, KAS)));
    inputs.push(Extra::address(account.id, coins[0].clone()));
    inputs.push(Extra::ordinary(Coin::ordinary(0x52, KAS)));
    inputs.push(Extra::address(account.id, coins[1].clone()));
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_accepted(&entries);

    // A coin in front of the account passes as well, and so does the account behind it, beside a
    // controller that receives the reference to input 1.
    let coin = Extra::address(account.id, coins[2].clone());
    let (tx, entries) = raw(
        &[
            coin.clone(),
            Extra::account(&account, Keep),
            Extra::controller_asked(&controller, caller_at(1, false)),
        ],
        &[
            taken(3 * KAS - FEE),
            account_output(&account, &account.state, RESERVE, 1),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_accepted(&entries);

    // And a coin between the account and its controller.
    let (tx, entries) = raw(
        &[Extra::account(&account, Keep), coin, Extra::controller(&controller)],
        &[
            account_output(&account, &account.state, RESERVE, 0),
            taken(3 * KAS - FEE),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_accepted(&entries);
}
