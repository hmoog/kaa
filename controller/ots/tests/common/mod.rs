//! Shared fixtures. Every key, seed and UTXO here is a public test value.
#![allow(dead_code)]

use std::{collections::BTreeMap, sync::OnceLock};

use argent_runtime::{ArgValue, ArtifactValue, EntryCall, InputSigScript, TxContext, args, state};
use kaa_account::{
    Framework,
    genesis::verify_account_genesis,
    vm::{Budget, commit_storage_mass, execute_input},
};
use kaa_controller_ots::{
    Account, AccountState, Bounds, Coin, Effects, OtsController, OtsKit, OtsState, Output, Scripts, Signature, SigningKey, Spend,
    SpentInput, Word,
    kcc20::{self, Token, TokenCoin, TokenOutput, TokenState, Transfer},
    link,
    message::versioned_script,
    verify_ots_controller_genesis,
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
use kaspa_txscript::{covenants::CovenantsContext, pay_to_address_script};
use kaspa_txscript_errors::{CovenantsError, TxScriptError};

pub const KAS: u64 = 100_000_000;
/// Where each stands in a spend of an account that names the controller
/// directly, as an input and as an output.
pub const AT_ACCOUNT: usize = 0;
pub const AT_OTS_CONTROLLER: usize = 1;
/// The first input and the first output after those two.
pub const FIRST_FREE: usize = 2;
/// What the account and its controller hold. Storage mass penalizes small
/// outputs, and a spend recreates both.
pub const RESERVE: u64 = 2 * KAS;
pub const FEE: u64 = 5_000_000;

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

pub fn kit() -> OtsKit<'static> {
    scripts().kit(framework(), &[]).unwrap()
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

/// A chain of one-time keys. `guards[i]` is live while `keys[i]` is unused,
/// and the last key is terminal: its guard commits to a zero predecessor.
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
            previous = link(previous, SigningKey::from_seed(*seed).public_key());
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

    /// The guard a spend with key `index` falls back to. The last key has
    /// none: its spend installs the head of another chain.
    pub fn after(&self, index: usize) -> Word {
        self.guards[index + 1]
    }
}

