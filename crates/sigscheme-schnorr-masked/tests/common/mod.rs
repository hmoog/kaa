//! Shared fixtures. Every key, seed and UTXO here is a public test value.
//!
//! Secret keys are 32 copies of one byte, so a test names a key by that
//! byte. Nothing is submitted anywhere. Every input runs in Rusty Kaspa's
//! script engine with covenant rules on. That is local execution, not
//! acceptance by a node.
#![allow(dead_code)]

use std::sync::OnceLock;

use argent_runtime::{InputSigScript, TxContext};
use kaa_account::{
    Framework,
    framework::CONTROLLER_INPUT,
    spend::signing_hash,
    vm::{Budget, commit_storage_mass, execute_input},
};
use kaa_sigscheme_schnorr_masked::{
    Account, AccountState, Coin, Controller, Kit, MaskedSignature, Output, SchnorrMasked, SchnorrMaskedState, Scripts, Spend, Word,
    commitment, public_key,
};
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
/// Where each stands in a spend of an account that names the controller
/// directly, as an input and as an output. The account's script fixes
/// both.
pub const AT_ACCOUNT: usize = 0;
pub const AT_CONTROLLER: usize = CONTROLLER_INPUT;
/// The first input and the first output after those two.
pub const FIRST_FREE: usize = 2;
/// What the account and the controller hold in the tests. Storage mass
/// penalizes small outputs, and every spend recreates both.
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

pub fn scripts() -> &'static Scripts {
    static BUILT: OnceLock<Scripts> = OnceLock::new();
    BUILT.get_or_init(|| Scripts::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

pub fn kit() -> Kit<'static> {
    scripts().kit(framework(), &[]).unwrap()
}

/// As [`kit`], over other scripts than the shipped ones: a copy with a
/// rule removed.
pub fn kit_of(scripts: &'static Scripts) -> Kit<'static> {
    scripts.kit(framework(), &[]).unwrap()
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// A test key: the secret key of 32 bytes `tag`. Public.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key(pub u8);

impl Key {
    pub fn secret(self) -> Word {
        assert!(self.0 != 0 && self.0 != 0xff, "not a secret key of secp256k1");
        [self.0; 32]
    }

    /// The x-only public key: what a spend reveals.
    pub fn public(self) -> Word {
        public_key(&self.secret()).unwrap()
    }

    /// What a controller holds for this key.
    pub fn commitment(self) -> Word {
        commitment(&self.public())
    }

    pub fn state(self) -> SchnorrMaskedState {
        SchnorrMaskedState { commitment: self.commitment() }
    }

    /// A BIP-340 signature of any 32 bytes `m`, deterministic, made as
    /// the library makes one but without a spend and its checks: for tests
    /// that show what the script does with a signature over something
    /// else.
    pub fn sign(self, m: &Word) -> [u8; 64] {
        let keypair = secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, &self.secret()).unwrap();
        secp256k1::SECP256K1.sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), &keypair).serialize()
    }

    /// What a witness carries: the public key and [`Key::sign`] of `m`.
    pub fn signed(self, m: &Word) -> MaskedSignature {
        MaskedSignature { key: self.public(), signature: self.sign(m) }
    }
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

/// The script that pays to the Schnorr key `key`: the key, then a
/// signature check.
pub fn pay_to_key(key: &Word) -> ScriptPublicKey {
    ScriptPublicKey::from_vec(0, ScriptBuilder::new().add_data(key).unwrap().add_op(OpCheckSig).unwrap().drain())
}

/// The script of the generator key. Anybody can spend it.
pub fn ordinary_script() -> ScriptPublicKey {
    pay_to_key(&GENERATOR)
}

/// A second ordinary script, distinct from [`ordinary_script`]: where an
/// attacker would send what it redirects.
pub fn other_script() -> ScriptPublicKey {
    pay_to_key(&Key(0x99).public())
}

