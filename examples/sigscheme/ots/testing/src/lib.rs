//! kaa-examples-sigscheme-ots-testing: what the tests, the walkthrough and the benchmark of the
//! one-time-signature sigscheme share. No library depends on it: each crate lists it under its
//! dev-dependencies only.
//!
//! Every key, seed and UTXO here is a public test value. Never use one with real funds.

use std::sync::OnceLock;

use argent_runtime::{ArgValue, Artifact, ArtifactValue, args};
use kaa_core_account::{Account, AccountOperation, CallerRef};
use kaa_devkit_argent::{
    ArtifactExt, Controller, Kit, Result, Spend,
    kcc20::{Token, TokenOutput, TokenState, Transfer},
};
use kaa_devkit_wallet::{Coin, Live, P2sh, TransactionExt, Word};
use kaa_examples_sigscheme_ots_contract::{Ots, Signature};
use kaa_examples_sigscheme_ots_wallet::{Authorized, Journal, SigningKey};
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{CovenantBinding, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use kaspa_txscript_errors::TxScriptError;

/// A transaction made of one spend that a one-time-signature sigscheme signs.
pub type Plan = kaa_testing::Plan<Ots>;

/// The journal over a [`Plan`]: the plan's transaction as a context whose spend signs through the
/// journal.
pub trait JournalTestExt {
    /// [`Journal::sign`] for the plan's spend in the plan's transaction.
    fn sign_plan(
        &self,
        kit: &Kit<'_>,
        plan: &Plan,
    ) -> kaa_examples_sigscheme_ots_wallet::Result<Signature>;

    /// [`Journal::authorize`] for the plan's transaction.
    fn authorize_plan(
        &self,
        kit: &Kit<'_>,
        plan: &Plan,
    ) -> kaa_examples_sigscheme_ots_wallet::Result<Authorized>;
}

impl JournalTestExt for Journal {
    fn sign_plan(
        &self,
        kit: &Kit<'_>,
        plan: &Plan,
    ) -> kaa_examples_sigscheme_ots_wallet::Result<Signature> {
        self.sign(kit, &plan.spend, &plan.context(kit, |message| Ok(self.sign_request(message)?))?)
    }

    fn authorize_plan(
        &self,
        kit: &Kit<'_>,
        plan: &Plan,
    ) -> kaa_examples_sigscheme_ots_wallet::Result<Authorized> {
        self.authorize(kit, &plan.context(kit, |message| Ok(self.sign_request(message)?))?)
    }
}

/// The compiled app of the one-time-signature sigscheme, compiled once.
pub fn scripts() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| Ots::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// A kit over the one-time-signature sigscheme alone.
pub fn kit() -> Kit<'static> {
    Kit::new(&[scripts()]).unwrap()
}

/// A chain of one-time keys: the order a wallet signs in. `public_keys[i]` is the public key of
/// `keys[i]`, and it is live while that key is unused.
pub struct Chain {
    /// The seed of each key, in the order the keys sign.
    pub seeds: Vec<Word>,
    /// The public key of each key, in the same order.
    pub public_keys: Vec<Word>,
}

impl Chain {
    /// A chain of `length` keys whose seeds are `tag` and the bytes after it, each 32 times.
    pub fn new(tag: u8, length: u8) -> Self {
        let seeds: Vec<Word> = (0..length).map(|i| [tag.wrapping_add(i); 32]).collect();
        let public_keys =
            seeds.iter().map(|seed| SigningKey::from_seed(*seed).public_key()).collect();
        Self { seeds, public_keys }
    }

    /// The public key of the key that signs first.
    pub fn head(&self) -> Word {
        self.public_keys[0]
    }

    /// Key `index`, made again from its seed.
    pub fn key(&self, index: usize) -> SigningKey {
        SigningKey::from_seed(self.seeds[index])
    }

    /// The public key a spend with key `index` leaves the controller holding. The last key has
    /// none: its spend installs the head of another chain.
    pub fn after(&self, index: usize) -> Word {
        self.public_keys[index + 1]
    }
}

/// Fund a one-time-signature sigscheme holding `public_key` and return it verified.
pub fn open_ots(kit: &Kit<'_>, tag: u8, public_key: Word) -> Live<Ots> {
    kit.open(tag, 1, Ots { public_key })
}

