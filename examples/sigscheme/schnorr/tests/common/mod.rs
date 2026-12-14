//! Shared fixtures. Every key and UTXO here is a public test value.
//!
//! A key is the secret key whose 32 bytes all equal one seed byte. A funding coin is an output of a
//! pretended transaction, locked to the secp256k1 generator, whose secret key is 1. Anybody can
//! spend it.
//!
//! Transactions that pass are assembled by the library. A test that needs a transaction the library
//! would not build changes one that it did, or builds one by hand with the witnesses the library
//! hands out. Every input runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.
#![allow(dead_code)]

use std::sync::OnceLock;

use argent_runtime::InputSigScript;
use kaa_core_account::Account;
/// What the devkit adds to an account: its opening, its place in a transaction, and the spend
/// builder.
pub use kaa_devkit_argent::AccountCoinExt;
use kaa_devkit_argent::{Compiled, Controller, Kit};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, TransactionExt, Word};
use kaa_examples_sigscheme_schnorr::{Schnorr, SchnorrState, Spend};
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{
        CovenantBinding, PopulatedTransaction, ScriptPublicKey, Transaction, TransactionInput,
        TransactionOutput, UtxoEntry,
    },
};
use kaspa_txscript::{
    covenants::CovenantsContext, opcodes::codes::OpCheckSig, script_builder::ScriptBuilder,
};
use kaspa_txscript_errors::{CovenantsError, TxScriptError};
use secp256k1::Keypair;

/// What the coin of a [`Scene`] holds.
pub const DEPOSIT: u64 = 10 * KAS;

/// Where the account stands, as an input and as an output. The account's own script fixes it.
pub const AT_ACCOUNT: usize = 0;
/// Where the controller stands beside an account that names it, and its successor. The account's
/// script asks for it there.
pub const AT_CONTROLLER: usize = AccountCoin::CONTROLLER_INPUT;
/// The coin of a payment, and the first output after the successors.
pub const AT_COIN: usize = 2;
pub const AT_PAYEE: usize = 2;
pub const AT_CHANGE: usize = 3;

// ---------------------------------------------------------------------------
// Compiled and keys
// ---------------------------------------------------------------------------

/// The script of this crate, as shipped.
pub fn scripts() -> &'static Compiled {
    static BUILT: OnceLock<Compiled> = OnceLock::new();
    BUILT.get_or_init(|| Schnorr::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// The shipped script in a kit with the framework.
pub fn kit() -> Kit<'static> {
    kit_of(scripts())
}