/// Output `index` of the pretended transaction `tag`, locked to
/// [`ordinary_script`].
pub fn funding(tag: u8, index: u32, value: u64) -> Coin {
    Coin {
        outpoint: TransactionOutpoint::new(Hash::from_bytes([tag; 32]), index),
        utxo: UtxoEntry::new(value, ordinary_script(), 1, false, None),
    }
}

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

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// The transaction that opens a controller holding `state`, funded by
/// output 1 of the pretended transaction `tag`.
pub fn controller_opening(kit: &Kit<'_>, tag: u8, state: &SchnorrMaskedState) -> Transaction {
    SchnorrMasked::genesis(kit, &funding(tag, 1, RESERVE + FEE), ordinary_unlock(), state, RESERVE, &[]).unwrap()
}

/// Fund a controller that holds the commitment to `key` and return it
/// verified.
pub fn open_controller(kit: &Kit<'_>, tag: u8, key: Key) -> SchnorrMasked {
    let state = key.state();
    SchnorrMasked::verify_genesis(&controller_opening(kit, tag, &state), kit, &state).unwrap()
}

/// Fund an account that names `controller`, already open, and return it
/// verified.
pub fn open_account_naming(kit: &Kit<'_>, tag: u8, controller: Hash) -> Account {
    let state = AccountState::naming(controller);
    let tx = Account::genesis(kit, &funding(tag, 3, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    Account::verify_genesis(&tx, kit, &AccountState::naming(controller)).unwrap()
}

/// Pay `value` to the account's receive script from an ordinary wallet and
/// return the transaction and what it spent.
pub fn deposit_tx(kit: &Kit<'_>, account_id: Hash, tag: u8, value: u64) -> (Transaction, UtxoEntry) {
    let funding = ordinary_coin(tag, value + FEE);
    let context = TxContext::new().input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0).output(
        kit.address_script(account_id).unwrap(),
        None,
        value,
    );
    let mut tx = kit.build(&context).unwrap();
    commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo)).unwrap();
    (tx, funding.utxo)
}

/// Deposit `value` and return the resulting coin.
pub fn deposit(kit: &Kit<'_>, account_id: Hash, tag: u8, value: u64) -> Coin {
    Coin::from_output(&deposit_tx(kit, account_id, tag, value).0, 0).unwrap()
}

/// `value` to the payee of the tests.
pub fn pay(value: u64) -> Output {
    Output::unbound(value, ordinary_script())
}

/// `value` back at the account's receive address.
pub fn change(kit: &Kit<'_>, account_id: Hash, value: u64) -> Output {
    Output::unbound(value, kit.address_script(account_id).unwrap())
}

// ---------------------------------------------------------------------------
// Spends through the library
// ---------------------------------------------------------------------------

/// A spend of `account` signed by `signer`, which the account names
/// directly. The account comes back as it is.
pub fn plan(account: &Account, signer: &SchnorrMasked, next: Key, coins: Vec<Coin>, outputs: Vec<Output>) -> Spend {
    Spend {
        account: account.clone(),
        path: vec![],
        repair: false,
        signer: signer.clone(),
        next_controller: None,
        next: SchnorrMaskedState { commitment: next.commitment() },
        coins,
        outputs,
        transfers: vec![],
        lock_time: 0,
        beside: vec![],
        output_order: vec![],
    }
}

/// `plan` signed by `key` and assembled by the library, which runs every
/// input as it builds.
pub fn signed(kit: &Kit<'_>, plan: &Spend, key: Key) -> Transaction {
    let m = plan.signing_hash(kit).unwrap();
    plan.assemble(kit, &key.signed(&m)).unwrap()
}

/// One account that names one controller, with one coin of 10 KAS: the
/// layout of the library today.
pub struct Scene {
    pub kit: Kit<'static>,
    /// The key the controller holds the commitment to.
    pub key: Key,
    /// The key the spend of [`Scene::payment`] installs.
    pub next: Key,
    pub signer: SchnorrMasked,
    pub account: Account,
    pub coin: Coin,
}

/// The scene with the shipped script and the keys `0x11` and `0x12`.
pub fn scene() -> Scene {
    scene_with(kit(), 0x40)
}

/// The scene with the script of `kit`, its outputs funded from tags
/// starting at `tag`. A copy of the script is another script, so a scene of
/// a copy shares no output with any other.
pub fn scene_with(kit: Kit<'static>, tag: u8) -> Scene {
    let (key, next) = (Key(0x11), Key(0x12));
    let signer = open_controller(&kit, tag, key);
    let account = open_account_naming(&kit, tag + 1, signer.id);
    let coin = deposit(&kit, account.id, tag + 2, 10 * KAS);
    Scene { kit, key, next, signer, account, coin }
}

