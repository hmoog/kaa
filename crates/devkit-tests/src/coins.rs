//! Public test keys, ordinary coins, the framework, and deposits to an
//! account's address. Every key and UTXO here is a public test value.

use std::sync::OnceLock;

use argent_runtime::{InputSigScript, TxContext};
use kaspa_addresses::{Address, Prefix, Version};
use kaspa_consensus_core::{
    Hash,
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    tx::{MutableTransaction, PopulatedTransaction, ScriptPublicKey, Transaction, TransactionOutpoint, UtxoEntry},
};
use kaspa_txscript::pay_to_address_script;

use kaa_account::{Coin, Framework};
use kaa_devkit_argent::{Kit, engine::commit_storage_mass};

pub const KAS: u64 = 100_000_000;
/// What the account and a controller each hold in the tests. Storage mass
/// penalizes small outputs, and a spend recreates both.
pub const RESERVE: u64 = 2 * KAS;
pub const FEE: u64 = 5_000_000;

/// The framework's two scripts, built once.
pub fn framework() -> &'static Framework {
    static BUILT: OnceLock<Framework> = OnceLock::new();
    BUILT.get_or_init(Framework::standard)
}

/// The script of the well-known secp256k1 generator key. Anyone can spend it.
pub fn ordinary_script() -> ScriptPublicKey {
    let key = hex::decode("79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798").unwrap();
    pay_to_address_script(&Address::new(Prefix::Testnet, Version::PubKey, &key))
}

/// A second ordinary script, distinct from [`ordinary_script`]: the key of
/// twice the generator.
pub fn other_script() -> ScriptPublicKey {
    let key = hex::decode("c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5").unwrap();
    pay_to_address_script(&Address::new(Prefix::Testnet, Version::PubKey, &key))
}

/// TransactionOutput `index` of the pretended transaction `tag`, locked to
/// [`ordinary_script`].
pub fn funding(tag: u8, index: u32, value: u64) -> Coin {
    Coin {
        outpoint: TransactionOutpoint::new(Hash::from_bytes([tag; 32]), index),
        utxo: UtxoEntry::new(value, ordinary_script(), 1, false, None),
    }
}

/// An ordinary coin of whoever builds a transaction.
pub fn ordinary_coin(tag: u8, value: u64) -> Coin {
    funding(tag, 0, value)
}

/// The witness of an ordinary coin, for the Argent runtime: a signature by
/// the generator key.
pub fn ordinary_unlock() -> InputSigScript<'static> {
    InputSigScript::with_transaction(generator_signs)
}

/// Sign input `index` with the generator key, over the whole transaction.
pub fn generator_signs(tx: &MutableTransaction<Transaction>, index: usize) -> Vec<u8> {
    let mut secret = [0; 32];
    secret[31] = 1;
    sign_input(&tx.as_verifiable(), index, &secret, SIG_HASH_ALL)
}

/// Sign input `index`, which spends [`ordinary_script`], over the whole
/// transaction.
pub fn sign_ordinary(tx: &mut Transaction, entries: &[UtxoEntry], index: usize) {
    let mut secret = [0; 32];
    secret[31] = 1;
    let script = sign_input(&PopulatedTransaction::new(tx, entries.to_vec()), index, &secret, SIG_HASH_ALL);
    tx.inputs[index].signature_script = script;
    tx.finalize();
}

/// Pay `value` to the account's receive script from an ordinary wallet and
/// return the transaction and what it spent.
pub fn deposit_tx(kit: &Kit<'_>, account_id: Hash, tag: u8, value: u64) -> (Transaction, UtxoEntry) {
    let funding = ordinary_coin(tag, value + FEE);
    let context = TxContext::new().input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0).output(
        kit.framework().address_script(account_id).unwrap(),
        None,
        value,
    );
    let mut tx = kit.build(&context).unwrap();
    commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo)).unwrap();
    (tx, funding.utxo)
}

/// Pay `value` to the account's receive script from an ordinary wallet and
/// return the resulting coin.
pub fn deposit(kit: &Kit<'_>, account_id: Hash, tag: u8, value: u64) -> Coin {
    Coin::from_output(&deposit_tx(kit, account_id, tag, value).0, 0).unwrap()
}
