//! Shared fixtures. Every key and UTXO here is a public test value.
//!
//! The controllers in these tests are of the open type in
//! `tests/contracts/open.ag`, which checks nothing. Whatever a test shows
//! with such a controller is enforced by the account and the asset alone.
#![allow(dead_code)]

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, BuilderError, EntryCall, InputSigScript, TxContext, args, state};
use kaa_account::{
    Account, AccountState, Coin, Framework, Kit, Output, Word,
    framework::entry_witness,
    genesis::verify_singleton_genesis,
    kcc20::{self, Layout, Token, TokenCoin, TokenOutput, TokenState, Transfer},
    vm::{Budget, commit_storage_mass, execute_input},
};
use kaspa_addresses::{Address, Prefix, Version};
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
use kaspa_txscript::pay_to_address_script;
use kaspa_txscript_errors::TxScriptError;

pub const KAS: u64 = 100_000_000;
/// What the account and a controller each hold. Storage mass penalizes
/// small outputs, and a spend recreates both.
pub const RESERVE: u64 = 2 * KAS;
pub const FEE: u64 = 5_000_000;

/// The open test type, qualified by its app.
pub const OPEN: &str = "kaa_open_type::Open";
const OPEN_CONTRACT: &str = "Open";

pub fn framework() -> &'static Framework {
    static BUILT: OnceLock<Framework> = OnceLock::new();
    // The artifacts are held in memory: the build directory goes when the
    // compiler is done.
    BUILT.get_or_init(|| Framework::compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// The open test type, compiled as an app of its own.
pub fn open_type() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/open.ag");
        argent::build_file(source, directory.path().join("open")).unwrap()
    })
}

pub fn kit() -> Kit<'static> {
    framework().kit(&[open_type()]).unwrap()
}

/// A kit over a weakened copy of the framework and the open type.
pub fn kit_of(framework: &'static Framework) -> Kit<'static> {
    framework.kit(&[open_type()]).unwrap()
}

/// The script of the well-known secp256k1 generator key. Anyone can spend it.
pub fn ordinary_script() -> ScriptPublicKey {
    let key = hex::decode("79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798").unwrap();
    pay_to_address_script(&Address::new(Prefix::Testnet, Version::PubKey, &key))
}

/// A second ordinary script, distinct from [`ordinary_script`].
pub fn other_script() -> ScriptPublicKey {
    let key = hex::decode("c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5").unwrap();
    pay_to_address_script(&Address::new(Prefix::Testnet, Version::PubKey, &key))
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

/// The live output of one controller of the open type.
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
    /// the open type asks for nothing.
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

/// Fund a controller of the open type and return it verified.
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
    Account::verify_genesis(&account_genesis(kit, tag, controller), kit, &AccountState::naming(controller)).unwrap()
}

/// Fund a controller of the open type and the account that names it.
pub fn open_account(kit: &Kit<'_>, tag: u8) -> (Account, Controller) {
    let controller = open_controller(kit, tag);
    (open_account_naming(kit, tag, controller.id), controller)
}

/// Pay `value` to the account's receive script from an ordinary wallet and
/// return the transaction and what it spent.
pub fn deposit_tx(kit: &Kit<'_>, account_id: Hash, tag: u8, value: u64) -> (Transaction, UtxoEntry) {
    let funding = ordinary_coin(tag, value + FEE);
    let context = TxContext::new().input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0).output(
        kit.asset_script(account_id).unwrap(),
        None,
        value,
    );
    let mut tx = kit.build(&context).unwrap();
    commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo)).unwrap();
    (tx, funding.utxo)
}

/// Deposit `value` and return the resulting asset.
pub fn deposit(kit: &Kit<'_>, account_id: Hash, tag: u8, value: u64) -> Coin {
    Coin::from_output(&deposit_tx(kit, account_id, tag, value).0, 0).unwrap()
}

pub fn pay(value: u64) -> Output {
    Output::unbound(value, ordinary_script())
}

