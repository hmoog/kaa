//! The account's address: what the receive script and the address scheme give.
//!
//! Every controller here is an open controller, a test fixture that checks nothing. So whatever
//! keeps a coin at the address in place below is the address script and the account's, and nothing
//! else. The last test is the other side: what the two scripts leave to the controller.

mod common;

use argent_runtime::InputSigScript;
use common::*;
use kaa_core_account::Address;
use kaa_devkit_argent::Kit;
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh};
use kaspa_addresses::{Prefix, Version};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, ScriptPublicKey, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{pay_to_address_script, pay_to_script_hash_signature_script};

/// An output that pays `value` to somebody who is not in the test.
fn taken(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::other())
}

#[test]
fn the_receive_address_depends_on_the_account_id_alone() {
    let kit = kit();
    let (account, first) = open_account(&kit, 0x11);
    let script = kit.framework.address(account.id).unwrap().script_public_key();
    let address = kit.framework.address(account.id).unwrap().p2sh(Prefix::Testnet);

    // The address is the P2SH address of the script. Any wallet can pay it.
    assert_eq!(address.version, Version::ScriptHash);
    assert_eq!(address.prefix, Prefix::Testnet);
    assert_eq!(pay_to_address_script(&address), script);
    // The network changes how the address is spelled, and not the script.
    let mainnet = kit.framework.address(account.id).unwrap().p2sh(Prefix::Mainnet);
    assert_ne!(mainnet.to_string(), address.to_string());
    assert_eq!(pay_to_address_script(&mainnet), script);

    // Two accounts have two addresses, even when both name one controller.
    let sibling = open_account_naming(&kit, 0x12, first.id);
    assert_eq!(sibling.account, account.account);
    assert_ne!(kit.framework.address(sibling.id).unwrap().script_public_key(), script);
    assert_ne!(kit.framework.address(sibling.id).unwrap().p2sh(Prefix::Testnet), address);

    // No controller is in the script. A kit that knows no controller derives the same.
    let bare = Kit::new(&[]).unwrap();
    assert_eq!(bare.framework.address(account.id).unwrap().script_public_key(), script);

    // The account is pointed at another controller. Its script changes and its ID does not, so its
    // address does not.
    let before = kit.deposit(account.id, 0x13, 5 * KAS);
    let second = open_controller(&kit, 0x14);
    let (tx, entries) = spend(&kit, &account, &first, Some(second.id), &[], &[]);
    tx.assert_accepted(&entries);
    let moved = account.successor(&account.next_account(second.id).unwrap(), &tx, 0).unwrap();
    assert_eq!(moved.id, account.id);
    assert_ne!(moved.coin.utxo.script_public_key, account.coin.utxo.script_public_key);
    assert_eq!(kit.framework.address(moved.id).unwrap().p2sh(Prefix::Testnet), address);

    // What was paid before the move and what is paid after sit at one script, and leave together
    // beside the moved account.
    let after = kit.deposit(moved.id, 0x15, 3 * KAS);
    assert_eq!(after.utxo.script_public_key, before.utxo.script_public_key);
    let (tx, entries) = spend(&kit, &moved, &second, None, &[before, after], &[pay(8 * KAS - FEE)]);
    tx.assert_accepted(&entries);

    // Zero is no account's ID. The kit gives it no script and no address.
    assert_eq!(
        kit.framework.address(Hash::default()).unwrap_err().to_string(),
        "an address needs a nonzero account ID"
    );
    assert!(kit.framework.address_commitment(Hash::default()).is_err());
    assert!(kit.framework.check_coins(Hash::default(), &[]).is_err());
    // kaa-core-account builds the script for zero, as it builds any. A coin paid there is not
    // released by an ordinary coin, whose covenant ID reads as zero, and not by an account.
    let redeem = Address::default().redeem_script().to_vec();
    let nowhere = Address::default().script_public_key();
    let nobody = Coin {
        outpoint: Coin::ordinary(0x16, 0).outpoint,
        utxo: UtxoEntry::new(5 * KAS, nowhere, 0, false, None),
    };
    let stuck = Extra {
        unlock: pay_to_script_hash_signature_script(redeem, vec![]).unwrap(),
        coin: nobody,
    };
    let (tx, entries) =
        raw(&[Extra::ordinary(Coin::ordinary(0x17, KAS)), stuck.clone()], &[taken(6 * KAS - FEE)]);
    assert_rejected(&tx, &entries, 1);
    let (mut inputs, outputs) = honest(&kit, &moved, &second, &[], &[taken(5 * KAS - FEE)]);
    inputs.push(stuck);
    let (tx, entries) = raw(&inputs, &outputs);
    assert_rejected(&tx, &entries, 2);
}