impl Scene {
    /// A payment of 6 KAS from the coin, with the rest less the fee back at
    /// the account's address. The account is input 0, the controller input
    /// 1 and the coin input 2. The outputs are the two successors, the
    /// payee and the change.
    pub fn payment(&self) -> Spend {
        plan(
            &self.account,
            &self.signer,
            self.next,
            vec![self.coin.clone()],
            vec![pay(6 * KAS), change(&self.kit, self.account.id, 4 * KAS - FEE)],
        )
    }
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

    pub fn address(kit: &Kit<'_>, account_id: Hash, coin: Coin) -> Self {
        Self { unlock: kit.address_unlock(account_id).unwrap(), coin }
    }

    /// A coin with no witness yet: a controller whose witness is written
    /// once the transaction stands, or an ordinary coin, which [`raw`]
    /// signs.
    pub fn unsigned(coin: Coin) -> Self {
        Self { coin, unlock: vec![] }
    }
}

/// What comes back for `coin`: the same value under `script`, in the
/// lineage `id`, admitted by input `input`.
pub fn back(coin: &Coin, script: ScriptPublicKey, id: Hash, input: usize) -> TransactionOutput {
    TransactionOutput::with_covenant(coin.utxo.amount, script, Some(CovenantBinding::new(input as u16, id)))
}

/// The successor of `controller` holding `state`, admitted by input
/// `input`.
pub fn controller_output(kit: &Kit<'_>, controller: &SchnorrMasked, state: &SchnorrMaskedState, input: usize) -> TransactionOutput {
    back(&controller.coin, SchnorrMasked::script(kit, state).unwrap(), controller.id, input)
}

/// The account's successor holding `state`, admitted by input 0.
pub fn account_output(kit: &Kit<'_>, account: &Account, state: &AccountState) -> TransactionOutput {
    back(&account.coin, Account::script(kit, state).unwrap(), account.id, AT_ACCOUNT)
}

/// Build a transaction from inputs and their witnesses, with no help from
/// the Argent runtime, so that a test can build what the runtime would
/// refuse to. An ordinary coin with an empty witness is signed last, over
/// the whole transaction. A controller's witness is written afterwards,
/// with [`sign_controller`] or [`put_controller_witness`].
pub fn raw(inputs: &[Extra], outputs: &[TransactionOutput]) -> (Transaction, Vec<UtxoEntry>) {
    let entries: Vec<UtxoEntry> = inputs.iter().map(|input| input.coin.utxo.clone()).collect();
    let spent = inputs
        .iter()
        .map(|input| TransactionInput::new_with_compute_budget(input.coin.outpoint, input.unlock.clone(), 0, 0))
        .collect();
    let mut tx = Transaction::new(TX_VERSION_TOCCATA, spent, outputs.to_vec(), 0, SUBNETWORK_ID_NATIVE, 0, vec![]);
    sign_ordinary_inputs(&mut tx, &entries);
    (tx, entries)
}

/// Sign every ordinary coin of `tx` whose witness is empty.
pub fn sign_ordinary_inputs(tx: &mut Transaction, entries: &[UtxoEntry]) {
    for (index, entry) in entries.iter().enumerate() {
        if entry.script_public_key == ordinary_script() && tx.inputs[index].signature_script.is_empty() {
            sign_ordinary(tx, entries, index);
        }
    }
}

/// Write the witness of the controller at input `index`, holding `state`:
/// the key `key`, `signature` and the commitment `next`.
pub fn put_controller_witness(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    index: usize,
    state: &SchnorrMaskedState,
    key: &Word,
    signature: &[u8; 64],
    next: &SchnorrMaskedState,
) {
    tx.inputs[index].signature_script =
        SchnorrMasked::unlock(kit, state, &MaskedSignature { key: *key, signature: *signature }, next).unwrap();
    tx.finalize();
}

