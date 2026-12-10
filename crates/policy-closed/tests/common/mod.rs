//! Shared fixtures. Every key and UTXO here is a public test value.
//!
//! A funding coin is an output of a pretended transaction, locked to the
//! secp256k1 generator, whose secret key is 1. Anybody can spend it.
//!
//! Transactions are built by hand, with the witnesses the library hands
//! out, so that a test can build what no wallet would. Every input runs in
//! Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.
#![allow(dead_code)]

use std::sync::OnceLock;

use argent_runtime::{InputSigScript, TxContext};
use kaa_account::{
    Account, AccountState, Coin, Framework, Word,
    vm::{Budget, commit_storage_mass, execute_input},
};
use kaa_policy_closed::{Closed, ClosedState, Controller, Kit, Scripts};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{
        CovenantBinding, MutableTransaction, PopulatedTransaction, ScriptPublicKey, Transaction, TransactionInput,
        TransactionOutpoint, TransactionOutput, UtxoEntry,
    },
};
use kaspa_txscript::{covenants::CovenantsContext, opcodes::codes::OpCheckSig, script_builder::ScriptBuilder};
use kaspa_txscript_errors::{CovenantsError, TxScriptError};

pub const KAS: u64 = 100_000_000;
/// What the account and a closed policy each hold. Storage mass
/// penalizes small outputs.
pub const RESERVE: u64 = 2 * KAS;
pub const FEE: u64 = 5_000_000;

// ---------------------------------------------------------------------------
// Scripts
// ---------------------------------------------------------------------------

pub fn framework() -> &'static Framework {
    static BUILT: OnceLock<Framework> = OnceLock::new();
    // The artifacts are held in memory: the build directory goes when the
    // compiler is done.
    BUILT.get_or_init(|| Framework::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// The script of this package, as shipped.
pub fn scripts() -> &'static Scripts {
    static BUILT: OnceLock<Scripts> = OnceLock::new();
    BUILT.get_or_init(|| Scripts::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// The shipped script in a kit over the framework.
pub fn kit() -> Kit<'static> {
    scripts().kit(framework(), &[]).unwrap()
}

// ---------------------------------------------------------------------------
// Ordinary coins
// ---------------------------------------------------------------------------

/// The x coordinate of the secp256k1 generator. Its secret key is 1, so
/// anybody signs for it.
const GENERATOR: [u8; 32] = [
    0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b, 0x07, 0x02, 0x9b, 0xfc, 0xdb, 0x2d,
    0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8, 0x17, 0x98,
];

/// The script of the generator key. Anybody can spend it.
pub fn ordinary_script() -> ScriptPublicKey {
    ScriptPublicKey::from_vec(0, ScriptBuilder::new().add_data(&GENERATOR).unwrap().add_op(OpCheckSig).unwrap().drain())
}

/// Output `index` of the pretended transaction `tag`, locked to
/// [`ordinary_script`]. The helpers below fund each kind of output from an
/// index of its own, so one tag serves one output of each kind.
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

/// An ordinary payment of `value` to whoever built the transaction.
pub fn pay(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ordinary_script())
}