#[test]
fn a_deposit_is_an_ordinary_payment() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x21);

    // The payer needs the address and nothing else: no contract, no kit, nothing from the account's
    // owner.
    let address = kit.framework.address(account.id).unwrap().p2sh(Prefix::Testnet);
    let payer = Coin::ordinary(0x22, 5 * KAS + FEE);
    let (tx, entries) = raw(
        &[Extra::ordinary(payer.clone())],
        &[TransactionOutput::new(5 * KAS, pay_to_address_script(&address))],
    );
    tx.assert_accepted(&entries);

    // One ordinary input, signed by the payer. The account has no key, and none was used.
    assert_eq!(tx.inputs.len(), 1);
    assert_eq!(tx.inputs[0].previous_outpoint, payer.outpoint);
    assert_eq!(entries[0].script_public_key, ScriptPublicKey::ordinary());
    assert_eq!(entries[0].covenant_id, None);
    // One output, which belongs to no covenant.
    assert_eq!(tx.outputs.len(), 1);
    assert_eq!(tx.outputs[0].covenant, None);
    // Neither the account nor the controller is spent. Both are where they were, and a deposit
    // never waits for either.
    for untouched in [&account.coin, &controller.coin] {
        assert!(tx.inputs.iter().all(|input| input.previous_outpoint != untouched.outpoint));
    }

    // What the payment made is a coin at the account's address.
    let coin = Coin::from_output(&tx, 0).unwrap();
    assert_eq!(coin.utxo.covenant_id, None);
    kit.framework.check_coins(account.id, std::slice::from_ref(&coin)).unwrap();
    // The fixture the other tests deposit with makes the same output.
    assert_eq!(kit.deposit_tx(account.id, 0x22, 5 * KAS).0.outputs, tx.outputs);

    // It leaves beside the account, which was not asked when it came.
    let (tx, entries) = spend(&kit, &account, &controller, None, &[coin], &[pay(5 * KAS - FEE)]);
    tx.assert_accepted(&entries);
}

#[test]
fn a_coin_at_the_address_is_spent_only_beside_its_account() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x31);
    let coin = kit.deposit(account.id, 0x32, 5 * KAS);
    let held = Extra::address(&kit, account.id, coin.clone());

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
    let copy = AccountCoin {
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
        &[
            Extra::account(&copy, copy.account.controller),
            Extra::controller(&controller),
            held.clone(),
        ],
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
    *inputs.last_mut().unwrap() = Extra::address(&kit, other.id, coin.clone());
    let (tx, entries) = raw(&inputs, &outputs);
    assert_rejected(&tx, &entries, 3);

    // Beside another account that names the very same controller. A coin belongs to an account, and
    // not to a controller.
    let sibling = open_account_naming(&kit, 0x37, controller.id);
    let (mut inputs, outputs) = honest(&kit, &sibling, &controller, &[], &[taken(5 * KAS - FEE)]);
    inputs.push(held);
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_passes(&entries, 0);
    tx.assert_passes(&entries, 1);
    assert_rejected(&tx, &entries, 2);

    // Beside its account.
    let (tx, entries) = spend(&kit, &account, &controller, None, &[coin], &[pay(5 * KAS - FEE)]);
    tx.assert_accepted(&entries);
}