/// A transaction of `account` beside `controller`, built through the Argent
/// runtime: the account and the controller as inputs 0 and 1, their
/// successors as outputs 0 and 1, then `assets` and `outputs`. The account
/// comes back naming `next_controller`, or the controller it named.
pub fn spend(
    kit: &Kit<'_>,
    account: &Account,
    controller: &Controller,
    next_controller: Option<Hash>,
    assets: &[Coin],
    outputs: &[Output],
) -> (Transaction, Vec<UtxoEntry>) {
    let next = account.next(next_controller).unwrap();
    let mut context = account
        .begin(&next)
        .actor_input(OPEN, controller.state(), EntryCall::new("spend"), controller.coin.outpoint, controller.coin.utxo.clone(), 0)
        .actor_output(OPEN, controller.state(), CovenantBinding::new(1, controller.id), controller.coin.utxo.amount);
    for asset in assets {
        context = kit.asset_input(context, account.id, asset).unwrap();
    }
    for output in outputs {
        context = context.output(output.script.clone(), output.covenant, output.value);
    }
    let mut tx = kit.build(&context).unwrap();
    let entries: Vec<UtxoEntry> = [&account.coin, &controller.coin].into_iter().chain(assets).map(|coin| coin.utxo.clone()).collect();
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
        Self { unlock: Account::unlock(kit, &account.state, next_controller).unwrap(), coin: account.coin.clone() }
    }

    pub fn controller(controller: &Controller) -> Self {
        Self { unlock: controller.unlock(), coin: controller.coin.clone() }
    }

    pub fn asset(kit: &Kit<'_>, account_id: Hash, coin: Coin) -> Self {
        Self { unlock: kit.asset_unlock(account_id).unwrap(), coin }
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
    TransactionOutput::with_covenant(value, Account::script(kit, state).unwrap(), Some(CovenantBinding::new(input, account.id)))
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
/// `assets`; their successors, then `outputs`. A test takes it apart.
pub fn honest(
    kit: &Kit<'_>,
    account: &Account,
    controller: &Controller,
    assets: &[Coin],
    outputs: &[TransactionOutput],
) -> (Vec<Extra>, Vec<TransactionOutput>) {
    let mut inputs = vec![Extra::account(kit, account, account.state.controller), Extra::controller(controller)];
    inputs.extend(assets.iter().map(|asset| Extra::asset(kit, account.id, asset.clone())));
    let mut created =
        vec![account_output(kit, account, &account.state, account.coin.utxo.amount, 0), controller_output(kit, controller, 1)];
    created.extend(outputs.iter().cloned());
    (inputs, created)
}

/// Sign input `index`, which spends [`ordinary_script`], over the whole transaction.
pub fn sign_ordinary(tx: &mut Transaction, entries: &[UtxoEntry], index: usize) {
    let mut secret = [0; 32];
    secret[31] = 1;
    let script = sign_input(&PopulatedTransaction::new(tx, entries.to_vec()), index, &secret, SIG_HASH_ALL);
    tx.inputs[index].signature_script = script;
    tx.finalize();
}

/// Run one input with no budget limit and return its result.
pub fn run(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<u64, TxScriptError> {
    execute_input(tx, entries, index, Budget::Unlimited)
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

/// Assert that every input passes.
pub fn assert_accepted(tx: &Transaction, entries: &[UtxoEntry]) {
    for index in 0..entries.len() {
        if let Err(error) = run(tx, entries, index) {
            panic!("input {index} failed: {error}");
        }
    }
}

/// Assert that input `index` passes.
pub fn assert_passes(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    if let Err(error) = run(tx, entries, index) {
        panic!("input {index} failed: {error}");
    }
}

// ---------------------------------------------------------------------------
// KCC-20. The token program is the reference implementation's: its source,
// read from its checkout under `upstream/` and used as it is.
// ---------------------------------------------------------------------------

/// The checkout of the KCC-20 reference implementation.
pub fn reference() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/kcc20-reference")
}

/// The reference token's KCC-20 configuration file.
pub fn token_configuration() -> std::path::PathBuf {
    reference().join("fixtures/public-mint/kcc20.json")
}

/// The reference token, recompiled from its source into `out` and accepted
/// only if the result is the program it publishes.
pub fn rebuild_token(out: &Path) -> Token {
    Token::rebuild(&token_configuration(), &reference().join("contracts/public_mint.ag"), out).unwrap()
}

pub fn token() -> &'static Token {
    static BUILT: OnceLock<Token> = OnceLock::new();
    // The artifact is held in memory, as the framework's are.
    BUILT.get_or_init(|| rebuild_token(tempfile::tempdir().unwrap().path()))
}

/// The kit of a wallet that also knows the token program. The controllers
/// are still of the open type.
pub fn token_kit() -> Kit<'static> {
    framework().kit_holding(&[open_type()], &[token()]).unwrap()
}

