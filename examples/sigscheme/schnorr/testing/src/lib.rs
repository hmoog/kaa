//! kaa-examples-sigscheme-schnorr-testing: what the tests of the Schnorr sigscheme share. No
//! library depends on it: a crate lists it under its dev-dependencies only.
//!
//! Every key and UTXO here is a public test value. Never use one with real funds. A key is the
//! secret key whose 32 bytes all equal one seed byte. A funding coin is an output of a pretended
//! transaction, locked to the secp256k1 generator, whose secret key is 1. Anybody can spend it.
//!
//! Transactions that pass are assembled by the library. A test that needs a transaction the library
//! would not build changes one that it did, or builds one by hand with the witnesses the library
//! hands out. Every input runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.

use std::sync::OnceLock;

use argent_runtime::{Artifact, ArtifactValue};
use kaa_core_account::{Account, AccountOperation, Address, CallerRef};
use kaa_devkit_argent::{Controller, Kit, Result, SigScheme, Spend};
use kaa_devkit_wallet::{AddressExt, Coin, Live, TransactionExt, Word};
use kaa_examples_sigscheme_schnorr_contract::Schnorr;
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::script_builder::ScriptBuilder;
use secp256k1::{Keypair, constants::SCHNORR_SIGNATURE_SIZE};

/// A transaction made of one spend that a Schnorr sigscheme signs.
pub type Plan = kaa_testing::Plan<Schnorr>;

/// Signing a [`Plan`] with a key the test holds.
pub trait PlanExt {
    /// The plan's message signed by `key`, after every check. Whether `key` is the one the
    /// controller holds is for the script to say.
    fn sign(&self, kit: &Kit<'_>, key: &Keypair) -> Result<[u8; SCHNORR_SIGNATURE_SIZE]>;
}

impl PlanExt for Plan {
    fn sign(&self, kit: &Kit<'_>, key: &Keypair) -> Result<[u8; SCHNORR_SIGNATURE_SIZE]> {
        Schnorr::sign(key, &self.message(kit)?)
    }
}

// ---------------------------------------------------------------------------
// The script and keys
// ---------------------------------------------------------------------------

/// The script of the Schnorr sigscheme.
pub fn scripts() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| Schnorr::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap())
}

/// The script in a kit with the framework.
pub fn kit() -> Kit<'static> {
    Kit::new(&[scripts()]).unwrap()
}

/// The test key of `seed`: the secret key of 32 bytes `seed`. Public.
pub fn key(seed: u8) -> Keypair {
    Keypair::from_seckey_slice(secp256k1::SECP256K1, &[seed; 32]).unwrap()
}

/// The x-only public key of the test key of `seed`.
pub fn public(seed: u8) -> Word {
    Schnorr::of_key(&key(seed)).key
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// Fund a Schnorr sigscheme holding `key` and return it verified.
pub fn open_controller(kit: &Kit<'_>, tag: u8, key: Word) -> Live<Schnorr> {
    kit.open(tag, 1, Schnorr { key })
}

// ---------------------------------------------------------------------------
// One account that names one Schnorr sigscheme
// ---------------------------------------------------------------------------

/// An account that names a Schnorr sigscheme directly. The controller holds the public key of
/// `owner`. The account holds one coin of [`DEPOSIT`].
pub struct Scene {
    /// The script in a kit with the framework.
    pub kit: Kit<'static>,
    /// The key the controller holds the public key of.
    pub owner: Keypair,
    /// The sigscheme the account names.
    pub controller: Live<Schnorr>,
    /// The account.
    pub account: Live<Account>,
    /// The coin at the account's address.
    pub coin: Coin,
}

/// The scene. `tag` picks the funding coins and the owner's key, so two scenes of two tags share
/// nothing.
pub fn scene(tag: u8) -> Scene {
    let kit = kit();
    let owner = key(tag);
    let controller = open_controller(&kit, tag, Schnorr::of_key(&owner).key);
    let account = kit.open_account(tag, controller.id);
    let coin = kit.deposit(account.id, tag, DEPOSIT);
    Scene { kit, owner, controller, account, coin }
}

impl Scene {
    /// A spend of the coin at the account's address to `outputs`, with no path. The controller
    /// comes back holding `next_key`.
    pub fn plan(&self, next_key: Word, outputs: Vec<TransactionOutput>) -> Plan {
        let spend = Spend::new(&self.account, &self.controller, Schnorr { key: next_key });
        Plan::new(spend.coins(vec![self.coin.clone()])).outputs(outputs)
    }

    /// The payment most tests start from: 6 KAS to whoever built it and the rest, less the fee,
    /// back at the account's address. The key stays.
    pub fn payment(&self) -> Plan {
        let change = self.kit.change(self.account.id, DEPOSIT - 6 * KAS - FEE);
        self.plan(self.controller.state.key, vec![pay(6 * KAS), change])
    }

    /// `plan` signed by the owner and assembled by the library, with the spent entries. The library
    /// runs every input when it assembles, so this is for a transaction that passes.
    pub fn signed(&self, plan: &Plan) -> (Transaction, Vec<UtxoEntry>) {
        let tx = plan.assemble_with(&self.kit, |m| Schnorr::sign(&self.owner, m)).unwrap();
        (tx, plan.entries())
    }
}

// ---------------------------------------------------------------------------
// Transactions by hand
// ---------------------------------------------------------------------------

/// A transaction of `coins`, with no witness yet, and `outputs`.
pub fn unsigned(coins: &[&Coin], outputs: Vec<TransactionOutput>) -> (Transaction, Vec<UtxoEntry>) {
    let inputs = coins
        .iter()
        .map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0))
        .collect();
    let tx =
        Transaction::new(TX_VERSION_TOCCATA, inputs, outputs, 0, SUBNETWORK_ID_NATIVE, 0, vec![]);
    (tx, coins.iter().map(|coin| coin.utxo.clone()).collect())
}

