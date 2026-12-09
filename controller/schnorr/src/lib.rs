//! kaa-controller-schnorr: a Schnorr controller for
//! [kaa-account](../kaa_account/index.html).
//!
//! A [`SchnorrController`] holds one x-only public key. It is spent by one
//! BIP-340 signature by that key over the engine's signing hash of its own
//! input, with hash type "all", and its successor holds the key the
//! witness names: another key, or the same one.
//!
//! It is an endpoint: it names no other controller and does not know who
//! names it. An account names it directly, or a controller that holds no
//! key names it. A [`Spend`] takes the controllers that stand between the
//! account and this one as a path of [`Step`](kaa_account::Step)s, which
//! the crate of each makes. This crate knows no step.
//!
//! This crate holds the script, its output and opening, the signing hash
//! and the signature, and the assembly of a transaction. It holds no key:
//! keys come from the caller.
//!
//! Experimental research code. See `README.md`.

pub mod spend;

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use kaa_account::{
    Account, Coin, Framework, Kit, Output, Result, Word, check_live, continued, framework::entry_witness,
    genesis::verify_singleton_genesis,
};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction},
};
/// What [`sign`] and [`x_only`] take: a key pair of the `secp256k1` crate.
pub use secp256k1::Keypair;
use serde::{Deserialize, Serialize};

pub use spend::{Spend, TransactionChanged, signing_hash};

/// The actor, qualified by its app.
pub const SCHNORR_CONTROLLER: &str = "kaa_controller_schnorr::SchnorrController";
const SCHNORR_CONTRACT: &str = "SchnorrController";

/// Every contract source of this package, relative to `contracts/`.
pub const SOURCES: [&str; 1] = ["schnorr_controller.ag"];

/// The bytes of a signature in the witness: BIP-340, without a hash type
/// byte. The script appends the byte for "all" itself.
pub const SIGNATURE_BYTES: usize = 64;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this package: one app with one actor.
pub struct Scripts {
    /// The Schnorr controller.
    pub schnorr: Artifact,
}

impl Scripts {
    /// Compile `contracts/`. The compiler writes the artifact and its
    /// generated Silverscript under `out`.
    pub fn compile(out: &Path) -> Result<Self> {
        Self::compile_from(&root().join("contracts"), out)
    }

    /// Compile the contracts in the directory `sources`, laid out as
    /// `contracts/` is.
    pub fn compile_from(sources: &Path, out: &Path) -> Result<Self> {
        Ok(Self { schnorr: argent::build_file(sources.join("schnorr_controller.ag"), out.join("schnorr_controller"))? })
    }

    /// Copy the contract sources into `work` after passing each through
    /// `edit`, and compile the copy. Tests use this to remove one rule and
    /// show what it stops. A copy is another script: whatever is opened
    /// with it is not a controller of this package.
    pub fn compile_edited(work: &Path, edit: impl Fn(&str, String) -> Result<String>) -> Result<Self> {
        let contracts = work.join("contracts");
        std::fs::create_dir_all(&contracts)?;
        for name in SOURCES {
            let source = std::fs::read_to_string(root().join("contracts").join(name))?;
            std::fs::write(contracts.join(name), edit(name, source)?)?;
        }
        Self::compile_from(&contracts, &work.join("build"))
    }

    /// The app, for a kit that somebody else assembles.
    pub fn app(&self) -> &Artifact {
        &self.schnorr
    }

    /// A kit over the framework, this script and the given apps: the
    /// controllers that stand between an account and this one, and
    /// whatever else a transaction of the account may contain.
    pub fn kit<'a>(&'a self, framework: &'a Framework, others: &[&'a Artifact]) -> Result<SchnorrKit<'a>> {
        let mut apps = vec![&self.schnorr];
        apps.extend_from_slice(others);
        Ok(SchnorrKit { kit: framework.kit(&apps)?, scripts: self })
    }

    /// Compiled size of the script, with its state left blank.
    pub fn script_bytes(&self) -> Result<usize> {
        Ok(self.schnorr.sil_abi.contracts.get(SCHNORR_CONTRACT).ok_or("missing SchnorrController contract")?.compiled.bytecode.len())
    }
}

/// The framework's kit with this script in it.
pub struct SchnorrKit<'a> {
    kit: Kit<'a>,
    scripts: &'a Scripts,
}

impl<'a> std::ops::Deref for SchnorrKit<'a> {
    type Target = Kit<'a>;
    fn deref(&self) -> &Self::Target {
        &self.kit
    }
}

// ---------------------------------------------------------------------------
// The Schnorr controller
// ---------------------------------------------------------------------------

