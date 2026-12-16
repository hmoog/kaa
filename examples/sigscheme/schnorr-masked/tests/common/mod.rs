//! Shared fixtures. Every key, seed and UTXO here is a public test value.
//!
//! Secret keys are 32 copies of one byte, so a test names a key by that byte. Nothing is submitted
//! anywhere. Every input runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.
#![allow(dead_code)]

use std::sync::OnceLock;

use argent_runtime::InputSigScript;
use kaa_core_account::{Account, Request};
/// What the devkit adds to an account: its opening, its place in a transaction, and the spend
/// builder.
pub use kaa_devkit_argent::AccountCoinExt;
use kaa_devkit_argent::{Compiled, Controller, Kit};
use kaa_devkit_wallet::{AccountCoin, Coin, P2sh, Result, TransactionExt, Word};
use kaa_examples_sigscheme_schnorr_masked::{
    MaskedSignature, SchnorrMasked, SchnorrMaskedState, Spend,
};
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{ScriptPublicKey, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{opcodes::codes::OpCheckSig, script_builder::ScriptBuilder};

/// Where each stands in a spend of an account that names the controller directly, as an input and
/// as an output. The account's script fixes both.
pub const AT_ACCOUNT: usize = 0;
pub const AT_CONTROLLER: usize = 1;
/// The first input and the first output after those two.
pub const FIRST_FREE: usize = 2;

/// A transaction made of one spend that a masked Schnorr sigscheme signs.
pub type Plan = kaa_testing::Plan<SchnorrMasked>;

/// Signing a [`Plan`] with a key the test holds.
pub trait PlanExt {
    /// The plan's message signed by the secret key `secret`, after every check. Whether it is the
    /// key the controller holds the commitment to is for the script to say.
    fn sign(&self, kit: &Kit<'_>, secret: &Word) -> Result<MaskedSignature>;
}

impl PlanExt for Plan {
    fn sign(&self, kit: &Kit<'_>, secret: &Word) -> Result<MaskedSignature> {
        SchnorrMasked::sign(secret, &self.message(kit)?)
    }
}

// ---------------------------------------------------------------------------
// Compiled
// ---------------------------------------------------------------------------

pub fn scripts() -> &'static Compiled {
    static BUILT: OnceLock<Compiled> = OnceLock::new();
    BUILT.get_or_init(|| {
        SchnorrMasked::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap()
    })
}

pub fn kit() -> Kit<'static> {
    scripts().kit(&[]).unwrap()
}

/// As [`kit`], over other scripts than the shipped ones: a copy with a rule removed.
pub fn kit_of(scripts: &'static Compiled) -> Kit<'static> {
    scripts.kit(&[]).unwrap()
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
        MaskedSignature::public_key(&self.secret()).unwrap()
    }

    /// What a controller holds for this key.
    pub fn commitment(self) -> Word {
        SchnorrMaskedState::commitment(&self.public())
    }

    pub fn state(self) -> SchnorrMaskedState {
        SchnorrMaskedState { commitment: self.commitment() }
    }

    /// A BIP-340 signature of any 32 bytes `m`, deterministic, made as the library makes one but
    /// without a spend and its checks: for tests that show what the script does with a signature
    /// over something else.
    pub fn sign(self, m: &Word) -> [u8; 64] {
        let keypair =
            secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, &self.secret()).unwrap();
        secp256k1::SECP256K1
            .sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), &keypair)
            .serialize()
    }

    /// What a witness carries: the public key and [`Key::sign`] of `m`.
    pub fn signed(self, m: &Word) -> MaskedSignature {
        MaskedSignature { key: self.public(), signature: self.sign(m) }
    }
}

// ---------------------------------------------------------------------------
// Ordinary coins
// ---------------------------------------------------------------------------

/// The x coordinate of the secp256k1 generator. Its secret key is 1, so anybody signs for it.
const GENERATOR: [u8; 32] = [
    0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b, 0x07,
    0x02, 0x9b, 0xfc, 0xdb, 0x2d, 0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8, 0x17, 0x98,
];