/// Fund a one-time-signature controller holding `guard` and return it
/// verified.
pub fn open_ots_controller(kit: &OtsKit<'_>, tag: u8, guard: Word) -> OtsController {
    let state = OtsState { guard };
    let tx = kit.ots_controller_genesis(&funding(tag, 1, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    verify_ots_controller_genesis(&tx, kit, &state).unwrap()
}

/// Fund an account that names `controller`, already open, and return it
/// verified.
pub fn open_account_naming(kit: &OtsKit<'_>, tag: u8, controller: Hash) -> Account {
    let state = AccountState::naming(controller);
    let tx = kit.account_genesis(&funding(tag, 3, RESERVE + FEE), ordinary_unlock(), &state, RESERVE, &[]).unwrap();
    verify_account_genesis(&tx, kit, controller).unwrap()
}

/// Open an account that names a one-time-signature controller holding
/// `guard`, and return both verified.
pub fn open_account(kit: &OtsKit<'_>, tag: u8, guard: Word) -> (Account, OtsController) {
    let signer = open_ots_controller(kit, tag, guard);
    (open_account_naming(kit, tag, signer.id), signer)
}

/// Pay `value` to the account's receive script from an ordinary wallet and
/// return the transaction and what it spent.
pub fn deposit_tx(kit: &OtsKit<'_>, account_id: Hash, tag: u8, value: u64) -> (Transaction, UtxoEntry) {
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
pub fn deposit(kit: &OtsKit<'_>, account_id: Hash, tag: u8, value: u64) -> Coin {
    Coin::from_output(&deposit_tx(kit, account_id, tag, value).0, 0).unwrap()
}

pub fn pay(value: u64) -> Output {
    Output::unbound(value, ordinary_script())
}

/// `value` back at the account's receive address.
pub fn change(kit: &OtsKit<'_>, account_id: Hash, value: u64) -> Output {
    Output::unbound(value, kit.asset_script(account_id).unwrap())
}

/// A spend of `account`, which names `signer`, that leaves the account as
/// it is.
pub fn spend(account: &Account, signer: &OtsController, previous: Word, assets: Vec<Coin>, outputs: Vec<Output>) -> Spend {
    Spend {
        account: account.clone(),
        path: vec![],
        repair: false,
        signer: signer.clone(),
        next_controller: None,
        previous,
        assets,
        outputs,
        transfers: vec![],
        lock_time: 0,
    }
}

/// Sign a spend with a raw one-time key. No journal: tests only.
pub fn signature(kit: &OtsKit<'_>, spend: &Spend, key: SigningKey) -> Signature {
    key.sign_v2(&spend.message(kit).unwrap().bytes().unwrap())
}

/// Sign and assemble a spend with a raw one-time key.
pub fn signed(kit: &OtsKit<'_>, spend: &Spend, key: SigningKey) -> Transaction {
    spend.assemble(kit, &signature(kit, spend, key)).unwrap()
}

/// An input and the signature script that spends it.
#[derive(Clone)]
pub struct Extra {
    pub coin: Coin,
    pub unlock: Vec<u8>,
}

impl Extra {
    pub fn asset(kit: &OtsKit<'_>, account_id: Hash, coin: Coin) -> Self {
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
pub fn raw(inputs: &[Extra], outputs: &[TransactionOutput], payload: &[u8], lock_time: u64) -> (Transaction, Vec<UtxoEntry>) {
    let entries: Vec<UtxoEntry> = inputs.iter().map(|input| input.coin.utxo.clone()).collect();
    let spent = inputs
        .iter()
        .map(|input| TransactionInput::new_with_compute_budget(input.coin.outpoint, input.unlock.clone(), 0, 0))
        .collect();
    let mut tx = Transaction::new(TX_VERSION_TOCCATA, spent, outputs.to_vec(), lock_time, SUBNETWORK_ID_NATIVE, 0, payload.to_vec());
    for (index, entry) in entries.iter().enumerate() {
        if entry.script_public_key == ordinary_script() && tx.inputs[index].signature_script.is_empty() {
            sign_ordinary(&mut tx, &entries, index);
        }
    }
    (tx, entries)
}

/// Which optional fields a signed message covers. The real contract covers
/// all of them. `tests/necessity.rs` compiles variants that drop one, and
/// signs in the matching format.
#[derive(Clone, Copy)]
pub struct Format {
    pub lock_time: bool,
    pub sequence: bool,
    pub input_value: bool,
    /// Whether an output is signed with the covenant ID it carries.
    pub binding: bool,
}

impl Default for Format {
    fn default() -> Self {
        Self { lock_time: true, sequence: true, input_value: true, binding: true }
    }
}

/// A spend with the account and the controller it names as inputs 0 and
/// 1, described piece by piece, so that a test can change one piece.
#[derive(Clone)]
pub struct Raw {
    pub account: Account,
    /// The controller the account's witness names for its successor. The
    /// honest spend names the one the account holds.
    pub next_controller: Word,
    pub signer: OtsController,
    /// The `previous` word of the witness: the guard the successor holds.
    pub previous: Word,
    /// Inputs 2.. and their witnesses.
    pub extras: Vec<Extra>,
    /// Every output, the two successors included.
    pub outputs: Vec<TransactionOutput>,
    pub lock_time: u64,
    pub payload: Vec<u8>,
    pub format: Format,
}

impl Raw {
    /// The honest layout: the two successors, then `outputs`, then the
    /// token outputs. The assets, then the token inputs.
    pub fn honest(kit: &OtsKit<'_>, plan: &Spend) -> Self {
        let account = plan.account.id;
        let mut outputs = vec![
            TransactionOutput::with_covenant(
                plan.account.coin.utxo.amount,
                kit.account_script(&plan.account_next().unwrap()).unwrap(),
                Some(CovenantBinding::new(AT_ACCOUNT as u16, account)),
            ),
            TransactionOutput::with_covenant(
                plan.signer.coin.utxo.amount,
                kit.ots_controller_script(&plan.signer_next()).unwrap(),
                Some(CovenantBinding::new(AT_OTS_CONTROLLER as u16, plan.signer.id)),
            ),
        ];
        // The outputs of the spend's own choosing, then the token outputs.
        let tokens = kcc20::created(kit, &plan.transfers, token_layout(plan.assets.len())).unwrap();
        outputs.extend(
            plan.outputs
                .iter()
                .chain(&tokens)
                .map(|output| TransactionOutput::with_covenant(output.value, output.script.clone(), output.covenant)),
        );
        // The assets, then the token inputs.
        let mut extras: Vec<Extra> = plan.assets.iter().map(|coin| Extra::asset(kit, account, coin.clone())).collect();
        let witnesses = token_witnesses(&plan.transfers, plan.assets.len());
        extras.extend(kcc20::coins(&plan.transfers).zip(witnesses).map(|(coin, unlock)| Extra { coin: coin.clone(), unlock }));
        Self {
            account: plan.account.clone(),
            next_controller: plan.account_next().unwrap().controller,
            signer: plan.signer.clone(),
            previous: plan.previous,
            extras,
            outputs,
            lock_time: plan.lock_time,
            payload: vec![],
            format: Format::default(),
        }
    }

    fn coins(&self) -> impl Iterator<Item = &Coin> {
        [&self.account.coin, &self.signer.coin].into_iter().chain(self.extras.iter().map(|extra| &extra.coin))
    }

    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.coins().map(|coin| coin.utxo.clone()).collect()
    }

    /// The effects the controller's script will compute for this
    /// layout. No validity checks: tests sign shapes an honest wallet
    /// would refuse.
    pub fn effects(&self) -> Effects {
        Effects {
            lock_time: self.lock_time,
            inputs: self.coins().map(|coin| SpentInput { outpoint: coin.outpoint, value: coin.utxo.amount, sequence: 0 }).collect(),
            outputs: self
                .outputs
                .iter()
                .map(|output| Output { value: output.value, script: output.script_public_key.clone(), covenant: output.covenant })
                .collect(),
        }
    }

    /// The effects commitment in this layout's format, assembled without
    /// the wallet-side sanity checks.
    pub fn commitment(&self) -> Word {
        let effects = self.effects();
        let mut spent = b"KOA1/in".to_vec();
        for input in &effects.inputs {
            spent.extend_from_slice(&input.outpoint.transaction_id.as_bytes());
            spent.extend_from_slice(&u64::from(input.outpoint.index).to_le_bytes());
            if self.format.input_value {
                spent.extend_from_slice(&input.value.to_le_bytes());
            }
            if self.format.sequence {
                spent.extend_from_slice(&input.sequence.to_le_bytes());
            }
        }
        if self.format.input_value && self.format.sequence {
            assert_eq!(spent, effects.inputs_preimage());
        }
        let mut created = b"KOA1/out".to_vec();
        for output in &effects.outputs {
            let script = versioned_script(&output.script);
            created.extend_from_slice(&output.value.to_le_bytes());
            if self.format.binding {
                created.extend_from_slice(&output.covenant_id().as_bytes());
            }
            created.extend_from_slice(&(script.len() as u64).to_le_bytes());
            created.extend_from_slice(&script);
        }
        if self.format.binding {
            assert_eq!(created, effects.outputs_preimage());
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"KOA1/fx");
        if self.format.lock_time {
            hasher.update(&effects.lock_time.to_le_bytes());
        }
        hasher.update(blake3::hash(&spent).as_bytes());
        hasher.update(blake3::hash(&created).as_bytes());
        *hasher.finalize().as_bytes()
    }

    /// The message bytes, assembled without the wallet-side sanity checks.
    pub fn message(&self) -> Vec<u8> {
        let mut bytes = b"KOA1/spend".to_vec();
        bytes.extend_from_slice(&self.signer.id.as_bytes());
        bytes.extend_from_slice(&self.account.id.as_bytes());
        bytes.extend_from_slice(&self.signer.state.guard);
        bytes.extend_from_slice(&self.previous);
        bytes.extend_from_slice(&self.commitment());
        bytes
    }

    /// Build the transaction with `signature` in the controller's
    /// witness.
    pub fn build(&self, kit: &OtsKit<'_>, signature: &Signature) -> Transaction {
        let mut inputs = vec![
            Extra { coin: self.account.coin.clone(), unlock: kit.account_unlock(&self.account.state, self.next_controller).unwrap() },
            Extra {
                coin: self.signer.coin.clone(),
                unlock: kit.ots_controller_unlock(&self.signer.state, self.previous, signature).unwrap(),
            },
        ];
        inputs.extend(self.extras.iter().cloned());
        raw(&inputs, &self.outputs, &self.payload, self.lock_time).0
    }

    /// Sign exactly this layout with `key`, as a careless or coerced owner
    /// might, and build it.
    pub fn owner_signed(&self, kit: &OtsKit<'_>, key: SigningKey) -> Transaction {
        self.build(kit, &key.sign_v2(&self.message()))
    }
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

/// Whether the covenant bindings of the transaction are well formed:
/// every bound output continues the covenant of the input that admits it,
/// or starts one. A transaction that is not well bound runs no script at
/// all, so its failure says nothing about any script.
pub fn well_bound(tx: &Transaction, entries: &[UtxoEntry]) -> Result<(), String> {
    CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec())).map(|_| ()).map_err(|error| error.to_string())
}

/// Assert that input `index` is rejected by its own script: a failed
/// `require`, or a read of an input or an output the transaction does
/// not have. The transaction has to be well bound, so that a script ran.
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

/// Assert that the engine refuses the transaction before any script
/// runs, because an output is bound to a covenant that no input of the
/// transaction carries on. Every input fails then, whatever its script.
pub fn assert_not_well_bound(tx: &Transaction, entries: &[UtxoEntry]) {
    assert!(well_bound(tx, entries).is_err(), "the transaction is well bound");
    for index in 0..entries.len() {
        assert!(matches!(run(tx, entries, index), Err(TxScriptError::CovenantsError(_))), "input {index}");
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

/// Assert that at least one input of the transaction is rejected by its
/// own script, and return the index of the first that is.
pub fn assert_refused(tx: &Transaction, entries: &[UtxoEntry]) -> usize {
    (0..entries.len()).find(|index| run(tx, entries, *index).is_err()).expect("every input unexpectedly passed")
}

/// The shipped loop bounds.
pub fn bounds() -> Bounds {
    Bounds::SHIPPED
}

// ---------------------------------------------------------------------------
// KCC-20. The token program is the reference implementation's: its source,
// compiled here and taken only because the result is the program it
// publishes, byte for byte.
// ---------------------------------------------------------------------------

/// The checkout of the KCC-20 reference implementation.
pub fn reference() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/kcc20-reference")
}

/// The reference token's KCC-20 configuration file.
pub fn token_configuration() -> std::path::PathBuf {
    reference().join("fixtures/public-mint/kcc20.json")
}

/// The reference token, recompiled from its source into `out` and checked
/// against the program it publishes.
pub fn rebuild_token(out: &std::path::Path) -> Token {
    Token::rebuild(&token_configuration(), &reference().join("contracts/public_mint.ag"), out).unwrap()
}

pub fn token() -> &'static Token {
    static BUILT: OnceLock<Token> = OnceLock::new();
    BUILT.get_or_init(|| rebuild_token(tempfile::tempdir().unwrap().path()))
}

/// The kit of a wallet that also knows the token program.
pub fn token_kit() -> OtsKit<'static> {
    scripts().kit_holding(framework(), &[], &[token()]).unwrap()
}

/// Sompi a fixture token output carries.
pub const TOKEN_SOMPI: u64 = KAS;
/// The extension commitment of the fixture token.
pub const EXTENSION: Word = [0; 32];
/// The most tokens the fixture minter issues at once.
pub const MINT_LIMIT: u64 = 1_000_000;

/// The x-only public key of a test secret.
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

/// A token output holding `state` with the fixture's sompi.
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
    pub fn launch(kit: &OtsKit<'_>, tag: u8) -> Self {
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
    pub fn mint(&mut self, kit: &OtsKit<'_>, tag: u8, state: TokenState) -> TokenCoin {
        let (tx, _) = self.mint_tx(kit, tag, state);
        TokenCoin { coin: Coin::from_output(&tx, 1).unwrap(), state }
    }

    /// The minting transaction and its spent entries. The new token output
    /// is output 1.
    pub fn mint_tx(&mut self, kit: &OtsKit<'_>, tag: u8, state: TokenState) -> (Transaction, Vec<UtxoEntry>) {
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
pub fn key_transfer(
    kit: &OtsKit<'_>,
    from: &TokenCoin,
    secret: &[u8; 32],
    to: &[TokenOutput],
    tag: u8,
) -> (Transaction, Vec<UtxoEntry>) {
    key_transfer_with(kit, from, secret, to, tag, &[])
}

/// As [`key_transfer`], with ordinary outputs after the token outputs,
/// paid by the same coin.
pub fn key_transfer_with(
    kit: &OtsKit<'_>,
    from: &TokenCoin,
    secret: &[u8; 32],
    to: &[TokenOutput],
    tag: u8,
    also: &[Output],
) -> (Transaction, Vec<UtxoEntry>) {
    let created: u64 = to.iter().map(|output| output.value).chain(also.iter().map(|output| output.value)).sum();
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
    for output in also {
        context = context.output(output.script.clone(), None, output.value);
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

/// Where a spend's token inputs sit, as `Spend` lays them out: after the
/// assets. A token held at the address points at the first asset.
pub fn token_layout(assets: usize) -> kcc20::Layout {
    kcc20::Layout { first_input: FIRST_FREE + assets, asset: (assets > 0).then_some(FIRST_FREE) }
}

/// A token input's witness, written with no help from the Argent runtime.
/// It holds no secret: the program, the new states and a path byte for the
/// input that leads a transfer, and for a token held at the address the
/// index of an input locked to the address's script. Anyone can write it.
///
/// `outputs` is `Some` for the leader and `None` for an input that
/// follows it, through the token's `transfer_delegator` entry. `owner` is
/// what shows that the owner agrees: nothing for a covenant ID, an input
/// index for a script hash.
pub fn token_witness(state: &TokenState, outputs: Option<&[TokenOutput]>, owner: &[u8]) -> Vec<u8> {
    let (entry, arguments) = match outputs {
        Some(outputs) => {
            let next: Vec<_> = outputs.iter().map(|output| output.state.artifact().unwrap()).collect();
            ("transfer", args![next, [&[kcc20::PATH_NORMAL], owner].concat()])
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
    kaa_account::framework::entry_witness(&token().artifact, "KCC20", state.artifact().unwrap(), entry, &arguments).unwrap()
}

/// The witness of every token input of `transfers`, as a spend with
/// `assets` assets lays them out: a token held at the address points at
/// input 2, the first asset.
pub fn token_witnesses(transfers: &[Transfer], assets: usize) -> Vec<Vec<u8>> {
    let mut witnesses = Vec::new();
    for transfer in transfers {
        for (position, input) in transfer.inputs.iter().enumerate() {
            let owner: &[u8] = if input.state.owner_scheme == kcc20::OWNER_P2SH {
                assert!(assets > 0, "a token held at the address points at an asset");
                &[FIRST_FREE as u8]
            } else {
                &[]
            };
            witnesses.push(token_witness(&input.state, (position == 0).then_some(&transfer.outputs[..]), owner));
        }
    }
    witnesses
}

/// `outputs` as token outputs of `token_id` that input `leader` admits.
pub fn token_outputs(kit: &OtsKit<'_>, outputs: &[TokenOutput], leader: usize, token_id: Hash) -> Vec<TransactionOutput> {
    let binding = Some(CovenantBinding::new(leader as u16, token_id));
    outputs
        .iter()
        .map(|output| TransactionOutput::with_covenant(output.value, token().script(kit, &output.state).unwrap(), binding))
        .collect()
}
