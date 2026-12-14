//! Shared fixtures. Every key, seed and UTXO here is a public test value.
#![allow(dead_code)]

use std::sync::OnceLock;

use argent_runtime::{ArgValue, ArtifactValue, EntryCall, InputSigScript, TxContext, args};
/// What the devkit adds to an account: its opening, its place in a transaction, and the spend
/// builder.
pub use kaa_devkit_argent::AccountCoinExt;
use kaa_devkit_argent::{
    ArtifactExt, Compiled, Controller, Kit, kcc20,
    kcc20::{Token, TokenCoin, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, TransactionExt, Word};
use kaa_examples_sigscheme_ots::{Ots, OtsState, Signature, SigningKey, Spend};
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
use kaspa_txscript::covenants::CovenantsContext;
use kaspa_txscript_errors::{CovenantsError, TxScriptError};

/// Where each stands in a spend of an account that names the controller directly, as an input and
/// as an output.
pub const AT_ACCOUNT: usize = 0;
pub const AT_OTS: usize = 1;
/// The first input and the first output after those two.
pub const FIRST_FREE: usize = 2;

pub fn scripts() -> &'static Compiled {
    static BUILT: OnceLock<Compiled> = OnceLock::new();
    BUILT.get_or_init(|| Ots::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap())
}

pub fn kit() -> Kit<'static> {
    scripts().kit(&[]).unwrap()
}

/// A chain of one-time keys. `guards[i]` is live while `keys[i]` is unused, and the last key is
/// terminal: its guard commits to a zero predecessor.
pub struct Chain {
    pub seeds: Vec<Word>,
    pub guards: Vec<Word>,
}

impl Chain {
    pub fn new(tag: u8, length: u8) -> Self {
        let seeds: Vec<Word> = (0..length).map(|i| [tag.wrapping_add(i); 32]).collect();
        let mut guards = vec![[0; 32]; seeds.len()];
        let mut previous = [0; 32];
        for (index, seed) in seeds.iter().enumerate().rev() {
            previous = SigningKey::link(previous, SigningKey::from_seed(*seed).public_key());
            guards[index] = previous;
        }
        Self { seeds, guards }
    }

    pub fn head(&self) -> Word {
        self.guards[0]
    }

    pub fn key(&self, index: usize) -> SigningKey {
        SigningKey::from_seed(self.seeds[index])
    }

    /// The guard a spend with key `index` falls back to. The last key has none: its spend installs
    /// the head of another chain.
    pub fn after(&self, index: usize) -> Word {
        self.guards[index + 1]
    }
}

/// Fund a one-time-signature sigscheme holding `guard` and return it verified.
pub fn open_ots(kit: &Kit<'_>, tag: u8, guard: Word) -> Ots {
    let state = OtsState { guard };
    let tx = Ots::genesis(
        kit,
        &Coin::funding(tag, 1, RESERVE + FEE),
        InputSigScript::ordinary(),
        &state,
        RESERVE,
        &[],
    )
    .unwrap();
    Ots::verify_genesis(&tx, kit, &state).unwrap()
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

/// Open an account that names a one-time-signature sigscheme holding `guard`, and return both
/// verified.
pub fn open_account(kit: &Kit<'_>, tag: u8, guard: Word) -> (AccountCoin, Ots) {
    let signer = open_ots(kit, tag, guard);
    (open_account_naming(kit, tag, signer.id), signer)
}

pub fn pay(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::ordinary())
}

/// `value` back at the account's receive address.
pub fn change(kit: &Kit<'_>, account_id: Hash, value: u64) -> TransactionOutput {
    TransactionOutput::new(value, kit.framework.address(account_id).unwrap().script_public_key())
}

/// A spend of `account`, which names `signer`, that leaves the account as it is.
pub fn spend(
    account: &AccountCoin,
    signer: &Ots,
    previous: Word,
    coins: Vec<Coin>,
    outputs: Vec<TransactionOutput>,
) -> Spend {
    Spend {
        account: account.clone(),
        path: vec![],
        repair: false,
        signer: signer.clone(),
        next_controller: None,
        close: false,
        next: OtsState { guard: previous },
        coins,
        outputs,
        transfers: vec![],
        lock_time: 0,
        beside: vec![],
        output_order: vec![],
    }
}