#[test]
fn one_account_input_releases_many_coins_anywhere_behind_the_controller() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x41);
    let coins: Vec<Coin> =
        (0..6).map(|n| kit.deposit(account.id, 0x42 + n, u64::from(n + 1) * KAS)).collect();
    let total = 21 * KAS;
    assert_eq!(coins.iter().map(|coin| coin.utxo.amount).sum::<u64>(), total);

    // Six deposits from six payers leave in one transaction. The account is spent once.
    let (tx, entries) = spend(&kit, &account, &controller, None, &coins, &[pay(total - FEE)]);
    tx.assert_accepted(&entries);
    assert_eq!(tx.inputs.len(), 8);
    assert_eq!(entries.iter().filter(|entry| entry.covenant_id == Some(account.id)).count(), 1);

    // A coin has no place of its own. Here ordinary coins stand between the controller and the
    // coins, and between one coin and the next.
    let (mut inputs, outputs) = honest(&kit, &account, &controller, &[], &[taken(5 * KAS - FEE)]);
    inputs.push(Extra::ordinary(Coin::ordinary(0x51, KAS)));
    inputs.push(Extra::address(&kit, account.id, coins[0].clone()));
    inputs.push(Extra::ordinary(Coin::ordinary(0x52, KAS)));
    inputs.push(Extra::address(&kit, account.id, coins[1].clone()));
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_accepted(&entries);

    // A coin in front of the account passes as well, and so does the account behind it, with its
    // controller right after it.
    let coin = Extra::address(&kit, account.id, coins[2].clone());
    let (tx, entries) = raw(
        &[
            coin.clone(),
            Extra::account(&account, account.account.controller),
            Extra::controller(&controller),
        ],
        &[
            taken(3 * KAS - FEE),
            account_output(&account, &account.account, RESERVE, 1),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_accepted(&entries);

    // A coin between the account and its controller still finds its account and passes. The account
    // is what refuses: its controller is not right after it.
    let (tx, entries) = raw(
        &[
            Extra::account(&account, account.account.controller),
            coin,
            Extra::controller(&controller),
        ],
        &[
            account_output(&account, &account.account, RESERVE, 0),
            taken(3 * KAS - FEE),
            controller_output(&kit, &controller, 2),
        ],
    );
    tx.assert_passes(&entries, 1);
    assert_rejected(&tx, &entries, 0);
}

#[test]
fn the_library_counts_only_unbound_coins_at_the_accounts_own_script_as_its_own() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x61);
    let other = open_account_naming(&kit, 0x62, controller.id);
    let coin = kit.deposit(account.id, 0x63, 5 * KAS);
    kit.framework.check_coins(account.id, &[]).unwrap();
    kit.framework.check_coins(account.id, std::slice::from_ref(&coin)).unwrap();

    // A coin of another account, even of one that names the same controller. One wrong coin refuses
    // the list.
    let theirs = kit.deposit(other.id, 0x64, 5 * KAS);
    assert!(kit.framework.check_coins(account.id, &[coin.clone(), theirs.clone()]).is_err());
    kit.framework.check_coins(other.id, &[theirs]).unwrap();

    // An ordinary coin, and the account itself.
    assert!(kit.framework.check_coins(account.id, &[Coin::ordinary(0x65, KAS)]).is_err());
    assert!(kit.framework.check_coins(account.id, std::slice::from_ref(&account.coin)).is_err());

    // The right script on a coin that carries a covenant ID. Anybody can fund one: here the address
    // script is the first output of a lineage of its own.
    let funded = kit
        .launch_script(
            &Coin::funding(0x66, 1, 5 * KAS + FEE),
            InputSigScript::ordinary(),
            kit.framework.address(account.id).unwrap().script_public_key(),
            5 * KAS,
            &[],
        )
        .unwrap();
    let bound = Coin::from_output(&funded, 0).unwrap();
    assert_eq!(bound.utxo.script_public_key, coin.utxo.script_public_key);
    assert!(bound.utxo.covenant_id.is_some());
    assert!(kit.framework.check_coins(account.id, std::slice::from_ref(&bound)).is_err());
    // This refusal is the library's and not the script's. The script does not look at its own
    // covenant ID, and beside the account the coin passes. A deposit is an unbound output, and the
    // library holds every coin to that.
    let (mut inputs, outputs) = honest(&kit, &account, &controller, &[], &[taken(5 * KAS - FEE)]);
    inputs.push(Extra::address(&kit, account.id, bound));
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_accepted(&entries);
}