/// Sompi a fixture token output carries.
pub const TOKEN_SOMPI: u64 = KAS;
/// The extension commitment of the fixture token.
pub const EXTENSION: Word = [0; 32];
/// The most tokens the fixture minter issues at once.
pub const MINT_LIMIT: u64 = 1_000_000;

/// The x-only public key of `secret`.
pub fn x_only(secret: &[u8; 32]) -> Word {
    secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret).unwrap().x_only_public_key().0.serialize()
}

/// `amount` tokens owned by the key of `secret`, closed to borrowed receive.
pub fn key_held(secret: &[u8; 32], amount: u64) -> TokenState {
    TokenState {
        amount,
        owner: x_only(secret),
        owner_scheme: kcc20::OWNER_P2PK_SCHNORR,
        borrow_scheme: kcc20::BORROW_DISABLED,
        borrow_guard: [0; 32],
        extension_commitment: EXTENSION,
    }
}

/// A token output holding `state` and the fixture's sompi.
pub fn to(state: TokenState) -> TokenOutput {
    TokenOutput { state, value: TOKEN_SOMPI }
}

/// What a KCC-20 key owner's witness carries: a signature by `secret` over
/// the whole transaction, then the signature-hash type.
pub fn transaction_signature(tx: &MutableTransaction<Transaction>, index: usize, secret: &[u8; 32]) -> Vec<u8> {
    let script = sign_input(&tx.as_verifiable(), index, secret, SIG_HASH_ALL);
    assert_eq!((script.len(), script[0]), (66, 65), "expected one push of a signature and its type");
    script[1..].to_vec()
}

/// A token of the reference program: its public minter and what is left of
/// the supply.
pub struct Minter {
    pub token_id: Hash,
    coin: Coin,
    remaining: u64,
}

