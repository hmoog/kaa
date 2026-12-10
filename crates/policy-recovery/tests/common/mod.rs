//! Shared fixtures. Every key and UTXO here is a public test value.
//!
//! The library of this package holds no signature scheme. Wherever a
//! recovery policy takes a spend controller or a recovery controller,
//! the tests that use only this file name an output of the fixture in
//! `tests/contracts/open.ag`, which checks nothing. Anybody can then build
//! every transaction, and whatever still holds is enforced by the
//! recovery policy's script alone. Never name an output of that fixture
//! in a real account. The tests that put a signature scheme in the slots
//! take theirs from `tests/keys/mod.rs`.
//!
//! Transactions are built by hand, with the witnesses the library hands
//! out, so that a test can build what a wallet would not. Every input runs
//! in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.
#![allow(dead_code)]

use std::{path::Path, sync::OnceLock};

use argent_runtime::{Artifact, InputSigScript, TxContext, state};
use kaa_account::{
    Account, AccountState, Coin, Controller, Framework, Word,
    framework::entry_witness,
    genesis::verify_singleton_genesis,
    vm::{Budget, commit_storage_mass, execute_input},
};
use kaa_policy_closed::{self as closed, Closed, ClosedState};
use kaa_policy_recovery::{BESIDE_ACCOUNT, Kit, RECOVERABLE, Recoverable, RecoverableState, Scripts};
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
/// What the account, a recovery policy, a closed policy and a fixture
/// output each hold. Storage mass penalizes small outputs.
pub const RESERVE: u64 = 2 * KAS;
pub const FEE: u64 = 5_000_000;

/// Where the account stands in a transaction that spends it, as an input
/// and as an output. The account's own script fixes both.
pub const AT_ACCOUNT: usize = 0;
/// Where a controller stands beside its account, as an input and as an
/// output.
pub const AT_CONTROLLER: usize = BESIDE_ACCOUNT;
/// Where the scenes below put the output that a path asks for. No script
/// fixes this place.
pub const AT_NAMED: usize = 2;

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

/// The closed policy of kaa-policy-closed, a dev-dependency: what the
/// tests name to close a slot.
pub fn closed_scripts() -> &'static closed::Scripts {
    static BUILT: OnceLock<closed::Scripts> = OnceLock::new();
    BUILT.get_or_init(|| closed::Scripts::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// The fixture that checks nothing, qualified by its app.
pub const OPEN: &str = "kaa_open_fixture::Open";
const OPEN_CONTRACT: &str = "Open";

/// The fixture, compiled as an app of its own.
pub fn open_fixture() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/open.ag");
        argent::build_file(source, directory.path().join("open")).unwrap()
    })
}

/// The shipped script in a kit that also knows the closed policy and the
/// fixture.
pub fn kit() -> Kit<'static> {
    kit_of(scripts())
}

