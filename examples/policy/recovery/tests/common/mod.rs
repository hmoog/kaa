//! Shared fixtures. Every key and UTXO here is a public test value.
//!
//! The library of this crate holds no signature scheme. Wherever a recovery policy takes a spend
//! controller or a recovery controller, the tests that use only this file name an output of the
//! fixture in `tests/contracts/open.ag`, which checks nothing. Anybody can then build every
//! transaction, and whatever still holds is enforced by the recovery policy's script alone. Never
//! name an output of that fixture in a real account. The tests that put a signature scheme in the
//! slots take theirs from `tests/keys/mod.rs`.
//!
//! Transactions are built by hand, with the witnesses the library hands out, so that a test can
//! build what a wallet would not. Every input runs in Rusty Kaspa's script engine with covenant
//! rules on. That is local execution, not acceptance by a node.
#![allow(dead_code)]

use std::{path::Path, sync::OnceLock};

use argent_runtime::{Artifact, InputSigScript, state};
use kaa_core_account::Account;
/// What the devkit adds to an account: its opening, its place in a transaction, and the spend
/// builder.
pub use kaa_devkit_argent::AccountCoinExt;
use kaa_devkit_argent::{ArtifactExt, Compiled, Controller, Kit};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, TransactionExt, Word};
use kaa_examples_policy_recovery::{Recoverable, RecoverableState, Recovery};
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

/// Where the account stands in a transaction that spends it, as an input and as an output. The
/// account's own script fixes both.
pub const AT_ACCOUNT: usize = 0;
/// Where a controller stands beside its account, as an input and as an output.
pub const AT_CONTROLLER: usize = AccountCoin::CONTROLLER_INPUT;
/// Where the scenes below put the output that a path asks for. No script fixes this place.
pub const AT_NAMED: usize = 2;

// ---------------------------------------------------------------------------
// Compiled
// ---------------------------------------------------------------------------

/// The script of this crate, as shipped.
pub fn scripts() -> &'static Compiled {
    static BUILT: OnceLock<Compiled> = OnceLock::new();
    BUILT.get_or_init(|| {
        Recoverable::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap()
    })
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

/// The shipped script in a kit that also knows the fixture.
pub fn kit() -> Kit<'static> {
    kit_of(scripts())
}