impl Minter {
    fn app() -> &'static str {
        token().actor().split("::").next().unwrap()
    }

    fn actor() -> String {
        format!("{}::PublicMint", Self::app())
    }

    fn state(remaining: u64) -> BTreeMap<String, ArtifactValue> {
        state! {
            remaining: remaining as i64,
            mint_amount: MINT_LIMIT as i64,
            owner: x_only(&[0x4d; 32]),
            extension_commitment: EXTENSION
        }
    }

    /// Launch a token as the reference describes: a minter holding the
    /// whole supply as its allowance and a seed, in one genesis group.
    pub fn launch(kit: &Kit<'_>, tag: u8) -> Self {
        let supply = 21 * MINT_LIMIT;
        let funding = ordinary_coin(tag, 2 * KAS + FEE);
        let seed = format!("{}::TokenSeed", Self::app());
        let context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
            .actor_genesis_output(0, "launch::token", Self::actor().as_str(), Self::state(supply), KAS)
            .actor_genesis_output(
                0,
                "launch::token",
                seed.as_str(),
                state! { owner: x_only(&[0x4d; 32]), extension_commitment: EXTENSION },
                KAS,
            );
        let mut tx = kit.build(&context).unwrap();
        commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo)).unwrap();
        let coin = Coin::from_output(&tx, 0).unwrap();
        Self { token_id: coin.utxo.covenant_id.unwrap(), coin, remaining: supply }
    }

    /// Mint `state.amount` tokens into a new output holding `state`. Anyone
    /// can: the minter is public and asks nobody.
    pub fn mint(&mut self, kit: &Kit<'_>, tag: u8, state: TokenState) -> TokenCoin {
        let (tx, _) = self.mint_tx(kit, tag, state);
        token_coin(&tx, 1, state)
    }

    /// The minting transaction and its spent entries. The new token output
    /// is output 1.
    pub fn mint_tx(&mut self, kit: &Kit<'_>, tag: u8, state: TokenState) -> (Transaction, Vec<UtxoEntry>) {
        let funding = ordinary_coin(tag, TOKEN_SOMPI + FEE);
        let left = self.remaining - state.amount;
        let binding = CovenantBinding::new(0, self.token_id);
        let context = TxContext::new()
            .actor_input(
                Self::actor().as_str(),
                Self::state(self.remaining),
                EntryCall::new("mint").args(args![state.artifact().unwrap()]),
                self.coin.outpoint,
                self.coin.utxo.clone(),
                0,
            )
            .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
            .actor_output(Self::actor().as_str(), Self::state(left), binding, self.coin.utxo.amount)
            .actor_output(token().actor(), state.artifact().unwrap(), binding, TOKEN_SOMPI);
        let mut tx = kit.build(&context).unwrap();
        let entries = vec![self.coin.utxo.clone(), funding.utxo];
        commit_storage_mass(&mut tx, &entries).unwrap();
        assert_accepted(&tx, &entries);
        self.coin = Coin::from_output(&tx, 0).unwrap();
        self.remaining = left;
        (tx, entries)
    }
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

/// The token output `index` of `tx`, holding `state`.
pub fn token_coin(tx: &Transaction, index: u32, state: TokenState) -> TokenCoin {
    TokenCoin { coin: Coin::from_output(tx, index).unwrap(), state }
}

/// Where [`token_spend`] puts the token inputs behind `assets` assets, and
/// the asset a token held at the address points to.
pub fn token_layout(assets: usize) -> Layout {
    Layout { first_input: 2 + assets, asset: (assets > 0).then_some(2) }
}

/// As [`spend`], with `transfers` laid out behind it: the token inputs
/// follow the assets and the token outputs follow `outputs`.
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
    assets: &[Coin],
    outputs: &[Output],
    transfers: &[Transfer],
    layout: Layout,
) -> Result<(Transaction, Vec<UtxoEntry>), BuilderError> {
    let next = account.next(None).unwrap();
    let mut context = account
        .begin(&next)
        .actor_input(OPEN, controller.state(), EntryCall::new("spend"), controller.coin.outpoint, controller.coin.utxo.clone(), 0)
        .actor_output(OPEN, controller.state(), CovenantBinding::new(1, controller.id), controller.coin.utxo.amount);
    for asset in assets {
        context = kit.asset_input(context, account.id, asset).unwrap();
    }
    context = Transfer::append_inputs(context, kit, account.id, transfers, layout).unwrap();
    for output in outputs {
        context = context.output(output.script.clone(), output.covenant, output.value);
    }
    context = Transfer::append_outputs(context, kit, transfers, layout).unwrap();
    let mut tx = kit.build(&context)?;
    let entries: Vec<UtxoEntry> = [&account.coin, &controller.coin]
        .into_iter()
        .chain(assets)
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
    assets: &[Coin],
    outputs: &[Output],
    transfers: &[Transfer],
) -> (Transaction, Vec<UtxoEntry>) {
    try_token_spend(kit, account, controller, assets, outputs, transfers, token_layout(assets.len())).unwrap()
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
