//! kaa-examples-sigscheme-schnorr-masked-testing: what the tests of the masked Schnorr sigscheme
//! share. No library depends on it: a crate lists it under its dev-dependencies only.
//!
//! Every key, seed and UTXO here is a public test value. Never use one with real funds. Secret keys
//! are 32 copies of one byte, so a test names a key by that byte. Nothing is submitted anywhere.
//! Every input runs in Rusty Kaspa's script engine with covenant rules on. That is local execution,
//! not acceptance by a node.

use std::sync::OnceLock;

use argent_runtime::{Artifact, ArtifactValue, InputSigScript};
use kaa_core_account::{Account, AccountOperation::Keep, CallerRef};
use kaa_devkit_argent::{Controller, Kit, Result, SigScheme, Spend};
use kaa_devkit_wallet::{Coin, Live, TransactionExt, Word};
use kaa_examples_sigscheme_schnorr_masked_contract::{MaskedSignature, SchnorrMasked};
/// What every crate's tests share: the engine runner, test keys and coins, deposits, and the
/// reference token.
pub use kaa_testing::*;
use kaspa_consensus_core::tx::{Transaction, TransactionOutput, UtxoEntry};
use secp256k1::{Keypair, Message, SECP256K1};

/// A transaction made of one spend that a masked Schnorr sigscheme signs.
pub type Plan = kaa_testing::Plan<SchnorrMasked>;

/// Signing a [`Plan`] with a key the test holds.
pub trait PlanExt {
    /// The plan's message signed by `keypair`, after every check. Whether it is the key the
    /// controller holds the commitment to is for the script to say.
    fn sign(&self, kit: &Kit<'_>, keypair: &Keypair) -> Result<MaskedSignature>;
}

impl PlanExt for Plan {
    fn sign(&self, kit: &Kit<'_>, keypair: &Keypair) -> Result<MaskedSignature> {
        SchnorrMasked::sign(keypair, &self.message(kit)?)
    }
}

// ---------------------------------------------------------------------------
// The compiled app
// ---------------------------------------------------------------------------

/// The scripts of the masked Schnorr sigscheme.
pub fn scripts() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        SchnorrMasked::CONTRACTS.compile(tempfile::tempdir().unwrap().path()).unwrap()
    })
}

/// The scripts in a kit with the framework.
pub fn kit() -> Kit<'static> {
    Kit::new(&[scripts()]).unwrap()
}

// ---------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------

/// A test key: the secret key of 32 bytes `tag`. Public.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key(pub u8);

impl Key {
    /// The secret key: 32 bytes of the tag.
    pub fn secret(self) -> Word {
        assert!(self.0 != 0 && self.0 != 0xff, "not a secret key of secp256k1");
        [self.0; 32]
    }

    /// The key pair of [`Key::secret`]: what signs.
    pub fn keypair(self) -> Keypair {
        Keypair::from_seckey_slice(SECP256K1, &self.secret()).unwrap()
    }

    /// The x-only public key: what a spend reveals.
    pub fn public(self) -> Word {
        self.keypair().x_only_public_key().0.serialize()
    }

    /// What a controller holds for this key.
    pub fn commitment(self) -> Word {
        SchnorrMasked::commitment(&self.public())
    }

    /// The state of a controller that holds the commitment to this key.
    pub fn state(self) -> SchnorrMasked {
        SchnorrMasked { commitment: self.commitment() }
    }

    /// A BIP-340 signature of any 32 bytes `m`, deterministic, made as the library makes one but
    /// without a spend and its checks: for tests that show what the script does with a signature
    /// over something else.
    pub fn sign(self, m: &Word) -> [u8; 64] {
        SECP256K1.sign_schnorr_no_aux_rand(&Message::from_digest(*m), &self.keypair()).serialize()
    }

    /// What a witness carries: the public key and [`Key::sign`] of `m`.
    pub fn signed(self, m: &Word) -> MaskedSignature {
        MaskedSignature { key: self.public(), signature: self.sign(m) }
    }
}

// ---------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------

/// The transaction that opens a controller holding `state`, funded by output 1 of the pretended
/// transaction `tag`.
pub fn controller_opening(kit: &Kit<'_>, tag: u8, state: &SchnorrMasked) -> Transaction {
    state
        .genesis(
            kit,
            &Coin::funding(tag, 1, RESERVE + FEE),
            InputSigScript::ordinary(),
            RESERVE,
            &[],
        )
        .unwrap()
}

/// Fund a controller that holds the commitment to `key` and return it verified.
pub fn open_controller(kit: &Kit<'_>, tag: u8, key: Key) -> Live<SchnorrMasked> {
    kit.open(tag, 1, key.state())
}

// ---------------------------------------------------------------------------
// Spends through the library
// ---------------------------------------------------------------------------

/// A spend of `account` signed by `signer`, which the account names directly. The account comes
/// back as it is.
pub fn plan(
    account: &Live<Account>,
    signer: &Live<SchnorrMasked>,
    next: Key,
    coins: Vec<Coin>,
    outputs: Vec<TransactionOutput>,
) -> Plan {
    Plan::new(Spend::new(account, signer, next.state()).coins(coins)).outputs(outputs)
}

