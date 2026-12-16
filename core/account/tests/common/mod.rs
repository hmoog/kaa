//! Shared fixtures. Every key and UTXO here is a public test value.
//!
//! The controllers in these tests are open controllers, of the script in `tests/contracts/open.ag`,
//! which checks nothing. Whatever a test shows with such a controller is enforced by the account
//! and the coin alone.
#![allow(dead_code)]

use std::{collections::BTreeMap, path::Path, sync::OnceLock};

use argent_runtime::{
    Artifact, ArtifactValue, BuilderError, EntryCall, InputSigScript, TxContext, args,
    covenant_engine_flags, state,
};
use kaa_core_account::{Account, Request};
/// What the devkit adds to an account: its opening, its place in a transaction, and the spend
/// builder.
pub use kaa_devkit_argent::AccountCoinExt;
use kaa_devkit_argent::{
    ArtifactExt, Kit,
    kcc20::{Token, TokenCoin, TokenOutput, Transfer},
};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, TransactionExt, Word};
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{
        CovenantBinding, ScriptPublicKey, Transaction, TransactionInput, TransactionOutput,
        UtxoEntry,
    },
};
use kaspa_txscript::{opcodes::codes::OpData32, pay_to_script_hash_signature_script_with_flags};
use kaspa_txscript_errors::TxScriptError;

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
    Kit::new(&[open_type()]).unwrap()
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

    /// The signature script that spends this controller beside an account at input 0 that is only
    /// spent: [`Controller::unlock_asked`] with that account's request.
    pub fn unlock(&self) -> Vec<u8> {
        self.unlock_asked(asked(0, false))
    }

    /// The signature script that spends this controller beside the caller that asks `request` of
    /// it. It holds nothing else: an open controller answers every request.
    pub fn unlock_asked(&self, request: Request) -> Vec<u8> {
        let args = [ArtifactValue::Bytes(request.number.to_vec())];
        open_type().entry_witness(OPEN_CONTRACT, self.state(), "spend", &args).unwrap()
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
    let tx = kit
        .launch(
            &Coin::funding(tag, 1, RESERVE + FEE),
            InputSigScript::ordinary(),
            OPEN,
            state! { tag: word },
            RESERVE,
            &[],
        )
        .unwrap();
    let script = kit.actor_script(OPEN, state! { tag: word }).unwrap();
    let (id, coin) = tx.verify_singleton_genesis(&script, "controller").unwrap();
    Controller { id, coin, tag: word }
}

/// The funding transaction of an account that names `controller`.
pub fn account_genesis(kit: &Kit<'_>, tag: u8, controller: Hash) -> Transaction {
    AccountCoin::genesis(
        kit,
        &Coin::funding(tag, 3, RESERVE + FEE),
        InputSigScript::ordinary(),
        &kit.framework.account(controller).unwrap(),
        RESERVE,
        &[],
    )
    .unwrap()
}

/// Fund an account that names `controller`, already open, and return it verified.
pub fn open_account_naming(kit: &Kit<'_>, tag: u8, controller: Hash) -> AccountCoin {
    AccountCoin::verify_genesis(
        &account_genesis(kit, tag, controller),
        &kit.framework.account(controller).unwrap(),
    )
    .unwrap()
}

/// Fund an open controller and the account that names it.
pub fn open_account(kit: &Kit<'_>, tag: u8) -> (AccountCoin, Controller) {
    let controller = open_controller(kit, tag);
    (open_account_naming(kit, tag, controller.id), controller)
}

pub fn pay(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::ordinary())
}

/// The request of the caller at input `caller`, changed or only spent.
pub fn asked(caller: u16, changed: bool) -> Request {
    Request::new(caller, changed).unwrap()
}

/// The open controller's entry, called with `request` of its caller.
pub fn open_call(request: Request) -> EntryCall<'static> {
    EntryCall::new("spend").args(args![ArtifactValue::Bytes(request.number.to_vec())])
}