/// Sign a spend with a raw one-time key. No journal: tests only.
pub fn signature(kit: &Kit<'_>, spend: &Spend, key: SigningKey) -> Signature {
    key.sign(&spend.message(kit).unwrap().bytes().unwrap())
}

/// Sign and assemble a spend with a raw one-time key.
pub fn signed(kit: &Kit<'_>, spend: &Spend, key: SigningKey) -> Transaction {
    spend.assemble(kit, &signature(kit, spend, key)).unwrap()
}

/// An input and the signature script that spends it.
#[derive(Clone)]
pub struct Extra {
    pub coin: Coin,
    pub unlock: Vec<u8>,
}

impl Extra {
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
pub fn raw(
    inputs: &[Extra],
    outputs: &[TransactionOutput],
    payload: &[u8],
    lock_time: u64,
) -> (Transaction, Vec<UtxoEntry>) {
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
        lock_time,
        SUBNETWORK_ID_NATIVE,
        0,
        payload.to_vec(),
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

/// A spend with the account and the controller it names as inputs 0 and 1, described piece by
/// piece, so that a test can change one piece.
#[derive(Clone)]
pub struct Raw {
    pub account: AccountCoin,
    /// The controller the account's witness names for its successor. The honest spend names the
    /// one the account holds.
    pub next_controller: Hash,
    pub signer: Ots,
    /// The `previous` word of the witness: the guard the successor holds.
    pub previous: Word,
    /// Inputs 2.. and their witnesses.
    pub extras: Vec<Extra>,
    /// Every output, the two successors included.
    pub outputs: Vec<TransactionOutput>,
    pub lock_time: u64,
    pub payload: Vec<u8>,
}

impl Raw {
    /// The honest layout: the two successors, then `outputs`, then the token outputs. The coins,
    /// then the token inputs.
    pub fn honest(kit: &Kit<'_>, plan: &Spend) -> Self {
        let account = plan.account.id;
        let mut outputs = vec![
            TransactionOutput::with_covenant(
                plan.account.coin.utxo.amount,
                plan.next_account().unwrap().script_public_key(),
                Some(CovenantBinding::new(AT_ACCOUNT as u16, account)),
            ),
            TransactionOutput::with_covenant(
                plan.signer.coin.utxo.amount,
                Ots::script(kit, &plan.next).unwrap(),
                Some(CovenantBinding::new(AT_OTS as u16, plan.signer.id)),
            ),
        ];
        // The outputs of the spend's own choosing, then the token outputs.
        let tokens =
            Transfer::created(kit, &plan.transfers, token_layout(plan.coins.len())).unwrap();
        outputs.extend(plan.outputs.iter().chain(&tokens).cloned());
        // The coins, then the token inputs.
        let mut extras: Vec<Extra> =
            plan.coins.iter().map(|coin| Extra::address(kit, account, coin.clone())).collect();
        let witnesses = token_witnesses(&plan.transfers, plan.coins.len());
        extras.extend(
            Transfer::coins(&plan.transfers)
                .zip(witnesses)
                .map(|(coin, unlock)| Extra { coin: coin.clone(), unlock }),
        );
        Self {
            account: plan.account.clone(),
            next_controller: plan.next_account().unwrap().controller,
            signer: plan.signer.clone(),
            previous: plan.next.guard,
            extras,
            outputs,
            lock_time: plan.lock_time,
            payload: vec![],
        }
    }

    fn coins(&self) -> impl Iterator<Item = &Coin> {
        [&self.account.coin, &self.signer.coin]
            .into_iter()
            .chain(self.extras.iter().map(|extra| &extra.coin))
    }

    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.coins().map(|coin| coin.utxo.clone()).collect()
    }

    /// The transaction of this layout with every witness left empty: what the engine's signing hash
    /// covers, which leaves witnesses out.
    pub fn unsigned(&self) -> Transaction {
        let inputs = self
            .coins()
            .map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0))
            .collect();
        Transaction::new(
            TX_VERSION_TOCCATA,
            inputs,
            self.outputs.clone(),
            self.lock_time,
            SUBNETWORK_ID_NATIVE,
            0,
            self.payload.clone(),
        )
    }

    /// The engine's signing hash of the controller's input: the `m` an owner signs for this layout.
    pub fn sighash(&self) -> Word {
        self.unsigned().signing_hash(&self.entries(), AT_OTS).unwrap()
    }

    /// The message bytes with `m`, assembled without the wallet-side sanity checks.
    pub fn message_with(&self, m: Word) -> Vec<u8> {
        let mut bytes = self.signer.id.as_bytes().to_vec();
        bytes.extend_from_slice(&self.account.id.as_bytes());
        bytes.extend_from_slice(&self.signer.state.guard);
        bytes.extend_from_slice(&self.previous);
        bytes.extend_from_slice(&m);
        bytes
    }

    /// The message an owner signs for exactly this layout.
    pub fn message(&self) -> Vec<u8> {
        self.message_with(self.sighash())
    }

    /// Build the transaction with `signature` in the controller's witness, and with this layout's
    /// own `m` and the helper signature over it: everything in the witness but the one-time
    /// signature fits the layout.
    pub fn build(&self, kit: &Kit<'_>, signature: &Signature) -> Transaction {
        let m = self.sighash();
        self.build_with(kit, signature, m, &Ots::helper_signature(&m))
    }

    /// Build the transaction with this witness for the controller.
    pub fn build_with(
        &self,
        kit: &Kit<'_>,
        signature: &Signature,
        m: Word,
        helper: &[u8],
    ) -> Transaction {
        let mut updated = self.account.account;
        let mut inputs = vec![
            Extra {
                coin: self.account.coin.clone(),
                unlock: updated.update_controller(self.next_controller).to_vec(),
            },
            Extra {
                coin: self.signer.coin.clone(),
                unlock: Ots::unlock_with_helper(
                    kit,
                    &self.signer.state,
                    AT_ACCOUNT,
                    self.previous,
                    signature,
                    m,
                    helper,
                )
                .unwrap(),
            },
        ];
        inputs.extend(self.extras.iter().cloned());
        raw(&inputs, &self.outputs, &self.payload, self.lock_time).0
    }

    /// Sign exactly this layout with `key`, as a careless or coerced owner might, and build it.
    pub fn owner_signed(&self, kit: &Kit<'_>, key: SigningKey) -> Transaction {
        self.build(kit, &key.sign(&self.message()))
    }
}

