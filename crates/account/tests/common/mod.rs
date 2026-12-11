//! Shared fixtures. Every key and UTXO here is a public test value.
//!
//! The controllers in these tests are open controllers, of the script in
//! `tests/contracts/open.ag`, which checks nothing. Whatever a test shows
//! with such a controller is enforced by the account and the coin alone.
#![allow(dead_code)]

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, BuilderError, EntryCall, TxContext, args, state};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{CovenantBinding, ScriptPublicKey, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;

use kaa_account::{Account, AccountState, Coin, Framework, Word, genesis::verify_singleton_genesis};
use kaa_devkit_argent::{
    Kit,
    engine::commit_storage_mass,
    kcc20::{self, Layout, TokenCoin, TokenOutput, Transfer},
};

/// What the devkit adds to an account: its opening, its place in a
/// transaction, and the spend builder.
pub use kaa_devkit_argent::AccountExt;
/// What every crate's tests share: the engine runner, test keys and coins,
/// deposits, and the reference token.
pub use kaa_devkit_tests::*;

/// The open controller's actor, qualified by its app.
pub const OPEN: &str = "kaa_open_type::Open";
const OPEN_CONTRACT: &str = "Open";

/// The open controller's script, compiled as an app of its own.
pub fn open_type() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/open.ag");
        argent::build_file(source, directory.path().join("open")).unwrap()
    })
}

pub fn kit() -> Kit<'static> {
    Kit::new(framework(), &[open_type()]).unwrap()
}

/// A kit over a weakened copy of the framework and the open controller.
pub fn kit_of(framework: &'static Framework) -> Kit<'static> {
    Kit::new(framework, &[open_type()]).unwrap()
}

/// The live output of one open controller.
#[derive(Clone, Debug)]
pub struct Controller {
    pub id: Hash,
    pub coin: Coin,
    pub tag: Word,
}

impl Controller {
    pub fn state(&self) -> BTreeMap<String, ArtifactValue> {
        state! { tag: self.tag }
    }

    pub fn script(&self, kit: &Kit<'_>) -> ScriptPublicKey {
        kit.actor_script(OPEN, self.state()).unwrap()
    }

    /// The signature script that spends this controller. It holds nothing:
    /// an open controller asks for nothing.
    pub fn unlock(&self) -> Vec<u8> {
        entry_witness(open_type(), OPEN_CONTRACT, self.state(), "spend", &[]).unwrap()
    }

    /// The controller after a transaction that returns it as output 1.
    pub fn successor(&self, tx: &Transaction) -> Controller {
        let coin = Coin::from_output(tx, 1).unwrap();
        assert_eq!(coin.utxo.covenant_id, Some(self.id));
        Controller { id: self.id, coin, tag: self.tag }
    }
}

/// Fund an open controller and return it verified.
pub fn open_controller(kit: &Kit<'_>, tag: u8) -> Controller {
    let word = [tag; 32];
    let tx = kit.launch(&funding(tag, 1, RESERVE + FEE), ordinary_unlock(), OPEN, state! { tag: word }, RESERVE, &[]).unwrap();
    let script = kit.actor_script(OPEN, state! { tag: word }).unwrap();
    let (id, coin) = verify_singleton_genesis(&tx, &script, "controller").unwrap();
    Controller { id, coin, tag: word }
}

/// The funding transaction of an account that names `controller`.
pub fn account_genesis(kit: &Kit<'_>, tag: u8, controller: Hash) -> Transaction {
    Account::genesis(kit, &funding(tag, 3, RESERVE + FEE), ordinary_unlock(), &AccountState::naming(controller), RESERVE, &[]).unwrap()
}

/// Fund an account that names `controller`, already open, and return it
/// verified.
pub fn open_account_naming(kit: &Kit<'_>, tag: u8, controller: Hash) -> Account {
    Account::verify_genesis(&account_genesis(kit, tag, controller), kit.framework(), &AccountState::naming(controller)).unwrap()
}

/// Fund an open controller and the account that names it.
pub fn open_account(kit: &Kit<'_>, tag: u8) -> (Account, Controller) {
    let controller = open_controller(kit, tag);
    (open_account_naming(kit, tag, controller.id), controller)
}

pub fn pay(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ordinary_script())
}