/// A transaction of `account` beside `controller`, built through the Argent runtime: the account
/// and the controller as inputs 0 and 1, their successors as outputs 0 and 1, then `coins` and
/// `outputs`. The account comes back naming `next_controller`, or the controller it named.
pub fn spend(
    kit: &Kit<'_>,
    account: &AccountCoin,
    controller: &Controller,
    next_controller: Option<Hash>,
    coins: &[Coin],
    outputs: &[TransactionOutput],
) -> (Transaction, Vec<UtxoEntry>) {
    let next = next_controller
        .map_or(account.account, |controller| account.next_account(controller).unwrap());
    let mut context = account
        .enter(TxContext::new(), &next)
        .unwrap()
        .actor_input(
            OPEN,
            controller.state(),
            open_call(account.account.request(0, next.controller).unwrap()),
            controller.coin.outpoint,
            controller.coin.utxo.clone(),
            0,
        )
        .actor_output(
            OPEN,
            controller.state(),
            CovenantBinding::new(1, controller.id),
            controller.coin.utxo.amount,
        );
    for coin in coins {
        context = kit.address_input(context, account.id, coin).unwrap();
    }
    for output in outputs {
        context = context.output(output.script_public_key.clone(), output.covenant, output.value);
    }
    let mut tx = kit.build(&context).unwrap();
    let entries: Vec<UtxoEntry> = [&account.coin, &controller.coin]
        .into_iter()
        .chain(coins)
        .map(|coin| coin.utxo.clone())
        .collect();
    tx.commit_storage_mass(&entries).unwrap();
    (tx, entries)
}

/// An input and the signature script that spends it.
#[derive(Clone)]
pub struct Extra {
    pub coin: Coin,
    pub unlock: Vec<u8>,
}

impl Extra {
    pub fn account(account: &AccountCoin, next_controller: Hash) -> Self {
        let mut updated = account.account;
        Self {
            unlock: updated.update_controller(next_controller).to_vec(),
            coin: account.coin.clone(),
        }
    }

    /// The controller beside an account at input 0 that is only spent.
    pub fn controller(controller: &Controller) -> Self {
        Self { unlock: controller.unlock(), coin: controller.coin.clone() }
    }

