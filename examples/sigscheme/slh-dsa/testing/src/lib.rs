//! kaa-examples-sigscheme-slh-dsa-testing: what the tests of the SLH-DSA sigscheme share. No
//! library depends on it: a crate lists it under its dev-dependencies only.
//!
//! Every key and UTXO here is a public test value. Never use one with real funds. A key is the one
//! FIPS 205 derives from three seeds whose 16 bytes all equal one seed byte. A funding coin is an
//! output of a pretended transaction, locked to the secp256k1 generator, whose secret key is 1.
//! Anybody can spend it.
//!
//! Transactions that pass are assembled by the library. A test that needs a transaction the library
//! would not build changes one that it did, or writes a witness by hand with the script the library
//! hands out. Every input runs in Rusty Kaspa's script engine with covenant rules on. That is local
//! execution, not acceptance by a node.

use std::sync::OnceLock;

use argent_runtime::{Artifact, ArtifactValue};
use kaa_core_account::{Account, CallerRef};
use kaa_devkit_argent::{Controller, Kit, SigScheme, Spend};
use kaa_devkit_wallet::{Coin, Live, TransactionExt, Word};
use kaa_examples_sigscheme_slh_dsa_contract::SlhDsa;
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::tx::{Transaction, TransactionOutput, UtxoEntry};
use slh_dsa::{Sha2_128s, SigningKey};

/// A transaction made of one spend that an SLH-DSA sigscheme signs.
pub type Plan = kaa_testing::Plan<SlhDsa>;

/// A signature as the sigscheme's witness carries it.
pub type Signature = [u8; SlhDsa::SIGNATURE_LEN];

// ---------------------------------------------------------------------------
// The script and keys
// ---------------------------------------------------------------------------

/// The script of the SLH-DSA sigscheme, as its crate ships it.
pub fn scripts() -> &'static Artifact {
    static SHIPPED: OnceLock<Artifact> = OnceLock::new();
    SHIPPED.get_or_init(|| SlhDsa::artifact().unwrap())
}

/// The script in a kit with the framework.
pub fn kit() -> Kit<'static> {
    Kit::new(&[scripts()]).unwrap()
}

/// The test key of `seed`: the key FIPS 205 derives from a secret seed, a seed for randomness and a
/// public seed that are 16 bytes `seed` each. Public.
pub fn key(seed: u8) -> SigningKey<Sha2_128s> {
    SigningKey::slh_keygen_internal(&[seed; 16], &[seed; 16], &[seed; 16])
}

/// The public key of the test key of `seed`.
pub fn public(seed: u8) -> Word {
    SlhDsa::of_key(&key(seed)).key
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// Fund an SLH-DSA sigscheme holding `key` and return it verified.
pub fn open_controller(kit: &Kit<'_>, tag: u8, key: Word) -> Live<SlhDsa> {
    kit.open(tag, 1, SlhDsa { key })
}

// ---------------------------------------------------------------------------
// One account that names one SLH-DSA sigscheme
// ---------------------------------------------------------------------------

/// An account that names an SLH-DSA sigscheme directly. The controller holds the public key of
/// `owner`. The account holds one coin of [`DEPOSIT`].
pub struct Scene {
    /// The script in a kit with the framework.
    pub kit: Kit<'static>,
    /// The key the controller holds the public key of.
    pub owner: SigningKey<Sha2_128s>,
    /// The sigscheme the account names.
    pub controller: Live<SlhDsa>,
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
    let controller = open_controller(&kit, tag, SlhDsa::of_key(&owner).key);
    let account = kit.open_account(tag, controller.id);
    let coin = kit.deposit(account.id, tag, DEPOSIT);
    Scene { kit, owner, controller, account, coin }
}

impl Scene {
    /// A spend of the coin at the account's address to `outputs`, with no path. The controller
    /// comes back holding `next_key`.
    pub fn plan(&self, next_key: Word, outputs: Vec<TransactionOutput>) -> Plan {
        let spend = Spend::new(&self.account, &self.controller, SlhDsa { key: next_key });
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
        let tx = plan.assemble_with(&self.kit, |m| SlhDsa::sign(&self.owner, m)).unwrap();
        (tx, plan.entries())
    }
}

// ---------------------------------------------------------------------------
// Witnesses by hand
// ---------------------------------------------------------------------------

/// The signature script that spends a controller holding `state` with `signature`, beside the
/// caller that `caller_ref` names, and leaves it holding `next_key`.
pub fn signature_script(
    kit: &Kit<'_>,
    state: &SlhDsa,
    caller_ref: &CallerRef,
    signature: &Signature,
    next_key: Word,
) -> Vec<u8> {
    let args = [ArtifactValue::Bytes(signature.to_vec()), ArtifactValue::Bytes(next_key.to_vec())];
    state.signature_script(kit, "authorize", caller_ref, &args).unwrap()
}

/// Sign exactly `tx` at input `index` with `key`, as the controller `controller` that leaves
/// holding `next_key`, and write its witness, which starts with [`ONLY_SPENT`]. Whoever holds `key`
/// can do this for any transaction. A test uses it to sign what the library would not assemble, or
/// to sign as a stranger.
pub fn sign_exactly(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    index: usize,
    controller: &Live<SlhDsa>,
    key: &SigningKey<Sha2_128s>,
    next_key: Word,
) {
    let signature = sign(key, &tx.signing_hash(entries, index).unwrap());
    put_signature(kit, tx, index, controller, &signature, next_key);
}

/// Write the witness of `controller` at input `index` with `signature`, whatever it was made for
/// and however long it is, and `next_key`. It starts with [`ONLY_SPENT`].
///
/// The library's witness takes 7,856 bytes and no other length. For another length this builds that
/// witness with a stand-in and puts the push of `signature` where the stand-in's stands
/// ([`replace_push`]).
pub fn put_signature(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    index: usize,
    controller: &Live<SlhDsa>,
    signature: &[u8],
    next_key: Word,
) {
    let state = &controller.state;
    tx.inputs[index].signature_script = match <&Signature>::try_from(signature) {
        Ok(signature) => signature_script(kit, state, &ONLY_SPENT, signature, next_key),
        Err(_) => {
            let stand_in = [0x5a; SlhDsa::SIGNATURE_LEN];
            let encoded = signature_script(kit, state, &ONLY_SPENT, &stand_in, next_key);
            replace_push(&encoded, &stand_in, signature)
        }
    };
    tx.finalize();
}

/// A signature of any 32 bytes by `key`, made as the library makes one but without a spend and its
/// checks: for tests that show what the script does with a signature over something else.
pub fn sign(key: &SigningKey<Sha2_128s>, m: &Word) -> Signature {
    SlhDsa::sign(key, m).unwrap()
}

/// What the coin of a [`Scene`] holds.
pub const DEPOSIT: u64 = 10 * KAS;

/// The coin of a payment: the first input after the account and its controller.
pub const AT_COIN: usize = FIRST_FREE;
/// The payee of a payment: the first output after the two successors.
pub const AT_PAYEE: usize = FIRST_FREE;
/// The change of a payment, at the account's address.
pub const AT_CHANGE: usize = FIRST_FREE + 1;

/// The Argent sources of the SLH-DSA sigscheme.
pub const CONTRACTS: Contracts = Contracts {
    folder: concat!(env!("CARGO_MANIFEST_DIR"), "/../contract/contracts"),
    sources: &["sigscheme.ag"],
};