/// A transaction of `account` beside `controller`, built through the Argent
/// runtime: the account and the controller as inputs 0 and 1, their
/// successors as outputs 0 and 1, then `coins` and `outputs`. The account
/// comes back naming `next_controller`, or the controller it named.
pub fn spend(
    kit: &Kit<'_>,
    account: &Account,
    controller: &Controller,
    next_controller: Option<Hash>,
    coins: &[Coin],
    outputs: &[TransactionOutput],
) -> (Transaction, Vec<UtxoEntry>) {
    let next = account.next(next_controller).unwrap();
    let mut context = account
        .begin(kit, &next)
        .unwrap()
        .actor_input(OPEN, controller.state(), EntryCall::new("spend"), controller.coin.outpoint, controller.coin.utxo.clone(), 0)
        .actor_output(OPEN, controller.state(), CovenantBinding::new(1, controller.id), controller.coin.utxo.amount);
    for coin in coins {
        context = kit.address_input(context, account.id, coin).unwrap();
    }
    for output in outputs {
        context = context.output(output.script_public_key.clone(), output.covenant, output.value);
    }
    let mut tx = kit.build(&context).unwrap();
    let entries: Vec<UtxoEntry> = [&account.coin, &controller.coin].into_iter().chain(coins).map(|coin| coin.utxo.clone()).collect();
    commit_storage_mass(&mut tx, &entries).unwrap();
    (tx, entries)
}

/// An input and the signature script that spends it.
#[derive(Clone)]
pub struct Extra {
    pub coin: Coin,
    pub unlock: Vec<u8>,
}

impl Extra {
    pub fn account(kit: &Kit<'_>, account: &Account, next_controller: Word) -> Self {
        Self { unlock: Account::unlock(kit.framework(), &account.state, next_controller).unwrap(), coin: account.coin.clone() }
    }

    pub fn controller(controller: &Controller) -> Self {
        Self { unlock: controller.unlock(), coin: controller.coin.clone() }
    }

    pub fn address(kit: &Kit<'_>, account_id: Hash, coin: Coin) -> Self {
        Self { unlock: kit.framework().address_unlock(account_id).unwrap(), coin }
    }

    /// An ordinary coin with no witness yet. [`raw`] signs it last.
    pub fn ordinary(coin: Coin) -> Self {
        Self { coin, unlock: vec![] }
    }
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

/// The account's successor as an output: bound to input `input` under the
/// account ID, holding `state` and `value`.
pub fn account_output(kit: &Kit<'_>, account: &Account, state: &AccountState, value: u64, input: u16) -> TransactionOutput {
    TransactionOutput::with_covenant(
        value,
        Account::script(kit.framework(), state).unwrap(),
        Some(CovenantBinding::new(input, account.id)),
    )
}

/// The controller's successor as an output, bound to input `input`.
pub fn controller_output(kit: &Kit<'_>, controller: &Controller, input: u16) -> TransactionOutput {
    TransactionOutput::with_covenant(
        controller.coin.utxo.amount,
        controller.script(kit),
        Some(CovenantBinding::new(input, controller.id)),
    )
}

/// The honest layout by hand: the account and the controller, then
/// `coins`; their successors, then `outputs`. A test takes it apart.
pub fn honest(
    kit: &Kit<'_>,
    account: &Account,
    controller: &Controller,
    coins: &[Coin],
    outputs: &[TransactionOutput],
) -> (Vec<Extra>, Vec<TransactionOutput>) {
    let mut inputs = vec![Extra::account(kit, account, account.state.controller), Extra::controller(controller)];
    inputs.extend(coins.iter().map(|coin| Extra::address(kit, account.id, coin.clone())));
    let mut created =
        vec![account_output(kit, account, &account.state, account.coin.utxo.amount, 0), controller_output(kit, controller, 1)];
    created.extend(outputs.iter().cloned());
    (inputs, created)
}

/// Assert that input `index` is rejected by its own script: a failed
/// `require`, a broken covenant rule, or a read of an input or output the
/// transaction does not have.
pub fn assert_rejected(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    match run(tx, entries, index) {
        Ok(_) => panic!("input {index} unexpectedly passed"),
        Err(error) => assert!(
            matches!(
                error,
                TxScriptError::VerifyError
                    | TxScriptError::EvalFalse
                    | TxScriptError::CovenantsError(_)
                    | TxScriptError::InvalidInputIndex(..)
                    | TxScriptError::InvalidOutputIndex(..)
            ),
            "input {index} failed for an unexpected reason: {error}"
        ),
    }
}

// ---------------------------------------------------------------------------
// KCC-20. The token program is the reference implementation's: its source,
// read from its checkout under `upstream/` and used as it is.
// ---------------------------------------------------------------------------

/// The kit of a wallet that also knows the token program. The controllers
/// are still open controllers.
pub fn token_kit() -> Kit<'static> {
    Kit::holding(framework(), &[open_type()], &[token()]).unwrap()
}