/// The signature script that spends a controller holding `state` with `signature`, beside the
/// caller that `caller_ref` names, and leaves it holding `next_key`.
pub fn signature_script(
    kit: &Kit<'_>,
    state: &Schnorr,
    caller_ref: &CallerRef,
    signature: &[u8; SCHNORR_SIGNATURE_SIZE],
    next_key: Word,
) -> Vec<u8> {
    let args = [ArtifactValue::Bytes(signature.to_vec()), ArtifactValue::Bytes(next_key.to_vec())];
    state.signature_script(kit, "authorize", caller_ref, &args).unwrap()
}

/// Sign exactly `tx` at input `index` with `keypair`, as the controller `controller` that leaves
/// holding `next_key`, and write its witness, which starts with [`ONLY_SPENT`]. Whoever holds
/// `keypair` can do this for any transaction. A test uses it to sign what the library would not
/// assemble, or to sign as a stranger.
pub fn sign_exactly(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    index: usize,
    controller: &Live<Schnorr>,
    keypair: &Keypair,
    next_key: Word,
) {
    let signature = sign(keypair, &tx.signing_hash(entries, index).unwrap());
    put_signature(kit, tx, index, controller, &signature, next_key);
}

/// Write the witness of `controller` at input `index` with `signature`, whatever it was made for
/// and however long it is, and `next_key`. It starts with [`ONLY_SPENT`].
///
/// The library's witness takes 64 bytes and no other length. For another length this builds that
/// witness with a stand-in and puts the engine's canonical push of `signature` where the stand-in's
/// stands.
pub fn put_signature(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    index: usize,
    controller: &Live<Schnorr>,
    signature: &[u8],
    next_key: Word,
) {
    let state = &controller.state;
    tx.inputs[index].signature_script = match <&[u8; SCHNORR_SIGNATURE_SIZE]>::try_from(signature) {
        Ok(signature) => signature_script(kit, state, &ONLY_SPENT, signature, next_key),
        Err(_) => {
            const STAND_IN: [u8; SCHNORR_SIGNATURE_SIZE] = [0x5a; SCHNORR_SIGNATURE_SIZE];
            let encoded = signature_script(kit, state, &ONLY_SPENT, &STAND_IN, next_key);
            let pushed = push(&STAND_IN);
            let at: Vec<usize> = (0..encoded.len() - pushed.len())
                .filter(|at| encoded[*at..].starts_with(&pushed))
                .collect();
            assert_eq!(at.len(), 1, "the stand-in is pushed once");
            [&encoded[..at[0]], &push(signature), &encoded[at[0] + pushed.len()..]].concat()
        }
    };
    tx.finalize();
}

/// The engine's canonical push of `data`.
pub fn push(data: &[u8]) -> Vec<u8> {
    ScriptBuilder::new().add_data(data).unwrap().drain()
}

/// The witness of the account at input 0 for the operation beside it, and of each coin of `account`
/// at the inputs of `coins`. Ordinary coins at the inputs of `ordinary` are signed last, over the
/// transaction as it then stands.
pub fn put_framework_witnesses(
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    account: Option<(&Live<Account>, AccountOperation)>,
    coins: &[(usize, Hash)],
    ordinary: &[usize],
) {
    if let Some((account, operation)) = account {
        tx.inputs[AT_ACCOUNT].signature_script = account.state.signature_script(operation).to_vec();
    }
    for (index, account_id) in coins {
        tx.inputs[*index].signature_script =
            Address::try_new(*account_id).unwrap().signature_script().to_vec();
    }
    tx.finalize();
    for index in ordinary {
        tx.sign_ordinary(entries, *index);
    }
}

// ---------------------------------------------------------------------------
// Running a transaction
// ---------------------------------------------------------------------------

/// A BIP-340 signature of any 32 bytes by `keypair`, made as the library makes one but without a
/// spend and its checks: for tests that show what the script does with a signature over something
/// else.
pub fn sign(keypair: &Keypair, m: &Word) -> [u8; SCHNORR_SIGNATURE_SIZE] {
    Schnorr::sign(keypair, m).unwrap()
}

/// What the coin of a [`Scene`] holds.
pub const DEPOSIT: u64 = 10 * KAS;

/// Where the account stands, as an input and as an output. The account's own script fixes it.
pub const AT_ACCOUNT: usize = 0;
/// Where the controller stands beside an account that names it, and its successor. The account's
/// script asks for it there.
pub const AT_CONTROLLER: usize = 1;
/// The coin of a payment: the first input after the account and its controller.
pub const AT_COIN: usize = 2;
/// The payee of a payment: the first output after the two successors.
pub const AT_PAYEE: usize = 2;
/// The change of a payment, at the account's address.
pub const AT_CHANGE: usize = 3;