/// The witness of a controller holding `state` with `signature` of any
/// length in the place of the 64-byte signature. The library encodes 64
/// bytes only, so this encodes a placeholder and replaces its push.
pub fn witness_with_signature(
    kit: &Kit<'_>,
    state: &SchnorrMaskedState,
    key: &Word,
    signature: &[u8],
    next: &SchnorrMaskedState,
) -> Vec<u8> {
    const PLACEHOLDER: [u8; 64] = [0x5a; 64];
    let encoded = SchnorrMasked::unlock(kit, state, &MaskedSignature { key: *key, signature: PLACEHOLDER }, next).unwrap();
    let pushed = [&[64u8][..], &PLACEHOLDER].concat();
    let at: Vec<usize> = (0..encoded.len() - pushed.len()).filter(|at| encoded[*at..].starts_with(&pushed)).collect();
    assert_eq!(at.len(), 1, "the placeholder is pushed once");
    // An empty push is OP_0, a push of 1 to 75 bytes is its length and the
    // bytes, and up to 255 bytes OP_PUSHDATA1, the length and the bytes.
    let push = match signature.len() {
        0 => vec![0],
        1..=75 => [&[signature.len() as u8][..], signature].concat(),
        76..=255 => [&[0x4c, signature.len() as u8][..], signature].concat(),
        _ => panic!("a test signature of at most 255 bytes"),
    };
    [&encoded[..at[0]], &push, &encoded[at[0] + pushed.len()..]].concat()
}

/// Sign the controller at input `index` with `key`, over the engine's
/// signing hash of exactly `tx`, and write its witness. This is what the
/// holder of the key does: it signs whatever transaction it is shown.
pub fn sign_controller(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    index: usize,
    state: &SchnorrMaskedState,
    key: Key,
    next: &SchnorrMaskedState,
) {
    let m = signing_hash(tx, entries, index).unwrap();
    put_controller_witness(kit, tx, index, state, &key.public(), &key.sign(&m), next);
}

/// Every order of `n` things: each a list of `0..n`.
pub fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut all = vec![];
    for shorter in orders(n - 1) {
        for at in 0..=shorter.len() {
            let mut order = shorter.clone();
            order.insert(at, n - 1);
            all.push(order);
        }
    }
    all
}

/// The inputs and the outputs of a transaction that is not built yet. A
/// test changes them and then builds.
#[derive(Clone)]
pub struct Layout {
    pub inputs: Vec<Extra>,
    pub outputs: Vec<TransactionOutput>,
}

impl Layout {
    pub fn build(&self) -> (Transaction, Vec<UtxoEntry>) {
        raw(&self.inputs, &self.outputs)
    }
}

/// The payment of `scene`, laid out by hand as the library lays it out,
/// with the controller's witness still empty. The controller's successor
/// holds `next`.
pub fn payment_layout(scene: &Scene, next: &SchnorrMaskedState) -> Layout {
    let plan = scene.payment();
    let mut outputs = plan.unsigned(&scene.kit).unwrap().outputs;
    outputs[AT_CONTROLLER] = controller_output(&scene.kit, &scene.signer, next, AT_CONTROLLER);
    Layout {
        inputs: vec![
            Extra::account(&scene.kit, &scene.account, scene.account.state.controller),
            Extra::unsigned(scene.signer.coin.clone()),
            Extra::address(&scene.kit, scene.account.id, scene.coin.clone()),
        ],
        outputs,
    }
}

// ---------------------------------------------------------------------------
// Running a transaction
// ---------------------------------------------------------------------------

/// Run one input with no budget limit and return its result.
pub fn run(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<u64, TxScriptError> {
    execute_input(tx, entries, index, Budget::Unlimited)
}

/// Whether the covenant bindings of the transaction are well formed: every
/// bound output continues the covenant of the input that admits it, or
/// starts one. A transaction that is not well bound runs no script at all,
/// so its failure says nothing about any script.
pub fn well_bound(tx: &Transaction, entries: &[UtxoEntry]) -> Result<(), String> {
    CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec())).map(|_| ()).map_err(|error| error.to_string())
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
/// have. The transaction has to be well bound, so that a script ran.
pub fn assert_rejected(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    if let Err(error) = well_bound(tx, entries) {
        panic!("the transaction is not well bound, so no script runs: {error}");
    }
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

/// Whether `needle` stands anywhere in `haystack`.
pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}