/// A coin of whoever builds a transaction, and its change: what pays the
/// fee where no coin does.
pub fn payer() -> (Extra, TransactionOutput) {
    (Extra::ordinary(ordinary_coin(0xee, KAS)), pay(KAS - FEE))
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// Fund a closed policy from the pretended transaction `tag` and return
/// its opening and the policy, verified.
pub fn open_closed(kit: &Kit<'_>, tag: u8) -> (Transaction, Closed) {
    let state = ClosedState {};
    let opening = Closed::genesis(kit, &funding(tag, 4, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    let closed = Closed::verify_genesis(&opening, kit, &state).unwrap();
    (opening, closed)
}

/// Fund an account that names `controller` and return its opening and the
/// account, verified.
pub fn open_account_naming(kit: &Kit<'_>, tag: u8, controller: Hash) -> (Transaction, Account) {
    let state = AccountState::naming(controller);
    let opening = Account::genesis(kit, &funding(tag, 3, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    let account = Account::verify_genesis(&opening, kit, &state).unwrap();
    (opening, account)
}

/// Pay `value` to the account's address from an ordinary wallet and
/// return the resulting coin.
pub fn deposit(kit: &Kit<'_>, account_id: Hash, tag: u8, value: u64) -> Coin {
    let funding = ordinary_coin(tag, value + FEE);
    let context = TxContext::new().input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0).output(
        kit.address_script(account_id).unwrap(),
        None,
        value,
    );
    let mut tx = kit.build(&context).unwrap();
    commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo)).unwrap();
    Coin::from_output(&tx, 0).unwrap()
}

// ---------------------------------------------------------------------------
// Transactions by hand
// ---------------------------------------------------------------------------

/// An input and the signature script that spends it.
#[derive(Clone)]
pub struct Extra {
    pub coin: Coin,
    pub unlock: Vec<u8>,
}

impl Extra {
    /// The account, coming back naming `next_controller`.
    pub fn account(kit: &Kit<'_>, account: &Account, next_controller: Word) -> Self {
        Self { unlock: Account::unlock(kit, &account.state, next_controller).unwrap(), coin: account.coin.clone() }
    }

    /// A coin at the account's address.
    pub fn address(kit: &Kit<'_>, account_id: Hash, coin: Coin) -> Self {
        Self { unlock: kit.address_unlock(account_id).unwrap(), coin }
    }

    /// An ordinary coin with no witness yet. [`raw`] signs it last.
    pub fn ordinary(coin: Coin) -> Self {
        Self { coin, unlock: vec![] }
    }

    /// A closed policy with the only witness its script has.
    pub fn closed(kit: &Kit<'_>, closed: &Closed) -> Self {
        Self { unlock: Closed::unlock(kit, &closed.state).unwrap(), coin: closed.coin.clone() }
    }
}

/// What comes back for `coin`: the same value under `script`, in the
/// lineage `id`, admitted by input `input`.
pub fn back(coin: &Coin, script: ScriptPublicKey, id: Hash, input: usize) -> TransactionOutput {
    TransactionOutput::with_covenant(coin.utxo.amount, script, Some(CovenantBinding::new(input as u16, id)))
}

/// The account's successor holding `state`, admitted by input `input`.
pub fn account_output(kit: &Kit<'_>, account: &Account, state: &AccountState, input: usize) -> TransactionOutput {
    back(&account.coin, Account::script(kit, state).unwrap(), account.id, input)
}

/// What a successor of a closed policy would be, admitted by input
/// `input`: the output as it was.
pub fn closed_output(closed: &Closed, input: usize) -> TransactionOutput {
    back(&closed.coin, closed.coin.utxo.script_public_key.clone(), closed.id, input)
}

/// Build a transaction from inputs and their witnesses, with no help from
/// the Argent runtime, so that a test can build what the runtime would
/// refuse to. An ordinary coin with an empty witness is signed last, over
/// the whole transaction.
pub fn raw(inputs: &[Extra], outputs: &[TransactionOutput]) -> (Transaction, Vec<UtxoEntry>) {
    let entries: Vec<UtxoEntry> = inputs.iter().map(|input| input.coin.utxo.clone()).collect();
    let spent = inputs
        .iter()
        .map(|input| TransactionInput::new_with_compute_budget(input.coin.outpoint, input.unlock.clone(), 0, 0))
        .collect();
    let mut tx = Transaction::new(TX_VERSION_TOCCATA, spent, outputs.to_vec(), 0, SUBNETWORK_ID_NATIVE, 0, vec![]);
    for (index, entry) in entries.iter().enumerate() {
        if entry.script_public_key == ordinary_script() && tx.inputs[index].signature_script.is_empty() {
            sign_ordinary(&mut tx, &entries, index);
        }
    }
    (tx, entries)
}

/// A transaction in which each input of `pairs` stands beside what comes
/// back for it at the output of the same index.
pub fn paired(pairs: Vec<(Extra, TransactionOutput)>) -> (Transaction, Vec<UtxoEntry>) {
    let (inputs, outputs): (Vec<Extra>, Vec<TransactionOutput>) = pairs.into_iter().unzip();
    raw(&inputs, &outputs)
}

// ---------------------------------------------------------------------------
// Running a transaction
// ---------------------------------------------------------------------------

/// Run one input with no budget limit and return its result.
pub fn run(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<u64, TxScriptError> {
    execute_input(tx, entries, index, Budget::Unlimited)
}

/// Assert that the covenant bindings of the transaction are well formed:
/// every bound output continues the covenant of the input that admits it,
/// or starts one. A transaction that fails here runs no script at all, so
/// its failure says nothing about any script.
pub fn assert_well_bound(tx: &Transaction, entries: &[UtxoEntry]) {
    if let Err(error) = CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec())) {
        panic!("the transaction is not well bound, so no script runs: {error}");
    }
}

/// Assert that input `index` passes.
pub fn assert_passes(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    if let Err(error) = run(tx, entries, index) {
        panic!("input {index} failed: {error}");
    }
}

/// Assert that every input passes.
pub fn assert_accepted(tx: &Transaction, entries: &[UtxoEntry]) {
    for index in 0..entries.len() {
        assert_passes(tx, entries, index);
    }
}

/// Assert that input `index` is rejected by its own script: a failed
/// `require`, or a read of an input or an output the transaction does not
/// have.
pub fn assert_rejected(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    assert_well_bound(tx, entries);
    match run(tx, entries, index) {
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

/// Assert that exactly the inputs in `refusing` are rejected by their own
/// scripts and that every other input passes. This is how a test says
/// which script refuses a transaction.
pub fn assert_refused_by(tx: &Transaction, entries: &[UtxoEntry], refusing: &[usize]) {
    assert!(!refusing.is_empty() && refusing.iter().all(|index| *index < entries.len()), "name the inputs that refuse");
    for index in 0..entries.len() {
        if refusing.contains(&index) {
            assert_rejected(tx, entries, index);
        } else {
            assert_passes(tx, entries, index);
        }
    }
}