/// The script that pays to the Schnorr key `key`: the key, then a signature check.
pub fn pay_to_key(key: &Word) -> ScriptPublicKey {
    ScriptPublicKey::from_vec(
        0,
        ScriptBuilder::new().add_data(key).unwrap().add_op(OpCheckSig).unwrap().drain(),
    )
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// The transaction that opens a controller holding `state`, funded by output 1 of the pretended
/// transaction `tag`.
pub fn controller_opening(kit: &Kit<'_>, tag: u8, state: &SchnorrMaskedState) -> Transaction {
    SchnorrMasked::genesis(
        kit,
        &Coin::funding(tag, 1, RESERVE + FEE),
        InputSigScript::ordinary(),
        state,
        RESERVE,
        &[],
    )
    .unwrap()
}

/// Fund a controller that holds the commitment to `key` and return it verified.
pub fn open_controller(kit: &Kit<'_>, tag: u8, key: Key) -> SchnorrMasked {
    let state = key.state();
    SchnorrMasked::verify_genesis(&controller_opening(kit, tag, &state), kit, &state).unwrap()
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

/// `value` to the payee of the tests.
pub fn pay(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::ordinary())
}

// ---------------------------------------------------------------------------
// Spends through the library
// ---------------------------------------------------------------------------

/// A spend of `account` signed by `signer`, which the account names directly. The account comes
/// back as it is.
pub fn plan(
    account: &AccountCoin,
    signer: &SchnorrMasked,
    next: Key,
    coins: Vec<Coin>,
    outputs: Vec<TransactionOutput>,
) -> Plan {
    Plan::new(
        Spend::new(
            account.clone(),
            signer.clone(),
            SchnorrMaskedState { commitment: next.commitment() },
        )
        .coins(coins),
    )
    .outputs(outputs)
}

/// `plan` signed by `key` and assembled by the library, which runs every input as it builds.
pub fn signed(kit: &Kit<'_>, plan: &Plan, key: Key) -> Transaction {
    plan.assemble_with(kit, |m| SchnorrMasked::sign(&key.secret(), m)).unwrap()
}

/// One account that names one controller, with one coin of 10 KAS: the layout of the library today.
pub struct Scene {
    pub kit: Kit<'static>,
    /// The key the controller holds the commitment to.
    pub key: Key,
    /// The key the spend of [`Scene::payment`] installs.
    pub next: Key,
    pub signer: SchnorrMasked,
    pub account: AccountCoin,
    pub coin: Coin,
}

/// The scene with the shipped script and the keys `0x11` and `0x12`.
pub fn scene() -> Scene {
    scene_with(kit(), 0x40)
}

/// The scene with the script of `kit`, its outputs funded from tags starting at `tag`. A copy of
/// the script is another script, so a scene of a copy shares no output with any other.
pub fn scene_with(kit: Kit<'static>, tag: u8) -> Scene {
    let (key, next) = (Key(0x11), Key(0x12));
    let signer = open_controller(&kit, tag, key);
    let account = open_account_naming(&kit, tag + 1, signer.id);
    let coin = kit.deposit(account.id, tag + 2, 10 * KAS);
    Scene { kit, key, next, signer, account, coin }
}

impl Scene {
    /// A payment of 6 KAS from the coin, with the rest less the fee back at the account's address.
    /// The account is input 0, the controller input 1 and the coin input 2. The outputs are the two
    /// successors, the payee and the change.
    pub fn payment(&self) -> Plan {
        plan(
            &self.account,
            &self.signer,
            self.next,
            vec![self.coin.clone()],
            vec![pay(6 * KAS), self.kit.change(self.account.id, 4 * KAS - FEE)],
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
    pub fn account(account: &AccountCoin, next_controller: Hash) -> Self {
        let mut updated = account.account;
        Self {
            unlock: updated.update_controller(next_controller).to_vec(),
            coin: account.coin.clone(),
        }
    }

    pub fn address(kit: &Kit<'_>, account_id: Hash, coin: Coin) -> Self {
        Self {
            unlock: kit.framework.address(account_id).unwrap().signature_script().to_vec(),
            coin,
        }
    }

    /// A coin with no witness yet: a controller whose witness is written once the transaction
    /// stands, or an ordinary coin, which [`raw`] signs.
    pub fn unsigned(coin: Coin) -> Self {
        Self { coin, unlock: vec![] }
    }
}

/// The successor of `controller` holding `state`, admitted by input `input`.
pub fn controller_output(
    kit: &Kit<'_>,
    controller: &SchnorrMasked,
    state: &SchnorrMaskedState,
    input: usize,
) -> TransactionOutput {
    controller.coin.back(SchnorrMasked::script(kit, state).unwrap(), controller.id, input)
}

/// The account's successor holding `state`, admitted by input 0.
pub fn account_output(account: &AccountCoin, state: &Account) -> TransactionOutput {
    account.coin.back(state.script_public_key(), account.id, AT_ACCOUNT)
}

/// Build a transaction from inputs and their witnesses, with no help from the Argent runtime, so
/// that a test can build what the runtime would refuse to. An ordinary coin with an empty witness
/// is signed last, over the whole transaction. A controller's witness is written afterwards, with
/// [`sign_controller`] or [`put_controller_witness`].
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
    sign_ordinary_inputs(&mut tx, &entries);
    (tx, entries)
}

/// Sign every ordinary coin of `tx` whose witness is empty.
pub fn sign_ordinary_inputs(tx: &mut Transaction, entries: &[UtxoEntry]) {
    for (index, entry) in entries.iter().enumerate() {
        if entry.script_public_key == ScriptPublicKey::ordinary()
            && tx.inputs[index].signature_script.is_empty()
        {
            tx.sign_ordinary(entries, index);
        }
    }
}

/// The request of an account at input 0 that is only spent: what the controller's witness starts
/// with in most transactions here.
pub const ONLY_SPENT: Request = Request::new(0, false).unwrap();

/// The request of an account at input 0 that names another controller next, or none.
pub const CHANGED: Request = Request::new(0, true).unwrap();

/// Write the witness of the controller at input `index`, holding `state`: [`ONLY_SPENT`], the key
/// `key`, `signature` and the commitment `next`.
pub fn put_controller_witness(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    index: usize,
    state: &SchnorrMaskedState,
    key: &Word,
    signature: &[u8; 64],
    next: &SchnorrMaskedState,
) {
    put_controller_witness_asked(kit, tx, index, state, key, signature, next, &ONLY_SPENT);
}

/// [`put_controller_witness`] with a witness that starts with `request`.
#[allow(clippy::too_many_arguments)]
pub fn put_controller_witness_asked(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    index: usize,
    state: &SchnorrMaskedState,
    key: &Word,
    signature: &[u8; 64],
    next: &SchnorrMaskedState,
    request: &Request,
) {
    tx.inputs[index].signature_script = SchnorrMasked::unlock(
        kit,
        state,
        request,
        &MaskedSignature { key: *key, signature: *signature },
        next,
    )
    .unwrap();
    tx.finalize();
}

/// The witness of a controller holding `state` with `signature` of any length in the place of the
/// 64-byte signature. The library encodes 64 bytes only, so this encodes a stand-in and replaces
/// its push.
pub fn witness_with_signature(
    kit: &Kit<'_>,
    state: &SchnorrMaskedState,
    key: &Word,
    signature: &[u8],
    next: &SchnorrMaskedState,
) -> Vec<u8> {
    const STAND_IN: [u8; 64] = [0x5a; 64];
    let encoded = SchnorrMasked::unlock(
        kit,
        state,
        &ONLY_SPENT,
        &MaskedSignature { key: *key, signature: STAND_IN },
        next,
    )
    .unwrap();
    let pushed = [&[64u8][..], &STAND_IN].concat();
    let at: Vec<usize> = (0..encoded.len() - pushed.len())
        .filter(|at| encoded[*at..].starts_with(&pushed))
        .collect();
    assert_eq!(at.len(), 1, "the stand-in is pushed once");
    // An empty push is OP_0, a push of 1 to 75 bytes is its length and the bytes, and up to 255
    // bytes OP_PUSHDATA1, the length and the bytes.
    let push = match signature.len() {
        0 => vec![0],
        1..=75 => [&[signature.len() as u8][..], signature].concat(),
        76..=255 => [&[0x4c, signature.len() as u8][..], signature].concat(),
        _ => panic!("a test signature of at most 255 bytes"),
    };
    [&encoded[..at[0]], &push, &encoded[at[0] + pushed.len()..]].concat()
}

/// Sign the controller at input `index` with `key`, over the engine's signing hash of exactly `tx`,
/// and write its witness, which starts with [`ONLY_SPENT`]. This is what the holder of the key
/// does: it signs whatever transaction it is shown.
pub fn sign_controller(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    index: usize,
    state: &SchnorrMaskedState,
    key: Key,
    next: &SchnorrMaskedState,
) {
    sign_controller_asked(kit, tx, entries, index, state, key, next, &ONLY_SPENT);
}

/// [`sign_controller`] with a witness that starts with `request`.
#[allow(clippy::too_many_arguments)]
pub fn sign_controller_asked(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    index: usize,
    state: &SchnorrMaskedState,
    key: Key,
    next: &SchnorrMaskedState,
    request: &Request,
) {
    let m = tx.signing_hash(entries, index).unwrap();
    let (public, signature) = (key.public(), key.sign(&m));
    put_controller_witness_asked(kit, tx, index, state, &public, &signature, next, request);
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

/// The inputs and the outputs of a transaction that is not built yet. A test changes them and then
/// builds.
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

/// The payment of `scene`, laid out by hand as the library lays it out, with the controller's
/// witness still empty. The controller's successor holds `next`.
pub fn payment_layout(scene: &Scene, next: &SchnorrMaskedState) -> Layout {
    let plan = scene.payment();
    let mut outputs = plan.unsigned(&scene.kit).unwrap().outputs;
    outputs[AT_CONTROLLER] = controller_output(&scene.kit, &scene.signer, next, AT_CONTROLLER);
    Layout {
        inputs: vec![
            Extra::account(&scene.account, scene.account.account.controller),
            Extra::unsigned(scene.signer.coin.clone()),
            Extra::address(&scene.kit, scene.account.id, scene.coin.clone()),
        ],
        outputs,
    }
}

// ---------------------------------------------------------------------------
// Running a transaction
// ---------------------------------------------------------------------------

/// Whether `needle` stands anywhere in `haystack`.
pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}