/// What a Schnorr controller holds: the key that signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchnorrState {
    /// An x-only public key, as BIP-340 and the script engine take it.
    /// The script holds whatever 32 bytes it is given, and so does this
    /// crate: 32 bytes that are no key on the curve are installed like a
    /// key, and nothing signs for them.
    pub key: Word,
}

impl SchnorrState {
    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this controller in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { key: self.key }
    }
}

/// The live output of one Schnorr controller.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchnorrController {
    /// Its covenant ID: what an account names, or a controller that holds
    /// no key.
    pub id: Hash,
    pub coin: Coin,
    pub state: SchnorrState,
}

impl SchnorrController {
    /// Whether this is the live output it claims to be.
    pub fn check(&self, kit: &SchnorrKit<'_>) -> Result<()> {
        check_live(&self.coin, self.id, &kit.schnorr_controller_script(&self.state)?, "Schnorr controller")
    }

    /// As [`SchnorrController::check`], and whether `account` names it.
    pub fn check_named_by(&self, kit: &SchnorrKit<'_>, account: &Account) -> Result<()> {
        self.check(kit)?;
        if account.state.controller != self.id.as_bytes() {
            return Err("the account does not name this controller".into());
        }
        Ok(())
    }

    /// The controller after a transaction that spent it at input `index`
    /// and leaves it holding `next`. Its script puts the successor at the
    /// output of the same index.
    pub fn successor(&self, next: &SchnorrState, tx: &Transaction, index: usize) -> Result<SchnorrController> {
        Ok(SchnorrController { id: self.id, coin: continued(tx, index, self.id, "Schnorr controller")?, state: *next })
    }
}

// ---------------------------------------------------------------------------
// Keys and signatures
// ---------------------------------------------------------------------------

/// The x-only public key of `keypair`: what a controller holds for it.
pub fn x_only(keypair: &Keypair) -> Word {
    keypair.x_only_public_key().0.serialize()
}

/// A BIP-340 signature of `m` by `keypair`, without auxiliary randomness:
/// the same key and the same `m` always give the same 64 bytes. `m` is
/// the engine's signing hash of the controller's input
/// ([`signing_hash`]). The script appends the hash type byte itself.
pub fn sign(keypair: &Keypair, m: &Word) -> [u8; SIGNATURE_BYTES] {
    secp256k1::SECP256K1.sign_schnorr_no_aux_rand(&secp256k1::Message::from_digest(*m), keypair).serialize()
}

// ---------------------------------------------------------------------------
// Script, witness and opening
// ---------------------------------------------------------------------------

impl SchnorrKit<'_> {
    /// The P2SH script of a Schnorr controller holding `state`.
    pub fn schnorr_controller_script(&self, state: &SchnorrState) -> Result<ScriptPublicKey> {
        self.actor_script(SCHNORR_CONTROLLER, state.artifact())
    }

    /// The signature script that spends a controller holding `state` with
    /// `signature` and leaves it holding `next_key`. This is the direct
    /// form of what [`Spend`] builds through the Argent runtime.
    pub fn schnorr_controller_unlock(
        &self,
        state: &SchnorrState,
        signature: &[u8; SIGNATURE_BYTES],
        next_key: Word,
    ) -> Result<Vec<u8>> {
        let args = [ArtifactValue::Bytes(signature.to_vec()), ArtifactValue::Bytes(next_key.to_vec())];
        entry_witness(&self.scripts.schnorr, SCHNORR_CONTRACT, state.artifact(), "authorize", &args)
    }

    /// Fund a new Schnorr controller holding `initial`. `funding` is input
    /// 0 and authorizes the single output, which is output 0. `change`
    /// outputs follow it.
    ///
    /// It names nobody. Open it before the account or the controller that
    /// will name it, which needs its covenant ID.
    pub fn schnorr_controller_genesis(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &SchnorrState,
        reserve: u64,
        change: &[Output],
    ) -> Result<Transaction> {
        self.launch(funding, unlock, SCHNORR_CONTROLLER, initial.artifact(), reserve, change)
    }
}

/// Verify the singleton Schnorr controller in an accepted funding
/// transaction and return it with its covenant ID.
///
/// "This output is spent by a signature of this key" means exactly that
/// this check passed: the lineage starts with one output, and that output
/// holds the script with `state`. Every later output of the lineage holds
/// the same script, because its one entry returns one successor of
/// itself.
///
/// The caller must separately establish that the transaction was accepted
/// on the intended network.
pub fn verify_schnorr_controller_genesis(tx: &Transaction, kit: &SchnorrKit<'_>, state: &SchnorrState) -> Result<SchnorrController> {
    let (id, coin) = verify_singleton_genesis(tx, &kit.schnorr_controller_script(state)?, "Schnorr controller")?;
    Ok(SchnorrController { id, coin, state: *state })
}