/// As [`kit`], over another script than the shipped one: a copy with a
/// rule removed.
pub fn kit_of(scripts: &'static Scripts) -> Kit<'static> {
    scripts.kit(framework(), &[&closed_scripts().closed, open_fixture()]).unwrap()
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

/// The x coordinate of twice the generator: a second public test key.
const DOUBLE: [u8; 32] = [
    0xc6, 0x04, 0x7f, 0x94, 0x41, 0xed, 0x7d, 0x6d, 0x30, 0x45, 0x40, 0x6e, 0x95, 0xc0, 0x7c, 0xd8, 0x5c, 0x77, 0x8e, 0x4b, 0x8c,
    0xef, 0x3c, 0xa7, 0xab, 0xac, 0x09, 0xb9, 0x5c, 0x70, 0x9e, 0xe5,
];

/// The script that pays to the Schnorr key `key`: the key, then a
/// signature check.
fn pay_to_key(key: &[u8; 32]) -> ScriptPublicKey {
    ScriptPublicKey::from_vec(0, ScriptBuilder::new().add_data(key).unwrap().add_op(OpCheckSig).unwrap().drain())
}

/// The script of the generator key. Anybody can spend it.
pub fn ordinary_script() -> ScriptPublicKey {
    pay_to_key(&GENERATOR)
}

/// A second ordinary script, distinct from [`ordinary_script`].
pub fn other_script() -> ScriptPublicKey {
    pay_to_key(&DOUBLE)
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

// ---------------------------------------------------------------------------
// The fixture that checks nothing
// ---------------------------------------------------------------------------

/// The live output of the fixture: it agrees to every transaction.
#[derive(Clone, Debug)]
pub struct Fixture {
    pub id: Hash,
    pub coin: Coin,
    pub tag: Word,
}

impl Fixture {
    /// Fund a fixture output and return it verified.
    pub fn open(kit: &Kit<'_>, tag: u8) -> Self {
        Self::funded_by(kit, tag, &funding(tag, 1, RESERVE + FEE))
    }

    /// Another output of the same script, with the same tag and the same
    /// value, funded by another coin. It is another lineage: nothing but
    /// its covenant ID tells it from `self`.
    pub fn twin(&self, kit: &Kit<'_>) -> Self {
        let twin = Self::funded_by(kit, self.tag[0], &funding(self.tag[0], 6, RESERVE + FEE));
        assert_eq!(twin.coin.utxo.script_public_key, self.coin.utxo.script_public_key);
        assert_ne!(twin.id, self.id);
        twin
    }

    fn funded_by(kit: &Kit<'_>, tag: u8, coin: &Coin) -> Self {
        let word = [tag; 32];
        let tx = kit.launch(coin, ordinary_unlock(), OPEN, state! { tag: word }, RESERVE, &[]).unwrap();
        let script = kit.actor_script(OPEN, state! { tag: word }).unwrap();
        let (id, coin) = verify_singleton_genesis(&tx, &script, "fixture").unwrap();
        Self { id, coin, tag: word }
    }

    /// As an input. The witness holds nothing: the fixture asks for
    /// nothing.
    pub fn input(&self) -> Extra {
        let unlock = entry_witness(open_fixture(), OPEN_CONTRACT, state! { tag: self.tag }, "spend", &[]).unwrap();
        Extra { coin: self.coin.clone(), unlock }
    }

    /// Its successor, admitted by input `input`.
    pub fn output(&self, input: usize) -> TransactionOutput {
        back(&self.coin, self.coin.utxo.script_public_key.clone(), self.id, input)
    }

    /// The fixture after a transaction that returns it as output `index`.
    pub fn successor(&self, tx: &Transaction, index: usize) -> Self {
        let coin = Coin::from_output(tx, index as u32).unwrap();
        assert_eq!(coin.utxo.covenant_id, Some(self.id));
        Self { id: self.id, coin, tag: self.tag }
    }
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// Fund a recovery policy that names `spend` and `recovery`, and return
/// it verified.
pub fn open_recoverable(kit: &Kit<'_>, tag: u8, spend: Hash, recovery: Hash) -> Recoverable {
    let state = RecoverableState { spend, recovery };
    let tx = Recoverable::genesis(kit, &funding(tag, 2, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    Recoverable::verify_genesis(&tx, kit, &state).unwrap()
}

/// Fund a recovery policy holding `state` past the library's checks of
/// its names, as the script takes it, and return the opening with the
/// controller. For a controller the library refuses to open, to show what
/// the script does with it. The opening is checked against the script the
/// library derives.
pub fn open_recoverable_unchecked(kit: &Kit<'_>, tag: u8, state: RecoverableState) -> (Transaction, Recoverable) {
    let opening = kit.launch(&funding(tag, 2, RESERVE + FEE), ordinary_unlock(), RECOVERABLE, state.artifact(), RESERVE, &[]).unwrap();
    let (id, coin) = verify_singleton_genesis(&opening, &Recoverable::script(kit, &state).unwrap(), "controller").unwrap();
    (opening, Recoverable::new(id, coin, state))
}

/// Fund a closed policy from the pretended transaction `tag` and return
/// it verified.
pub fn open_closed(kit: &Kit<'_>, tag: u8) -> Closed {
    let state = ClosedState {};
    let tx = Closed::genesis(kit, &funding(tag, 4, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    Closed::verify_genesis(&tx, kit, &state).unwrap()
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

    /// An ordinary coin with no witness yet. [`raw`] signs it last.
    pub fn ordinary(coin: Coin) -> Self {
        Self { coin, unlock: vec![] }
    }

    /// A recovery policy on its spend path. The witness holds nothing.
    pub fn spending(kit: &Kit<'_>, controller: &Recoverable) -> Self {
        Self { unlock: Recoverable::unlock_spend(kit, &controller.state).unwrap(), coin: controller.coin.clone() }
    }

    /// A recovery policy on its recovery path. The witness holds the two
    /// names of `next`.
    pub fn recovering(kit: &Kit<'_>, controller: &Recoverable, next: &RecoverableState) -> Self {
        Self { unlock: Recoverable::unlock_recovery(kit, &controller.state, next).unwrap(), coin: controller.coin.clone() }
    }

    /// A closed policy with the only witness its script has.
    pub fn closed(kit: &Kit<'_>, closed_policy: &Closed) -> Self {
        Self { unlock: Closed::unlock(kit, &closed_policy.state).unwrap(), coin: closed_policy.coin.clone() }
    }
}

/// What comes back for `coin`: the same value under `script`, in the
/// lineage `id`, admitted by input `input`.
pub fn back(coin: &Coin, script: ScriptPublicKey, id: Hash, input: usize) -> TransactionOutput {
    TransactionOutput::with_covenant(coin.utxo.amount, script, Some(CovenantBinding::new(input as u16, id)))
}

/// The account's successor holding `state`, admitted by input 0.
pub fn account_output(kit: &Kit<'_>, account: &Account, state: &AccountState) -> TransactionOutput {
    back(&account.coin, Account::script(kit, state).unwrap(), account.id, AT_ACCOUNT)
}

/// The successor of a recovery policy holding `state`, admitted by input
/// `input`.
pub fn recoverable_output(kit: &Kit<'_>, controller: &Recoverable, state: &RecoverableState, input: usize) -> TransactionOutput {
    back(&controller.coin, Recoverable::script(kit, state).unwrap(), controller.id, input)
}

/// What a successor of a closed policy would be, admitted by input
/// `input`.
pub fn closed_output(closed_policy: &Closed, input: usize) -> TransactionOutput {
    back(&closed_policy.coin, closed_policy.coin.utxo.script_public_key.clone(), closed_policy.id, input)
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

/// The inputs and the outputs of a transaction that is not built yet. A
/// test changes them and then builds, so that an ordinary coin signs what
/// the test made of the transaction.
#[derive(Clone)]
pub struct Layout {
    pub inputs: Vec<Extra>,
    pub outputs: Vec<TransactionOutput>,
}

impl Layout {
    /// A transaction in which each input of `pairs` stands beside what
    /// comes back for it at the output of the same index.
    pub fn paired(pairs: Vec<(Extra, TransactionOutput)>) -> Self {
        let (inputs, outputs) = pairs.into_iter().unzip();
        Self { inputs, outputs }
    }

    pub fn build(&self) -> (Transaction, Vec<UtxoEntry>) {
        raw(&self.inputs, &self.outputs)
    }
}

/// A payment of the whole of `coin`, less the fee, to whoever builds it.
/// The account is input 0, `controller` takes its spend path at input 1,
/// `beside` stands at input 2 if there is one, and the coin is the last
/// input. Each of the first three comes back at the output of its index,
/// and the payment is the last output.
pub fn payment(kit: &Kit<'_>, account: &Account, controller: &Recoverable, beside: Option<&Fixture>, coin: &Coin) -> Layout {
    let mut pairs = vec![
        (Extra::account(kit, account, account.state.controller), account_output(kit, account, &account.state)),
        (Extra::spending(kit, controller), recoverable_output(kit, controller, &controller.state, AT_CONTROLLER)),
    ];
    if let Some(beside) = beside {
        pairs.push((beside.input(), beside.output(AT_NAMED)));
    }
    pairs.push((Extra::address(kit, account.id, coin.clone()), pay(coin.utxo.amount - FEE)));
    Layout::paired(pairs)
}

/// The same payment by an account that names a fixture output directly:
/// the account is input 0, `controller` is input 1, and the coin is the
/// last input. No recovery policy is in the transaction.
pub fn direct_payment(kit: &Kit<'_>, account: &Account, controller: &Fixture, coin: &Coin) -> Layout {
    Layout::paired(vec![
        (Extra::account(kit, account, account.state.controller), account_output(kit, account, &account.state)),
        (controller.input(), controller.output(AT_CONTROLLER)),
        (Extra::address(kit, account.id, coin.clone()), pay(coin.utxo.amount - FEE)),
    ])
}

/// A coin of whoever builds a transaction, and its change: what pays the
/// fee where no coin does.
pub fn payer() -> (Extra, TransactionOutput) {
    (Extra::ordinary(ordinary_coin(0xee, KAS)), pay(KAS - FEE))
}

// ---------------------------------------------------------------------------
// Running a transaction
// ---------------------------------------------------------------------------

/// Run one input with no budget limit and return its result.
pub fn run(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<u64, TxScriptError> {
    execute_input(tx, entries, index, Budget::Unlimited)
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

// ---------------------------------------------------------------------------
// One account behind one recovery policy
// ---------------------------------------------------------------------------

/// An account that names a recovery policy, which names one fixture
/// output for spending and another for recovery. A third fixture output is
/// named by nobody. The account holds one coin of 10 KAS.
pub struct Scene {
    pub kit: Kit<'static>,
    pub account: Account,
    pub controller: Recoverable,
    /// The output the controller names for spending.
    pub spender: Fixture,
    /// The output the controller names for recovery.
    pub recoverer: Fixture,
    /// An output nobody names.
    pub unnamed: Fixture,
    pub coin: Coin,
}

/// The scene with the shipped scripts.
pub fn scene() -> Scene {
    scene_with(kit())
}

/// The scene with the scripts of `kit`. A copy of a script is another
/// script, so a scene of a copy shares no output with any other.
pub fn scene_with(kit: Kit<'static>) -> Scene {
    let (spender, recoverer, unnamed) = (Fixture::open(&kit, 0x21), Fixture::open(&kit, 0x22), Fixture::open(&kit, 0x23));
    let controller = open_recoverable(&kit, 0x31, spender.id, recoverer.id);
    let account = open_account_naming(&kit, 0x41, controller.id);
    let coin = deposit(&kit, account.id, 0x51, 10 * KAS);
    Scene { kit, account, controller, spender, recoverer, unnamed, coin }
}

impl Scene {
    /// The account as input 0, coming back as it is.
    pub fn account_in(&self) -> Extra {
        Extra::account(&self.kit, &self.account, self.account.state.controller)
    }

    /// The account's successor as it was.
    pub fn account_out(&self) -> TransactionOutput {
        account_output(&self.kit, &self.account, &self.account.state)
    }

    pub fn coin_in(&self) -> Extra {
        Extra::address(&self.kit, self.account.id, self.coin.clone())
    }

    /// The controller's successor as it was, admitted by input 1.
    pub fn controller_out(&self) -> TransactionOutput {
        recoverable_output(&self.kit, &self.controller, &self.controller.state, AT_CONTROLLER)
    }

    /// [`payment`] by this account, with its controller and its coin.
    pub fn payment(&self, beside: Option<&Fixture>) -> Layout {
        payment(&self.kit, &self.account, &self.controller, beside, &self.coin)
    }

    /// A recovery that leaves the account alone. A coin of whoever builds
    /// it is input 0 and pays the fee, the controller takes its recovery
    /// path at input 1 and comes back holding `next`, and `beside` stands
    /// at input 2 if there is one. Neither the account nor the spend
    /// controller is in the transaction.
    pub fn recovery(&self, next: &RecoverableState, beside: Option<&Fixture>) -> Layout {
        let mut pairs = vec![
            payer(),
            (
                Extra::recovering(&self.kit, &self.controller, next),
                recoverable_output(&self.kit, &self.controller, next, AT_CONTROLLER),
            ),
        ];
        if let Some(beside) = beside {
            pairs.push((beside.input(), beside.output(AT_NAMED)));
        }
        Layout::paired(pairs)
    }

    /// The names a recovery installs in most tests: `spend` in the spend
    /// slot, and the recovery controller the scene started with.
    pub fn renamed(&self, spend: Hash) -> RecoverableState {
        RecoverableState { spend, ..self.controller.state }
    }
}