/// As [`kit`], over another script than the shipped one: a copy with a rule removed.
pub fn kit_of(scripts: &'static Compiled) -> Kit<'static> {
    scripts.kit(&[]).unwrap()
}

/// The test key of `seed`: the secret key of 32 bytes `seed`. Public.
pub fn key(seed: u8) -> Keypair {
    Keypair::from_seckey_slice(secp256k1::SECP256K1, &[seed; 32]).unwrap()
}

/// The x-only public key of the test key of `seed`.
pub fn public(seed: u8) -> Word {
    SchnorrState::of_key(&key(seed)).key
}

// ---------------------------------------------------------------------------
// Ordinary coins
// ---------------------------------------------------------------------------

/// The x coordinate of the secp256k1 generator. Its secret key is 1, so anybody signs for it.
const GENERATOR: [u8; 32] = [
    0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b, 0x07,
    0x02, 0x9b, 0xfc, 0xdb, 0x2d, 0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8, 0x17, 0x98,
];

/// The x coordinate of twice the generator: a second public test key.
const DOUBLE: [u8; 32] = [
    0xc6, 0x04, 0x7f, 0x94, 0x41, 0xed, 0x7d, 0x6d, 0x30, 0x45, 0x40, 0x6e, 0x95, 0xc0, 0x7c, 0xd8,
    0x5c, 0x77, 0x8e, 0x4b, 0x8c, 0xef, 0x3c, 0xa7, 0xab, 0xac, 0x09, 0xb9, 0x5c, 0x70, 0x9e, 0xe5,
];

/// The script that pays to the Schnorr key `key`: the key, then a signature check.
fn pay_to_key(key: &[u8; 32]) -> ScriptPublicKey {
    ScriptPublicKey::from_vec(
        0,
        ScriptBuilder::new().add_data(key).unwrap().add_op(OpCheckSig).unwrap().drain(),
    )
}

/// A second ordinary script, distinct from [`ScriptPublicKey::ordinary`]: where a stranger sends
/// what they redirect.
pub fn other_script() -> ScriptPublicKey {
    pay_to_key(&DOUBLE)
}

/// `value` to whoever built the transaction.
pub fn paid_out(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::ordinary())
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// Fund a Schnorr sigscheme holding `key` and return it verified.
pub fn open_controller(kit: &Kit<'_>, tag: u8, key: Word) -> Schnorr {
    let state = SchnorrState { key };
    let tx = Schnorr::genesis(
        kit,
        &Coin::funding(tag, 1, RESERVE + FEE),
        InputSigScript::ordinary(),
        &state,
        RESERVE,
        &[],
    )
    .unwrap();
    Schnorr::verify_genesis(&tx, kit, &state).unwrap()
}

/// Fund an account that names `controller`, already open, and return it verified.
pub fn open_account_naming(kit: &Kit<'_>, tag: u8, controller: Hash) -> AccountCoin {
    let state = kit.framework.account(controller).unwrap();
    let tx = AccountCoin::genesis(
        kit,
        &Coin::funding(tag, 3, RESERVE + FEE),
        InputSigScript::ordinary(),
        &state,
        RESERVE,
        &[],
    )
    .unwrap();
    AccountCoin::verify_genesis(&tx, &kit.framework.account(controller).unwrap()).unwrap()
}

// ---------------------------------------------------------------------------
// One account that names one Schnorr sigscheme
// ---------------------------------------------------------------------------

/// An account that names a Schnorr sigscheme directly. The controller holds the public key of
/// `owner`. The account holds one coin of [`DEPOSIT`].
pub struct Scene {
    pub kit: Kit<'static>,
    pub owner: Keypair,
    pub controller: Schnorr,
    pub account: AccountCoin,
    pub coin: Coin,
}

/// The scene with the shipped script. `tag` picks the funding coins and the owner's key, so two
/// scenes of two tags share nothing.
pub fn scene(tag: u8) -> Scene {
    scene_with(kit(), tag)
}

/// The scene with the script of `kit`. A copy of a script is another script, so a scene of a copy
/// shares no output with any other.
pub fn scene_with(kit: Kit<'static>, tag: u8) -> Scene {
    let owner = key(tag);
    let controller = open_controller(&kit, tag, SchnorrState::of_key(&owner).key);
    let account = open_account_naming(&kit, tag, controller.id);
    let coin = kit.deposit(account.id, tag, DEPOSIT);
    Scene { kit, owner, controller, account, coin }
}

impl Scene {
    /// A spend of the coin at the account's address to `outputs`, with no path. The controller
    /// comes back holding `next_key`.
    pub fn plan(&self, next_key: Word, outputs: Vec<TransactionOutput>) -> Spend {
        Spend {
            account: self.account.clone(),
            path: vec![],
            repair: false,
            signer: self.controller.clone(),
            next_controller: None,
            close: false,
            next: SchnorrState { key: next_key },
            coins: vec![self.coin.clone()],
            outputs,
            transfers: vec![],
            lock_time: 0,
            beside: vec![],
            output_order: vec![],
        }
    }

    /// The payment most tests start from: 6 KAS to whoever built it and the rest, less the fee,
    /// back at the account's address. The key stays.
    pub fn payment(&self) -> Spend {
        let change = TransactionOutput::new(
            DEPOSIT - 6 * KAS - FEE,
            self.kit.framework.address(self.account.id).unwrap().script_public_key(),
        );
        self.plan(self.controller.state.key, vec![paid_out(6 * KAS), change])
    }

    /// `plan` signed by the owner and assembled by the library, with the spent entries. The library
    /// runs every input when it assembles, so this is for a transaction that passes.
    pub fn signed(&self, plan: &Spend) -> (Transaction, Vec<UtxoEntry>) {
        let signature = plan.sign(&self.kit, &self.owner).unwrap();
        (plan.assemble(&self.kit, &signature).unwrap(), plan.entries())
    }
}

// ---------------------------------------------------------------------------
// Transactions by hand
// ---------------------------------------------------------------------------

/// What comes back for `coin`: the same value under `script`, in the lineage `id`, admitted by
/// input `input`.
pub fn back(coin: &Coin, script: ScriptPublicKey, id: Hash, input: usize) -> TransactionOutput {
    TransactionOutput::with_covenant(
        coin.utxo.amount,
        script,
        Some(CovenantBinding::new(input as u16, id)),
    )
}

/// The successor of `controller` holding `next_key`, admitted by input `input`.
pub fn controller_output(
    kit: &Kit<'_>,
    controller: &Schnorr,
    next_key: Word,
    input: usize,
) -> TransactionOutput {
    back(
        &controller.coin,
        Schnorr::script(kit, &SchnorrState { key: next_key }).unwrap(),
        controller.id,
        input,
    )
}

/// The account's successor holding `state`, admitted by input 0.
pub fn account_output(account: &AccountCoin, state: &Account) -> TransactionOutput {
    back(&account.coin, state.script_public_key(), account.id, AT_ACCOUNT)
}

/// A transaction of `coins`, with no witness yet, and `outputs`.
pub fn unsigned(coins: &[&Coin], outputs: Vec<TransactionOutput>) -> (Transaction, Vec<UtxoEntry>) {
    let inputs = coins
        .iter()
        .map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0))
        .collect();
    let tx =
        Transaction::new(TX_VERSION_TOCCATA, inputs, outputs, 0, SUBNETWORK_ID_NATIVE, 0, vec![]);
    (tx, coins.iter().map(|coin| coin.utxo.clone()).collect())
}