/// Open an account that names a one-time-signature sigscheme holding `public_key`, and return both
/// verified.
pub fn open_account(kit: &Kit<'_>, tag: u8, public_key: Word) -> (Live<Account>, Live<Ots>) {
    let signer = open_ots(kit, tag, public_key);
    (kit.open_account(tag, signer.id), signer)
}

/// A spend of `account`, which names `signer`, that leaves the account as it is.
pub fn spend(
    account: &Live<Account>,
    signer: &Live<Ots>,
    next_public_key: Word,
    coins: Vec<Coin>,
    outputs: Vec<TransactionOutput>,
) -> Plan {
    Plan::new(Spend::new(account, signer, Ots { public_key: next_public_key }).coins(coins))
        .outputs(outputs)
}

/// Sign a spend with a raw one-time key. No journal: tests only.
pub fn signature(kit: &Kit<'_>, spend: &Plan, key: SigningKey) -> Signature {
    key.sign(&spend.message(kit).unwrap().sighash)
}

/// Sign and assemble a spend with a raw one-time key.
pub fn signed(kit: &Kit<'_>, spend: &Plan, key: SigningKey) -> Transaction {
    spend.assemble(kit, &signature(kit, spend, key)).unwrap()
}

/// A spend with the account and the controller it names as inputs 0 and 1, described piece by
/// piece, so that a test can change one piece.
#[derive(Clone)]
pub struct Raw {
    /// The account, at input 0.
    pub account: Live<Account>,
    /// What the account's witness says. The honest spend keeps the account.
    pub operation: AccountOperation,
    /// The controller the account names, at input 1.
    pub signer: Live<Ots>,
    /// The next public key, as the witness names it: what the successor holds.
    pub next_public_key: Word,
    /// Inputs 2.. and their witnesses.
    pub extras: Vec<Extra>,
    /// Every output, the two successors included.
    pub outputs: Vec<TransactionOutput>,
    /// The lock time of the transaction.
    pub lock_time: u64,
    /// The payload of the transaction.
    pub payload: Vec<u8>,
}