/// As [`kit`], over another script than the shipped one: a copy with a rule removed.
pub fn kit_of(scripts: &'static Compiled) -> Kit<'static> {
    scripts.kit(&[open_fixture()]).unwrap()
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

/// An ordinary payment of `value` to whoever built the transaction.
pub fn pay(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::ordinary())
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
        Self::funded_by(kit, tag, &Coin::funding(tag, 1, RESERVE + FEE))
    }

    /// Another output of the same script, with the same tag and the same value, funded by another
    /// coin. It is another lineage: nothing but its covenant ID tells it from `self`.
    pub fn twin(&self, kit: &Kit<'_>) -> Self {
        let twin = Self::funded_by(kit, self.tag[0], &Coin::funding(self.tag[0], 6, RESERVE + FEE));
        assert_eq!(twin.coin.utxo.script_public_key, self.coin.utxo.script_public_key);
        assert_ne!(twin.id, self.id);
        twin
    }

    fn funded_by(kit: &Kit<'_>, tag: u8, coin: &Coin) -> Self {
        let word = [tag; 32];
        let tx = kit
            .launch(coin, InputSigScript::ordinary(), OPEN, state! { tag: word }, RESERVE, &[])
            .unwrap();
        let script = kit.actor_script(OPEN, state! { tag: word }).unwrap();
        let (id, coin) = tx.verify_singleton_genesis(&script, "fixture").unwrap();
        Self { id, coin, tag: word }
    }

    /// As an input. The witness holds nothing: the fixture asks for nothing.
    pub fn input(&self) -> Extra {
        let unlock = open_fixture()
            .entry_witness(OPEN_CONTRACT, state! { tag: self.tag }, "spend", &[])
            .unwrap();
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

/// Fund a recovery policy that names `spend` and `recovery`, and return it verified.
pub fn open_recoverable(kit: &Kit<'_>, tag: u8, spend: Hash, recovery: Recovery) -> Recoverable {
    let state = RecoverableState { spend, recovery };
    let tx = Recoverable::genesis(
        kit,
        &Coin::funding(tag, 2, RESERVE + FEE),
        InputSigScript::ordinary(),
        &state,
        RESERVE,
        &[],
    )
    .unwrap();
    Recoverable::verify_genesis(&tx, kit, &state).unwrap()
}

/// Fund a recovery policy holding `state` past the library's checks of its names, as the script
/// takes it, and return the opening with the controller. For a controller the library refuses to
/// open, to show what the script does with it. The opening is checked against the script the
/// library derives.
pub fn open_recoverable_unchecked(
    kit: &Kit<'_>,
    tag: u8,
    state: RecoverableState,
) -> (Transaction, Recoverable) {
    let opening = kit
        .launch(
            &Coin::funding(tag, 2, RESERVE + FEE),
            InputSigScript::ordinary(),
            Recoverable::ACTOR,
            state.artifact(),
            RESERVE,
            &[],
        )
        .unwrap();
    let (id, coin) = opening
        .verify_singleton_genesis(&Recoverable::script(kit, &state).unwrap(), "controller")
        .unwrap();
    (opening, Recoverable::new(id, coin, state))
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
    pub fn account(account: &AccountCoin, next_controller: Hash) -> Self {
        let mut updated = account.account;
        Self {
            unlock: updated.update_controller(next_controller).to_vec(),
            coin: account.coin.clone(),
        }
    }

    /// The account spent for the last time: it names zero next.
    pub fn closing(account: &AccountCoin) -> Self {
        Self { unlock: account.account.close().to_vec(), coin: account.coin.clone() }
    }

    pub fn address(kit: &Kit<'_>, account_id: Hash, coin: Coin) -> Self {
        Self {
            unlock: kit.framework.address(account_id).unwrap().signature_script().to_vec(),
            coin,
        }
    }

    /// An ordinary coin with no witness yet. [`raw`] signs it last.
    pub fn ordinary(coin: Coin) -> Self {
        Self { coin, unlock: vec![] }
    }

    /// A recovery policy on its spend path. The witness holds nothing.
    pub fn spending(kit: &Kit<'_>, controller: &Recoverable) -> Self {
        Self {
            unlock: Recoverable::unlock_spend(kit, &controller.state).unwrap(),
            coin: controller.coin.clone(),
        }
    }

    /// A recovery policy on its recovery path. The witness holds the two names of `next`.
    pub fn recovering(kit: &Kit<'_>, controller: &Recoverable, next: &RecoverableState) -> Self {
        Self {
            unlock: Recoverable::unlock_recovery(kit, &controller.state, next).unwrap(),
            coin: controller.coin.clone(),
        }
    }
}

/// What comes back for `coin`: the same value under `script`, in the lineage `id`, admitted by
/// input `input`.
pub fn back(coin: &Coin, script: ScriptPublicKey, id: Hash, input: usize) -> TransactionOutput {
    TransactionOutput::with_covenant(
        coin.utxo.amount,
        script,
        Some(CovenantBinding::new(input as u16, id)),
    )
}

/// The account's successor holding `state`, admitted by input 0.
pub fn account_output(account: &AccountCoin, state: &Account) -> TransactionOutput {
    back(&account.coin, state.script_public_key(), account.id, AT_ACCOUNT)
}

/// The successor of a recovery policy holding `state`, admitted by input `input`.
pub fn recoverable_output(
    kit: &Kit<'_>,
    controller: &Recoverable,
    state: &RecoverableState,
    input: usize,
) -> TransactionOutput {
    back(&controller.coin, Recoverable::script(kit, state).unwrap(), controller.id, input)
}

/// Build a transaction from inputs and their witnesses, with no help from the Argent runtime, so
/// that a test can build what the runtime would refuse to. An ordinary coin with an empty witness
/// is signed last, over the whole transaction.
pub fn raw(inputs: &[Extra], outputs: &[TransactionOutput]) -> (Transaction, Vec<UtxoEntry>) {
    let entries: Vec<UtxoEntry> = inputs.iter().map(|input| input.coin.utxo.clone()).collect();
    let spent = inputs
        .iter()
        .map(|input| {
            TransactionInput::new_with_compute_budget(
                input.coin.outpoint,
                input.unlock.clone(),
                0,
                0,
            )
        })
        .collect();
    let mut tx = Transaction::new(
        TX_VERSION_TOCCATA,
        spent,
        outputs.to_vec(),
        0,
        SUBNETWORK_ID_NATIVE,
        0,
        vec![],
    );
    for (index, entry) in entries.iter().enumerate() {
        if entry.script_public_key == ScriptPublicKey::ordinary()
            && tx.inputs[index].signature_script.is_empty()
        {
            tx.sign_ordinary(&entries, index);
        }
    }
    (tx, entries)
}

/// The inputs and the outputs of a transaction that is not built yet. A test changes them and then
/// builds, so that an ordinary coin signs what the test made of the transaction.
#[derive(Clone)]
pub struct Layout {
    pub inputs: Vec<Extra>,
    pub outputs: Vec<TransactionOutput>,
}

impl Layout {
    /// A transaction in which each input of `pairs` stands beside what comes back for it at the
    /// output of the same index.
    pub fn paired(pairs: Vec<(Extra, TransactionOutput)>) -> Self {
        let (inputs, outputs) = pairs.into_iter().unzip();
        Self { inputs, outputs }
    }

    pub fn build(&self) -> (Transaction, Vec<UtxoEntry>) {
        raw(&self.inputs, &self.outputs)
    }
}

/// A payment of the whole of `coin`, less the fee, to whoever builds it. The account is input 0,
/// `controller` takes its spend path at input 1, `beside` stands at input 2 if there is one, and
/// the coin is the last input. Each of the first three comes back at the output of its index, and
/// the payment is the last output.
pub fn payment(
    kit: &Kit<'_>,
    account: &AccountCoin,
    controller: &Recoverable,
    beside: Option<&Fixture>,
    coin: &Coin,
) -> Layout {
    let mut pairs = vec![
        (
            Extra::account(account, account.account.controller),
            account_output(account, &account.account),
        ),
        (
            Extra::spending(kit, controller),
            recoverable_output(kit, controller, &controller.state, AT_CONTROLLER),
        ),
    ];
    if let Some(beside) = beside {
        pairs.push((beside.input(), beside.output(AT_NAMED)));
    }
    pairs.push((Extra::address(kit, account.id, coin.clone()), pay(coin.utxo.amount - FEE)));
    Layout::paired(pairs)
}

/// The same payment by an account that names a fixture output directly: the account is input 0,
/// `controller` is input 1, and the coin is the last input. No recovery policy is in the
/// transaction.
pub fn direct_payment(
    kit: &Kit<'_>,
    account: &AccountCoin,
    controller: &Fixture,
    coin: &Coin,
) -> Layout {
    Layout::paired(vec![
        (
            Extra::account(account, account.account.controller),
            account_output(account, &account.account),
        ),
        (controller.input(), controller.output(AT_CONTROLLER)),
        (Extra::address(kit, account.id, coin.clone()), pay(coin.utxo.amount - FEE)),
    ])
}

/// A coin of whoever builds a transaction, and its change: what pays the fee where no coin does.
pub fn payer() -> (Extra, TransactionOutput) {
    (Extra::ordinary(Coin::ordinary(0xee, KAS)), pay(KAS - FEE))
}

// ---------------------------------------------------------------------------
// Running a transaction
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// One account behind one recovery policy
// ---------------------------------------------------------------------------

/// An account that names a recovery policy, which names one fixture output for spending and another
/// for recovery. A third fixture output is named by nobody. The account holds one coin of 10 KAS.
pub struct Scene {
    pub kit: Kit<'static>,
    pub account: AccountCoin,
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

/// The scene with the scripts of `kit`. A copy of a script is another script, so a scene of a copy
/// shares no output with any other.
pub fn scene_with(kit: Kit<'static>) -> Scene {
    let (spender, recoverer, unnamed) =
        (Fixture::open(&kit, 0x21), Fixture::open(&kit, 0x22), Fixture::open(&kit, 0x23));
    let controller = open_recoverable(&kit, 0x31, spender.id, Recovery::Controller(recoverer.id));
    let account = open_account_naming(&kit, 0x41, controller.id);
    let coin = kit.deposit(account.id, 0x51, 10 * KAS);
    Scene { kit, account, controller, spender, recoverer, unnamed, coin }
}

impl Scene {
    /// The account as input 0, coming back as it is.
    pub fn account_in(&self) -> Extra {
        Extra::account(&self.account, self.account.account.controller)
    }

    /// The account's successor as it was.
    pub fn account_out(&self) -> TransactionOutput {
        account_output(&self.account, &self.account.account)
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

    /// A recovery that leaves the account alone. A coin of whoever builds it is input 0 and pays
    /// the fee, the controller takes its recovery path at input 1 and comes back holding `next`,
    /// and `beside` stands at input 2 if there is one. Neither the account nor the spend controller
    /// is in the transaction.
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

    /// The names a recovery installs in most tests: `spend` in the spend slot, and the recovery
    /// controller the scene started with.
    pub fn renamed(&self, spend: Hash) -> RecoverableState {
        RecoverableState { spend, ..self.controller.state }
    }
}