/// An ordinary KCC-20 transfer by a key holder: `from` is spent with a
/// signature by `secret` and `to` is created. An ordinary coin pays.
pub fn key_transfer(kit: &Kit<'_>, from: &TokenCoin, secret: &[u8; 32], to: &[TokenOutput], tag: u8) -> (Transaction, Vec<UtxoEntry>) {
    let created: u64 = to.iter().map(|output| output.value).sum();
    let funding = ordinary_coin(tag, created + FEE);
    let next: Vec<_> = to.iter().map(|output| output.state.artifact().unwrap()).collect();
    let call = EntryCall::new("transfer").args_with(|tx, index| {
        let mut witness = vec![kcc20::PATH_NORMAL];
        witness.extend(transaction_signature(tx, index, secret));
        args![next.clone(), witness]
    });
    let binding = CovenantBinding::new(0, from.token_id().unwrap());
    let mut context = TxContext::new()
        .actor_input(token().actor(), from.state.artifact().unwrap(), call, from.coin.outpoint, from.coin.utxo.clone(), 0)
        .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0);
    for output in to {
        context = context.actor_output(token().actor(), output.state.artifact().unwrap(), binding, output.value);
    }
    let mut tx = kit.build(&context).unwrap();
    let entries = vec![from.coin.utxo.clone(), funding.utxo];
    commit_storage_mass(&mut tx, &entries).unwrap();
    (tx, entries)
}

/// Where [`token_spend`] puts the token inputs behind `coins` coins, and
/// the coin a token held at the address points to.
pub fn token_layout(coins: usize) -> Layout {
    Layout { first_input: 2 + coins, coin: (coins > 0).then_some(2) }
}

/// As [`spend`], with `transfers` laid out behind it: the token inputs
/// follow the coins and the token outputs follow `outputs`.
///
/// Nothing is checked first, so that a test can lay out what
/// [`Transfer::check_all`] refuses. The Argent runtime runs every input in Rusty
/// Kaspa's script engine, in order, before it hands out a transaction. It
/// returns the transaction and its spent entries, or the error that names
/// the first input whose script refused.
pub fn try_token_spend(
    kit: &Kit<'_>,
    account: &Account,
    controller: &Controller,
    coins: &[Coin],
    outputs: &[TransactionOutput],
    transfers: &[Transfer],
    layout: Layout,
) -> Result<(Transaction, Vec<UtxoEntry>), BuilderError> {
    let next = account.next(None).unwrap();
    let mut context = account
        .begin(kit, &next)
        .unwrap()
        .actor_input(OPEN, controller.state(), EntryCall::new("spend"), controller.coin.outpoint, controller.coin.utxo.clone(), 0)
        .actor_output(OPEN, controller.state(), CovenantBinding::new(1, controller.id), controller.coin.utxo.amount);
    for coin in coins {
        context = kit.address_input(context, account.id, coin).unwrap();
    }
    context = Transfer::append_inputs(context, kit, account.id, transfers, layout).unwrap();
    for output in outputs {
        context = context.output(output.script_public_key.clone(), output.covenant, output.value);
    }
    context = Transfer::append_outputs(context, kit, transfers, layout).unwrap();
    let mut tx = kit.build(&context)?;
    let entries: Vec<UtxoEntry> = [&account.coin, &controller.coin]
        .into_iter()
        .chain(coins)
        .chain(Transfer::coins(transfers))
        .map(|coin| coin.utxo.clone())
        .collect();
    commit_storage_mass(&mut tx, &entries).unwrap();
    Ok((tx, entries))
}

/// [`try_token_spend`] in the usual layout, for a transaction that must build.
pub fn token_spend(
    kit: &Kit<'_>,
    account: &Account,
    controller: &Controller,
    coins: &[Coin],
    outputs: &[TransactionOutput],
    transfers: &[Transfer],
) -> (Transaction, Vec<UtxoEntry>) {
    try_token_spend(kit, account, controller, coins, outputs, transfers, token_layout(coins.len())).unwrap()
}

/// The input whose script refused a transaction the runtime laid out: a
/// failed `require` in that input, after every input before it had passed.
pub fn refused_input(built: Result<(Transaction, Vec<UtxoEntry>), BuilderError>) -> usize {
    match built {
        Ok(_) => panic!("the transaction unexpectedly built"),
        Err(BuilderError::InputScript { input_index, source: TxScriptError::VerifyError | TxScriptError::EvalFalse }) => input_index,
        Err(error) => panic!("the transaction failed for an unexpected reason: {error}"),
    }
}