impl Raw {
    /// The honest layout: the two successors, then `outputs`, then the token outputs. The coins,
    /// then the token inputs.
    pub fn honest(kit: &Kit<'_>, plan: &Plan) -> Self {
        let account = plan.account.id;
        let mut outputs = vec![
            TransactionOutput::with_covenant(
                plan.account.coin.utxo.amount,
                plan.next_account().unwrap().unwrap().script_public_key(),
                Some(CovenantBinding::new(AT_ACCOUNT as u16, account)),
            ),
            TransactionOutput::with_covenant(
                plan.signer.coin.utxo.amount,
                plan.next_state.script_public_key(kit).unwrap(),
                Some(CovenantBinding::new(AT_OTS as u16, plan.signer.id)),
            ),
        ];
        // The outputs of the spend's own choosing, then the token outputs.
        let tokens = tokens_created(kit, &plan.transfers, FIRST_FREE + plan.coins.len()).unwrap();
        outputs.extend(plan.outputs.iter().chain(&tokens).cloned());
        // The coins, then the token inputs.
        let mut extras: Vec<Extra> =
            plan.coins.iter().map(|coin| Extra::address(account, coin.clone())).collect();
        let witnesses = token_witnesses(&plan.transfers, plan.coins.len());
        extras.extend(
            token_coins(&plan.transfers)
                .zip(witnesses)
                .map(|(coin, signature_script)| Extra { coin: coin.clone(), signature_script }),
        );
        Self {
            account: plan.account.clone(),
            operation: plan.account_operation,
            signer: plan.signer.clone(),
            next_public_key: plan.next_state.public_key,
            extras,
            outputs,
            lock_time: plan.lock_time,
            payload: vec![],
        }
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

    /// The reference to the account, which the controller's witness starts with: the account stands
    /// at input 0, and is changed if it names another controller next, or none.
    pub fn caller_ref(&self) -> CallerRef {
        caller_at(AT_ACCOUNT, self.account.state.is_changed_by(self.operation))
    }

    /// The engine's signing hash of the controller's input: the `m` an owner signs for exactly this
    /// layout.
    pub fn sighash(&self) -> Word {
        self.unsigned().signing_hash(&self.entries(), AT_OTS).unwrap()
    }

    /// Build the transaction with `signature` in the controller's witness, whatever it was made
    /// for: everything in the witness but the one-time signature fits the layout.
    pub fn build(&self, kit: &Kit<'_>, signature: &Signature) -> Transaction {
        let mut inputs = vec![
            Extra {
                coin: self.account.coin.clone(),
                signature_script: self.account.state.signature_script(self.operation).to_vec(),
            },
            Extra {
                coin: self.signer.coin.clone(),
                signature_script: signature_script(
                    kit,
                    &self.signer.state,
                    &self.caller_ref(),
                    self.next_public_key,
                    signature,
                )
                .unwrap(),
            },
        ];
        inputs.extend(self.extras.iter().cloned());
        raw_with(&inputs, &self.outputs, &self.payload, self.lock_time).0
    }

    /// Sign exactly this layout with `key`, as a careless or coerced owner might, and build it.
    pub fn owner_signed(&self, kit: &Kit<'_>, key: SigningKey) -> Transaction {
        self.build(kit, &key.sign(&self.sighash()))
    }

    fn coins(&self) -> impl Iterator<Item = &Coin> {
        [&self.account.coin, &self.signer.coin]
            .into_iter()
            .chain(self.extras.iter().map(|extra| &extra.coin))
    }
}

/// The signature script that spends a sigscheme holding `state` through `authorize` with
/// `signature`, beside the caller that `caller_ref` names, and leaves it holding the public key
/// `next_public_key`.
pub fn signature_script(
    kit: &Kit<'_>,
    state: &Ots,
    caller_ref: &CallerRef,
    next_public_key: Word,
    signature: &Signature,
) -> Result<Vec<u8>> {
    let args =
        [ArtifactValue::Bytes(next_public_key.to_vec()), ArtifactValue::Bytes(signature.bytes())];
    state.signature_script(kit, "authorize", caller_ref, &args)
}

/// The engine's signing hash of input `index`: the `m` a controller spent there signs.
pub fn sighash(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Word {
    tx.signing_hash(entries, index).unwrap()
}

/// Put into input `at` of `tx` the witness of the controller `signer` with `signature` and
/// `next_public_key` for its successor. It starts with the reference to the account at input
/// `account`, only spent.
pub fn put_witness(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    at: usize,
    account: usize,
    signer: &Ots,
    next_public_key: Word,
    signature: &Signature,
) {
    let caller_ref = CallerRef::new(account as u16, false).unwrap();
    put_witness_asked(kit, tx, at, signer, next_public_key, signature, &caller_ref);
}

/// [`put_witness`] with a witness that starts with `caller_ref`.
pub fn put_witness_asked(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    at: usize,
    signer: &Ots,
    next_public_key: Word,
    signature: &Signature,
    caller_ref: &CallerRef,
) {
    tx.inputs[at].signature_script =
        signature_script(kit, signer, caller_ref, next_public_key, signature).unwrap();
    tx.finalize();
}

/// Assert that input `index` is rejected by its own script and that every other input passes.
pub fn assert_rejected_only_at(tx: &Transaction, entries: &[UtxoEntry], index: usize) {
    tx.assert_rejected(entries, index);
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
    assert!(tx.well_bound(entries).is_err(), "the transaction is well bound");
    for index in 0..entries.len() {
        assert!(
            matches!(tx.run(entries, index), Err(TxScriptError::CovenantsError(_))),
            "input {index}"
        );
    }
}

// ---------------------------------------------------------------------------
// KCC-20. The token program is the reference implementation's: its source, compiled here and taken
// only because the result is the program it publishes, byte for byte.
// ---------------------------------------------------------------------------

/// The kit of a wallet that also knows the token program.
pub fn token_kit() -> Kit<'static> {
    Kit::holding(&[scripts()], &[Token::reference()]).unwrap()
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
                outputs.iter().map(|output| output.state.values().unwrap()).collect();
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
        .entry_signature_script("KCC20", state.values().unwrap(), entry, &arguments)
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
                Token::reference().script_public_key(kit, &output.state).unwrap(),
                binding,
            )
        })
        .collect()
}

/// Where the account stands in a spend of an account that names the controller directly, as an
/// input and as an output.
pub const AT_ACCOUNT: usize = 0;
/// Where the controller stands in such a spend, as an input and as an output.
pub const AT_OTS: usize = 1;
/// The first input and the first output after those two.
pub const FIRST_FREE: usize = 2;