/// The engine's signing hash of input `index`: the `m` a controller spent there signs.
pub fn sighash(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Word {
    tx.signing_hash(entries, index).unwrap()
}

/// Put into input `at` of `tx` the witness of the controller `signer` with `signature` over a
/// message with `m`, for the account at input `account`, the helper signature over `m`, and
/// `previous` for its successor.
#[allow(clippy::too_many_arguments)]
pub fn put_witness(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    at: usize,
    account: usize,
    signer: &OtsState,
    previous: Word,
    signature: &Signature,
    m: Word,
) {
    tx.inputs[at].signature_script =
        Ots::unlock(kit, signer, account, previous, signature, m).unwrap();
    tx.finalize();
}

/// Whether the covenant bindings of the transaction are well formed: every bound output continues
/// the covenant of the input that admits it, or starts one. A transaction that is not well bound
/// runs no script at all, so its failure says nothing about any script.
pub fn well_bound(tx: &Transaction, entries: &[UtxoEntry]) -> Result<(), String> {
    CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec()))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Assert that input `index` is rejected by its own script: a failed `require`, or a read of an
/// input or an output the transaction does not have. The transaction has to be well bound, so that
/// a script ran.
pub fn assert_rejected(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    if let Err(error) = well_bound(tx, entries) {
        panic!("the transaction is not well bound, so no script runs: {error}");
    }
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

/// Assert that input `index` is rejected by its own script and that every other input passes.
pub fn assert_rejected_only_at(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    assert_rejected(tx, entries, index);
    for other in (0..entries.len()).filter(|other| *other != index) {
        if let Err(error) = tx.run(entries, other) {
            panic!("input {other} failed as well: {error}");
        }
    }
}

/// Assert that the engine refuses the transaction before any script runs, because an output is
/// bound to a covenant that no input of the transaction carries on. Every input fails then,
/// whatever its script.
pub fn assert_not_well_bound(tx: &Transaction, entries: &[UtxoEntry]) {
    assert!(well_bound(tx, entries).is_err(), "the transaction is well bound");
    for index in 0..entries.len() {
        assert!(
            matches!(tx.run(entries, index), Err(TxScriptError::CovenantsError(_))),
            "input {index}"
        );
    }
}

/// Assert that at least one input of the transaction is rejected by its own script, and return the
/// index of the first that is.
pub fn assert_refused(tx: &Transaction, entries: &[UtxoEntry]) -> usize {
    (0..entries.len())
        .find(|index| tx.run(entries, *index).is_err())
        .expect("every input unexpectedly passed")
}

// ---------------------------------------------------------------------------
// KCC-20. The token program is the reference implementation's: its source, compiled here and taken
// only because the result is the program it publishes, byte for byte.
// ---------------------------------------------------------------------------

/// The kit of a wallet that also knows the token program.
pub fn token_kit() -> Kit<'static> {
    scripts().kit_holding(&[], &[Token::reference()]).unwrap()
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
    key_transfer_with(kit, from, secret, to, tag, &[])
}

