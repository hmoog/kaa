//! An account's address as a wallet holds it: how it is spelled, and which coins a wallet counts as
//! the account's.
//!
//! Every controller here is an open controller of kaa-testing, a test fixture that checks nothing.
//! Every transaction runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.

use argent_runtime::InputSigScript;
use kaa_core_account::{
    AccountOperation::{ChangeController, Keep},
    Address,
};
use kaa_devkit_wallet::{AddressExt, Coin, Error, P2sh};
use kaa_testing::{open::*, *};
use kaspa_addresses::{Prefix, Version};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, TransactionOutput},
};
use kaspa_txscript::pay_to_address_script;

/// An output that pays `value` to somebody who is not in the test.
fn taken(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::other())
}

#[test]
fn the_receive_address_depends_on_the_account_id_alone() {
    let kit = kit();
    let (account, first) = open_account(&kit, 0x11);
    let script = Address::try_new(account.id).unwrap().script_public_key();
    let address = Address::try_new(account.id).unwrap().p2sh_address(Prefix::Testnet);

    // The address is the P2SH address of the script. Any wallet can pay it.
    assert_eq!(address.version, Version::ScriptHash);
    assert_eq!(address.prefix, Prefix::Testnet);
    assert_eq!(pay_to_address_script(&address), script);
    // The network changes how the address is spelled, and not the script.
    let mainnet = Address::try_new(account.id).unwrap().p2sh_address(Prefix::Mainnet);
    assert_ne!(mainnet.to_string(), address.to_string());
    assert_eq!(pay_to_address_script(&mainnet), script);

    // Two accounts have two addresses, even when both name one controller.
    let sibling = kit.open_account(0x12, first.id);
    assert_eq!(sibling.state, account.state);
    assert_ne!(Address::try_new(sibling.id).unwrap().script_public_key(), script);
    assert_ne!(Address::try_new(sibling.id).unwrap().p2sh_address(Prefix::Testnet), address);

    // The account is pointed at another controller. Its script changes and its ID does not, so its
    // address does not.
    let before = kit.deposit(account.id, 0x13, 5 * KAS);
    let second = OpenController::open(&kit, 0x14);
    let (tx, entries) = spend(&kit, &account, &first, ChangeController(second.id), &[], &[]);
    tx.assert_accepted(&entries);
    let next = account.next_account(ChangeController(second.id)).unwrap().unwrap();
    let moved = account.successor(&next, &tx).unwrap();
    assert_eq!(moved.id, account.id);
    assert_ne!(moved.coin.utxo.script_public_key, account.coin.utxo.script_public_key);
    assert_eq!(Address::try_new(moved.id).unwrap().p2sh_address(Prefix::Testnet), address);

    // What was paid before the move and what is paid after sit at one script, and leave together
    // beside the moved account.
    let after = kit.deposit(moved.id, 0x15, 3 * KAS);
    assert_eq!(after.utxo.script_public_key, before.utxo.script_public_key);
    let (tx, entries) = spend(&kit, &moved, &second, Keep, &[before, after], &[pay(8 * KAS - FEE)]);
    tx.assert_accepted(&entries);

    // Zero is no account's ID. The wallet layer gives it no script and no address.
    assert_eq!(Address::try_new(Hash::default()).unwrap_err(), Error::ZeroAccountId);
}

#[test]
fn the_library_counts_only_unbound_coins_at_the_accounts_own_script_as_its_own() {
    let kit = kit();
    let (account, controller) = open_account(&kit, 0x61);
    let other = kit.open_account(0x62, controller.id);
    let coin = kit.deposit(account.id, 0x63, 5 * KAS);
    Address::try_new(account.id).unwrap().check_coins(&[]).unwrap();
    Address::try_new(account.id).unwrap().check_coins(std::slice::from_ref(&coin)).unwrap();

    // A coin of another account, even of one that names the same controller. One wrong coin refuses
    // the list.
    let theirs = kit.deposit(other.id, 0x64, 5 * KAS);
    assert!(
        Address::try_new(account.id).unwrap().check_coins(&[coin.clone(), theirs.clone()]).is_err()
    );
    Address::try_new(other.id).unwrap().check_coins(&[theirs]).unwrap();

    // An ordinary coin, and the account itself.
    assert!(
        Address::try_new(account.id).unwrap().check_coins(&[Coin::ordinary(0x65, KAS)]).is_err()
    );
    assert!(
        Address::try_new(account.id)
            .unwrap()
            .check_coins(std::slice::from_ref(&account.coin))
            .is_err()
    );

    // The right script on a coin that carries a covenant ID. Anybody can fund one: here the address
    // script is the first output of a lineage of its own.
    let funded = kit
        .genesis(
            &Coin::funding(0x66, 1, 5 * KAS + FEE),
            InputSigScript::ordinary(),
            Address::try_new(account.id).unwrap().script_public_key(),
            5 * KAS,
            &[],
        )
        .unwrap();
    let bound = Coin::from_output(&funded, 0).unwrap();
    assert_eq!(bound.utxo.script_public_key, coin.utxo.script_public_key);
    assert!(bound.utxo.covenant_id.is_some());
    assert!(
        Address::try_new(account.id).unwrap().check_coins(std::slice::from_ref(&bound)).is_err()
    );
    // This refusal is the library's and not the script's. The script does not look at its own
    // covenant ID, and beside the account the coin passes. A deposit is an unbound output, and the
    // library holds every coin to that.
    let (mut inputs, outputs) = honest(&kit, &account, &controller, &[], &[taken(5 * KAS - FEE)]);
    inputs.push(Input::address(account.id, bound));
    let (tx, entries) = raw(&inputs, &outputs);
    tx.assert_accepted(&entries);
}