/// Sign exactly `tx` at input `index` with `keypair`, as the controller `controller` that leaves
/// holding `next_key`, and write its witness. Whoever holds `keypair` can do this for any
/// transaction. A test uses it to sign what the library would not assemble, or to sign as a
/// stranger.
pub fn sign_exactly(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    index: usize,
    controller: &Schnorr,
    keypair: &Keypair,
    next_key: Word,
) {
    let signature = sign(keypair, &tx.signing_hash(entries, index).unwrap());
    put_signature(kit, tx, index, controller, &signature, next_key);
}

/// Write the witness of `controller` at input `index` with `signature`, whatever it was made for
/// and however long it is, and `next_key`.
///
/// The library's witness takes 64 bytes and no other length. For another length this builds that
/// witness with a stand-in and puts the engine's canonical push of `signature` where the stand-in's
/// stands.
pub fn put_signature(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    index: usize,
    controller: &Schnorr,
    signature: &[u8],
    next_key: Word,
) {
    tx.inputs[index].signature_script = match <&[u8; Schnorr::SIGNATURE_LEN]>::try_from(signature) {
        Ok(signature) => Schnorr::unlock(kit, &controller.state, signature, next_key).unwrap(),
        Err(_) => {
            const STAND_IN: [u8; Schnorr::SIGNATURE_LEN] = [0x5a; Schnorr::SIGNATURE_LEN];
            let encoded = Schnorr::unlock(kit, &controller.state, &STAND_IN, next_key).unwrap();
            let pushed = push(&STAND_IN);
            let at: Vec<usize> = (0..encoded.len() - pushed.len())
                .filter(|at| encoded[*at..].starts_with(&pushed))
                .collect();
            assert_eq!(at.len(), 1, "the stand-in is pushed once");
            [&encoded[..at[0]], &push(signature), &encoded[at[0] + pushed.len()..]].concat()
        }
    };
    tx.finalize();
}

/// The engine's canonical push of `data`.
pub fn push(data: &[u8]) -> Vec<u8> {
    ScriptBuilder::new().add_data(data).unwrap().drain()
}

/// The witness of the account at input 0, coming back naming `next_controller`, and of each coin of
/// `account` at the inputs of `coins`. Ordinary coins at the inputs of `ordinary` are signed last,
/// over the transaction as it then stands.
pub fn put_framework_witnesses(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    account: Option<(&AccountCoin, Hash)>,
    coins: &[(usize, Hash)],
    ordinary: &[usize],
) {
    if let Some((account, next_controller)) = account {
        let mut updated = account.account;
        tx.inputs[AT_ACCOUNT].signature_script =
            updated.update_controller(next_controller).to_vec();
    }
    for (index, account_id) in coins {
        tx.inputs[*index].signature_script =
            kit.framework.address(*account_id).unwrap().signature_script().to_vec();
    }
    tx.finalize();
    for index in ordinary {
        tx.sign_ordinary(entries, *index);
    }
}

// ---------------------------------------------------------------------------
// Running a transaction
// ---------------------------------------------------------------------------

/// Assert that the covenant bindings of the transaction are well formed: every bound output
/// continues the covenant of the input that admits it, or starts one. A transaction that fails here
/// runs no script at all, so its failure says nothing about any script.
pub fn assert_well_bound(tx: &Transaction, entries: &[UtxoEntry]) {
    if let Err(error) = CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec()))
    {
        panic!("the transaction is not well bound, so no script runs: {error}");
    }
}

/// Assert that input `index` is rejected by its own script: a failed `require`, or a read of an
/// input or an output the transaction does not have.
pub fn assert_rejected(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    assert_well_bound(tx, entries);
    match tx.run(entries, index) {
        Ok(_) => panic!("input {index} unexpectedly passed"),
        Err(error) => assert!(
            matches!(
                error,
                TxScriptError::VerifyError
                    | TxScriptError::EvalFalse
                    | TxScriptError::InvalidInputIndex(..)
                    | TxScriptError::InvalidOutputIndex(..)
                    | TxScriptError::CovenantsError(
                        CovenantsError::InvalidAuthCovOutIndex(..)
                            | CovenantsError::InvalidCovInIndex(..)
                            | CovenantsError::InvalidCovOutIndex(..)
                    )
            ),
            "input {index} failed for an unexpected reason: {error}"
        ),
    }
}

/// Assert that exactly the inputs in `refusing` are rejected by their own scripts and that every
/// other input passes. This is how a test says which script refuses a transaction.
pub fn assert_refused_by(tx: &Transaction, entries: &[UtxoEntry], refusing: &[usize]) {
    assert!(
        !refusing.is_empty() && refusing.iter().all(|index| *index < entries.len()),
        "name the inputs that refuse"
    );
    for index in 0..entries.len() {
        if refusing.contains(&index) {
            assert_rejected(tx, entries, index);
        } else {
            tx.assert_passes(entries, index);
        }
    }
}

/// A BIP-340 signature of any 32 bytes by `keypair`, made as the library makes one but without a
/// spend and its checks: for tests that show what the script does with a signature over something
/// else.
pub fn sign(keypair: &Keypair, m: &Word) -> [u8; Schnorr::SIGNATURE_LEN] {
    secp256k1::SECP256K1
        .sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), keypair)
        .serialize()
}