/// `plan` signed by `key` and assembled by the library, which runs every input as it builds.
pub fn signed(kit: &Kit<'_>, plan: &Plan, key: Key) -> Transaction {
    plan.assemble_with(kit, |m| SchnorrMasked::sign(&key.keypair(), m)).unwrap()
}

/// One account that names one controller, with one coin of 10 KAS: the layout of the library today.
pub struct Scene {
    /// The scripts in a kit with the framework.
    pub kit: Kit<'static>,
    /// The key the controller holds the commitment to.
    pub key: Key,
    /// The key the spend of [`Scene::payment`] installs.
    pub next: Key,
    /// The sigscheme the account names.
    pub signer: Live<SchnorrMasked>,
    /// The account.
    pub account: Live<Account>,
    /// The coin at the account's address.
    pub coin: Coin,
}

/// The scene with the keys `0x11` and `0x12`.
pub fn scene() -> Scene {
    let kit = kit();
    let (key, next) = (Key(0x11), Key(0x12));
    let signer = open_controller(&kit, 0x40, key);
    let account = kit.open_account(0x41, signer.id);
    let coin = kit.deposit(account.id, 0x42, 10 * KAS);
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

/// The witness of a controller holding `state`: `caller_ref`, the key and the signature of
/// `signature`, and the commitment `next`.
pub fn controller_witness(
    kit: &Kit<'_>,
    state: &SchnorrMasked,
    caller_ref: &CallerRef,
    signature: &MaskedSignature,
    next: &SchnorrMasked,
) -> Result<Vec<u8>> {
    state.signature_script(
        kit,
        SchnorrMasked::ENTRY,
        caller_ref,
        &[
            ArtifactValue::Bytes(signature.key.to_vec()),
            ArtifactValue::Bytes(signature.signature.to_vec()),
            ArtifactValue::Bytes(next.commitment.to_vec()),
        ],
    )
}

/// Write the witness of the controller at input `index`, holding `state`: [`ONLY_SPENT`], the key
/// `key`, `signature` and the commitment `next`.
pub fn put_controller_witness(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    index: usize,
    state: &SchnorrMasked,
    key: &Word,
    signature: &[u8; 64],
    next: &SchnorrMasked,
) {
    put_controller_witness_asked(kit, tx, index, state, key, signature, next, &ONLY_SPENT);
}

/// [`put_controller_witness`] with a witness that starts with `caller_ref`.
#[allow(clippy::too_many_arguments)]
pub fn put_controller_witness_asked(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    index: usize,
    state: &SchnorrMasked,
    key: &Word,
    signature: &[u8; 64],
    next: &SchnorrMasked,
    caller_ref: &CallerRef,
) {
    tx.inputs[index].signature_script = controller_witness(
        kit,
        state,
        caller_ref,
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
    state: &SchnorrMasked,
    key: &Word,
    signature: &[u8],
    next: &SchnorrMasked,
) -> Vec<u8> {
    const STAND_IN: [u8; 64] = [0x5a; 64];
    let encoded = controller_witness(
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
    state: &SchnorrMasked,
    key: Key,
    next: &SchnorrMasked,
) {
    sign_controller_asked(kit, tx, entries, index, state, key, next, &ONLY_SPENT);
}

/// [`sign_controller`] with a witness that starts with `caller_ref`.
#[allow(clippy::too_many_arguments)]
pub fn sign_controller_asked(
    kit: &Kit<'_>,
    tx: &mut Transaction,
    entries: &[UtxoEntry],
    index: usize,
    state: &SchnorrMasked,
    key: Key,
    next: &SchnorrMasked,
    caller_ref: &CallerRef,
) {
    let m = tx.signing_hash(entries, index).unwrap();
    let (public, signature) = (key.public(), key.sign(&m));
    put_controller_witness_asked(kit, tx, index, state, &public, &signature, next, caller_ref);
}

/// The payment of `scene`, laid out by hand as the library lays it out, with the controller's
/// witness still empty. The controller's successor holds `next`.
pub fn payment_layout(scene: &Scene, next: &SchnorrMasked) -> Layout {
    let plan = scene.payment();
    let mut outputs = plan.unsigned(&scene.kit).unwrap().outputs;
    outputs[AT_CONTROLLER] = scene.signer.back(&scene.kit, next, AT_CONTROLLER);
    Layout {
        inputs: vec![
            Extra::account(&scene.account, Keep),
            Extra::unsigned(scene.signer.coin.clone()),
            Extra::address(scene.account.id, scene.coin.clone()),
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

/// Where the account stands in a spend, as an input and as an output. The account's script fixes
/// it.
pub const AT_ACCOUNT: usize = 0;
/// Where the controller stands beside an account that names it directly, as an input and as an
/// output. The account's script fixes it.
pub const AT_CONTROLLER: usize = 1;
/// The first input and the first output after those two.
pub const FIRST_FREE: usize = 2;