    /// The controller beside the caller that asks `request` of it.
    pub fn controller_asked(controller: &Controller, request: Request) -> Self {
        Self { unlock: controller.unlock_asked(request), coin: controller.coin.clone() }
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

/// The account's successor as an output: bound to input `input` under the account ID, holding
/// `next` and `value`.
pub fn account_output(
    account: &AccountCoin,
    next: &Account,
    value: u64,
    input: u16,
) -> TransactionOutput {
    TransactionOutput::with_covenant(
        value,
        next.script_public_key(),
        Some(CovenantBinding::new(input, account.id)),
    )
}

/// The account spent with `pushes` for a witness, whatever they are.
pub fn account_pushing(account: &AccountCoin, pushes: Vec<u8>) -> Extra {
    let redeem = account.account.redeem_script().to_vec();
    Extra {
        unlock: pay_to_script_hash_signature_script_with_flags(
            redeem,
            pushes,
            covenant_engine_flags(),
        )
        .unwrap(),
        coin: account.coin.clone(),
    }
}

/// The pushes of an account's witness that names `next`.
pub fn naming(next: Hash) -> Vec<u8> {
    [&[OpData32][..], &next.as_bytes()].concat()
}

/// The account of `kit` naming zero, which its script never lets it come to name.
pub fn zero_account(kit: &Kit<'_>) -> Account {
    Account { controller: Hash::default(), ..kit.framework.account_template }
}

/// An account naming zero as an output under `id`, bound to input `input`, holding [`RESERVE`].
pub fn zero_output(kit: &Kit<'_>, id: Hash, input: u16) -> TransactionOutput {
    TransactionOutput::with_covenant(
        RESERVE,
        zero_account(kit).script_public_key(),
        Some(CovenantBinding::new(input, id)),
    )
}

/// `coin`, an account in `kit` naming zero, spent with `pushes`.
pub fn zero_pushing(kit: &Kit<'_>, coin: Coin, pushes: Vec<u8>) -> Extra {
    let redeem = zero_account(kit).redeem_script().to_vec();
    Extra {
        unlock: pay_to_script_hash_signature_script_with_flags(
            redeem,
            pushes,
            covenant_engine_flags(),
        )
        .unwrap(),
        coin,
    }
}

/// The controller's successor as an output, bound to input `input`.
pub fn controller_output(kit: &Kit<'_>, controller: &Controller, input: u16) -> TransactionOutput {
    TransactionOutput::with_covenant(
        controller.coin.utxo.amount,
        controller.script(kit),
        Some(CovenantBinding::new(input, controller.id)),
    )
}

/// The honest layout by hand: the account and the controller, then `coins`; their successors, then
/// `outputs`. A test takes it apart.
pub fn honest(
    kit: &Kit<'_>,
    account: &AccountCoin,
    controller: &Controller,
    coins: &[Coin],
    outputs: &[TransactionOutput],
) -> (Vec<Extra>, Vec<TransactionOutput>) {
    let mut inputs =
        vec![Extra::account(account, account.account.controller), Extra::controller(controller)];
    inputs.extend(coins.iter().map(|coin| Extra::address(kit, account.id, coin.clone())));
    let mut created = vec![
        account_output(account, &account.account, account.coin.utxo.amount, 0),
        controller_output(kit, controller, 1),
    ];
    created.extend(outputs.iter().cloned());
    (inputs, created)
}

/// Assert that input `index` is rejected by its own script: a failed `require`, a broken covenant
/// rule, or a read of an input or output the transaction does not have.
pub fn assert_rejected(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    match tx.run(entries, index) {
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
// KCC-20. The token program is the reference implementation's: its source, read from its checkout
// under `upstream/` and used as it is.
// ---------------------------------------------------------------------------

/// The kit of a wallet that also knows the token program. The controllers are still open
/// controllers.
pub fn token_kit() -> Kit<'static> {
    Kit::holding(&[open_type()], &[Token::reference()]).unwrap()
}

/// An ordinary KCC-20 transfer by a key holder: `from` is spent with a signature by `secret` and
/// `to` is created. An ordinary coin pays.
pub fn key_transfer(
    kit: &Kit<'_>,
    from: &TokenCoin,
    secret: &[u8; 32],
    to: &[TokenOutput],
    tag: u8,
) -> (Transaction, Vec<UtxoEntry>) {
    let created: u64 = to.iter().map(|output| output.value).sum();
    let funding = Coin::ordinary(tag, created + FEE);
    let next: Vec<_> = to.iter().map(|output| output.state.artifact().unwrap()).collect();
    let call = EntryCall::new("transfer").args_with(|tx, index| {
        let mut witness = vec![Transfer::PATH_NORMAL];
        witness.extend(tx.signature_by(index, secret));
        args![next.clone(), witness]
    });
    let binding = CovenantBinding::new(0, from.token_id().unwrap());
    let mut context = TxContext::new()
        .actor_input(
            Token::reference().actor(),
            from.state.artifact().unwrap(),
            call,
            from.coin.outpoint,
            from.coin.utxo.clone(),
            0,
        )
        .input(funding.outpoint, funding.utxo.clone(), InputSigScript::ordinary(), 0);
    for output in to {
        context = context.actor_output(
            Token::reference().actor(),
            output.state.artifact().unwrap(),
            binding,
            output.value,
        );
    }
    let mut tx = kit.build(&context).unwrap();
    let entries = vec![from.coin.utxo.clone(), funding.utxo];
    tx.commit_storage_mass(&entries).unwrap();
    (tx, entries)
}

/// The coin a token held at the address points to in [`token_spend`] with `coins` coins: the first
/// of them, at input 2.
pub fn pointed_coin(coins: usize) -> Option<usize> {
    (coins > 0).then_some(2)
}

/// The token outputs of `transfers` as a transaction makes them whose token inputs start at input
/// `first`: the first input of each transfer admits that transfer's outputs.
pub fn tokens_created(
    kit: &Kit<'_>,
    transfers: &[Transfer],
    first: usize,
) -> Vec<TransactionOutput> {
    let mut leader = first;
    let mut created = Vec::new();
    for transfer in transfers {
        created.extend(transfer.created(kit, leader).unwrap());
        leader += transfer.inputs.len();
    }
    created
}

/// The token outputs `transfers` spend, in input order.
pub fn token_coins(transfers: &[Transfer]) -> impl Iterator<Item = &Coin> {
    transfers.iter().flat_map(|transfer| &transfer.inputs).map(|input| &input.coin)
}

/// As [`spend`], with `transfers` laid out behind it: the token inputs follow the coins and the
/// token outputs follow `outputs`. A token held at the address points at input `coin`.
///
/// Nothing is checked first, so that a test can lay out what [`Transfer::check_all`] refuses. The
/// Argent runtime runs every input in Rusty Kaspa's script engine, in order, before it hands out a
/// transaction. It returns the transaction and its spent entries, or the error that names the first
/// input whose script refused.
pub fn try_token_spend(
    kit: &Kit<'_>,
    account: &AccountCoin,
    controller: &Controller,
    coins: &[Coin],
    outputs: &[TransactionOutput],
    transfers: &[Transfer],
    coin: Option<usize>,
) -> Result<(Transaction, Vec<UtxoEntry>), BuilderError> {
    let next = account.account;
    let mut context = account
        .enter(TxContext::new(), &next)
        .unwrap()
        .actor_input(
            OPEN,
            controller.state(),
            open_call(asked(0, false)),
            controller.coin.outpoint,
            controller.coin.utxo.clone(),
            0,
        )
        .actor_output(
            OPEN,
            controller.state(),
            CovenantBinding::new(1, controller.id),
            controller.coin.utxo.amount,
        );
    for coin in coins {
        context = kit.address_input(context, account.id, coin).unwrap();
    }
    for output in outputs {
        context = context.output(output.script_public_key.clone(), output.covenant, output.value);
    }
    for transfer in transfers {
        context = transfer.append(context, kit, account.id, coin).unwrap();
    }
    let mut tx = kit.build(&context)?;
    let entries: Vec<UtxoEntry> = [&account.coin, &controller.coin]
        .into_iter()
        .chain(coins)
        .chain(token_coins(transfers))
        .map(|coin| coin.utxo.clone())
        .collect();
    tx.commit_storage_mass(&entries).unwrap();
    Ok((tx, entries))
}

/// [`try_token_spend`] in the usual layout, for a transaction that must build.
pub fn token_spend(
    kit: &Kit<'_>,
    account: &AccountCoin,
    controller: &Controller,
    coins: &[Coin],
    outputs: &[TransactionOutput],
    transfers: &[Transfer],
) -> (Transaction, Vec<UtxoEntry>) {
    try_token_spend(kit, account, controller, coins, outputs, transfers, pointed_coin(coins.len()))
        .unwrap()
}

/// The input whose script refused a transaction the runtime laid out: a failed `require` in that
/// input, after every input before it had passed.
pub fn refused_input(built: Result<(Transaction, Vec<UtxoEntry>), BuilderError>) -> usize {
    match built {
        Ok(_) => panic!("the transaction unexpectedly built"),
        Err(BuilderError::InputScript {
            input_index,
            source: TxScriptError::VerifyError | TxScriptError::EvalFalse,
        }) => input_index,
        Err(error) => panic!("the transaction failed for an unexpected reason: {error}"),
    }
}