#[test]
fn a_coin_under_a_covenant_id_of_its_own_leaves_only_beside_its_account_and_may_carry_that_id_on() {
    // Anybody can fund an output that holds the address script and starts a lineage of its own. Its
    // covenant ID is new, never the account's, because the account's lineage stays one output. The
    // address does not look at that ID: alone the output stays where it is, and beside its account
    // it leaves like any coin, as the controller approves. The spend may drop the ID, as the test
    // above shows, or carry it on to any script and any number of outputs. The ID stands for
    // nothing anybody checks: whoever funded the output chose it.
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x84);
    let funded = kit
        .launch_script(
            &Coin::funding(0x85, 1, 5 * KAS + FEE),
            InputSigScript::ordinary(),
            kit.framework.address(account.id).unwrap().script_public_key(),
            5 * KAS,
            &[],
        )
        .unwrap();
    let bound = Coin::from_output(&funded, 0).unwrap();
    let id = bound.utxo.covenant_id.unwrap();
    assert_ne!(id, account.id);
    let held = Extra::address(&kit, account.id, bound.clone());

    // Alone.
    let (tx, entries) = raw(std::slice::from_ref(&held), &[taken(5 * KAS - FEE)]);
    assert_rejected(&tx, &entries, 0);

    // Beside its account, at input 2, carrying its ID on to two outputs: one at the address, one to
    // somebody else's script.
    let (mut inputs, mut outputs) = honest(&kit, &account, &controller, &[], &[]);
    inputs.push(held);
    let carried = |value, script| {
        TransactionOutput::with_covenant(value, script, Some(CovenantBinding::new(2, id)))
    };
    outputs.push(carried(2 * KAS, bound.utxo.script_public_key.clone()));
    outputs.push(carried(3 * KAS - FEE, ScriptPublicKey::other()));
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_accepted(&entries);
}

#[test]
fn with_an_open_controller_anybody_moves_a_coin_anywhere() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x71);
    let coin = kit.deposit(account.id, 0x72, 5 * KAS);

    // Somebody who holds no key writes this transaction: the account, its controller and the coin
    // go in, and the coin comes out at a script of their choosing. The fee comes out of the coin
    // too.
    let (tx, entries) = spend(
        &kit,
        &account,
        &controller,
        None,
        std::slice::from_ref(&coin),
        &[TransactionOutput::new(5 * KAS - FEE, ScriptPublicKey::other())],
    );
    tx.assert_accepted(&entries);

    // There is no signature in it. No input is an ordinary coin, and each witness is rebuilt here
    // from public values by a function that takes no key.
    assert_eq!(tx.inputs.len(), 3);
    assert_eq!(tx.inputs[0].signature_script, account.account.recreate());
    assert_eq!(tx.inputs[1].signature_script, controller.unlock());
    assert_eq!(
        tx.inputs[2].signature_script,
        kit.framework.address(account.id).unwrap().signature_script()
    );

    // The same somebody can take the account along: it comes back naming a controller of theirs.
    let theirs = open_controller(&kit, 0x73);
    let (tx, entries) = spend(
        &kit,
        &account,
        &controller,
        Some(theirs.id),
        &[coin],
        &[TransactionOutput::new(5 * KAS - FEE, ScriptPublicKey::other())],
    );
    tx.assert_accepted(&entries);

    // This is not a defect of the account or of the coin. It is the trust statement of the
    // framework: an account is exactly as sound as the controller it names. The coin asks for the
    // account. The account asks for its controller. The controller here is an open controller and
    // asks for nothing. Who may spend, what a signature covers and where a coin may go are the
    // controller's to decide, and the framework decides none of them.
}