/// As [`key_transfer`], with ordinary outputs after the token outputs, paid by the same coin.
pub fn key_transfer_with(
    kit: &Kit<'_>,
    from: &TokenCoin,
    secret: &[u8; 32],
    to: &[TokenOutput],
    tag: u8,
    also: &[TransactionOutput],
) -> (Transaction, Vec<UtxoEntry>) {
    let created: u64 =
        to.iter().map(|output| output.value).chain(also.iter().map(|output| output.value)).sum();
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
    for output in also {
        context = context.output(output.script_public_key.clone(), None, output.value);
    }
    let mut tx = kit.build(&context).unwrap();
    let entries = vec![from.coin.utxo.clone(), funding.utxo];
    tx.commit_storage_mass(&entries).unwrap();
    (tx, entries)
}

/// Where a spend's token inputs sit, as `Spend` lays them out: after the coins. A token held at the
/// address points at the first coin.
pub fn token_layout(coins: usize) -> kcc20::Layout {
    kcc20::Layout { first_input: FIRST_FREE + coins, coin: (coins > 0).then_some(FIRST_FREE) }
}

/// A token input's witness, written with no help from the Argent runtime. It holds no secret: the
/// program, the new states and a path byte for the input that leads a transfer, and for a token
/// held at the address the index of an input locked to the address's script. Anyone can write it.
///
/// `outputs` is `Some` for the leader and `None` for an input that follows it, through the token's
/// `transfer_delegator` entry. `owner` is what shows that the owner agrees: nothing for a covenant
/// ID, an input index for a script hash.
pub fn token_witness(state: &TokenState, outputs: Option<&[TokenOutput]>, owner: &[u8]) -> Vec<u8> {
    let (entry, arguments) = match outputs {
        Some(outputs) => {
            let next: Vec<_> =
                outputs.iter().map(|output| output.state.artifact().unwrap()).collect();
            ("transfer", args![next, [&[Transfer::PATH_NORMAL], owner].concat()])
        }
        None => ("transfer_delegator", args![owner.to_vec()]),
    };
    let arguments: Vec<ArtifactValue> = arguments
        .into_iter()
        .map(|argument| match argument {
            ArgValue::Value(value) => value,
            ArgValue::Actor(_) => unreachable!("a token entry takes no actor"),
        })
        .collect();
    Token::reference()
        .artifact
        .entry_witness("KCC20", state.artifact().unwrap(), entry, &arguments)
        .unwrap()
}

/// The witness of every token input of `transfers`, as a spend with `coins` coins lays them out: a
/// token held at the address points at input 2, the first coin.
pub fn token_witnesses(transfers: &[Transfer], coins: usize) -> Vec<Vec<u8>> {
    let mut witnesses = Vec::new();
    for transfer in transfers {
        for (position, input) in transfer.inputs.iter().enumerate() {
            let owner: &[u8] = if input.state.owner_scheme == TokenState::OWNER_P2SH {
                assert!(coins > 0, "a token held at the address points at a coin there");
                &[FIRST_FREE as u8]
            } else {
                &[]
            };
            witnesses.push(token_witness(
                &input.state,
                (position == 0).then_some(&transfer.outputs[..]),
                owner,
            ));
        }
    }
    witnesses
}

/// `outputs` as token outputs of `token_id` that input `leader` admits.
pub fn token_outputs(
    kit: &Kit<'_>,
    outputs: &[TokenOutput],
    leader: usize,
    token_id: Hash,
) -> Vec<TransactionOutput> {
    let binding = Some(CovenantBinding::new(leader as u16, token_id));
    outputs
        .iter()
        .map(|output| {
            TransactionOutput::with_covenant(
                output.value,
                Token::reference().script(kit, &output.state).unwrap(),
                binding,
            )
        })
        .collect()
}
