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
//! This crate holds the script, its output and opening, the signature, and
//! what this controller adds to kaa-account's spend builder
//! ([`kaa_account::Endpoint`] and [`kaa_account::Signer`]). It holds no
//! key: keys come from the caller.
//!
//! Experimental research code. See `README.md`.

pub mod spend;

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, state};
pub use kaa_account::{Account, AccountState, Beside, Coin, Controller, Endpoint, Kit, Output, Result, Signer, Step, Word};
use kaa_account::{Framework, kcc20::Token};
use kaspa_consensus_core::Hash;
/// The key a spend signs with: a key pair of the `secp256k1` crate.
pub use secp256k1::Keypair;
use serde::{Deserialize, Serialize};

pub use spend::Spend;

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

    /// The apps of this package, for a kit that somebody else assembles.
    pub fn apps(&self) -> Vec<&Artifact> {
        vec![&self.schnorr]
    }

    /// A kit over the framework, this script and the given apps: the
    /// controllers that stand between an account and this one, and
    /// whatever else a transaction of the account may contain.
    pub fn kit<'a>(&'a self, framework: &'a Framework, others: &[&'a Artifact]) -> Result<Kit<'a>> {
        self.kit_holding(framework, others, &[])
    }

    /// As [`Scripts::kit`], for a wallet that also moves tokens of these
    /// KCC-20 programs.
    pub fn kit_holding<'a>(&'a self, framework: &'a Framework, others: &[&'a Artifact], tokens: &[&'a Token]) -> Result<Kit<'a>> {
        let mut apps = self.apps();
        apps.extend_from_slice(others);
        framework.kit_holding(&apps, tokens)
    }

    /// Compiled size of the script, with its state left blank.
    pub fn script_bytes(&self) -> Result<usize> {
        Ok(self.schnorr.sil_abi.contracts.get(SCHNORR_CONTRACT).ok_or("missing SchnorrController contract")?.compiled.bytecode.len())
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
    /// The script holds whatever 32 bytes it is given: 32 bytes that are
    /// no key on the curve are installed like a key, and nothing signs
    /// for them. This crate refuses them ([`SchnorrState::check`]).
    pub key: Word,
}

impl SchnorrState {
    /// The state that holds the x-only public key of `keypair`.
    pub fn of_key(keypair: &Keypair) -> Self {
        Self { key: keypair.x_only_public_key().0.serialize() }
    }

    /// Whether the key is an x-only public key of secp256k1. The script
    /// holds any 32 bytes, and no signature verifies under 32 bytes that
    /// are no key: a controller holding them never signs again.
    pub fn check(&self) -> Result<()> {
        secp256k1::XOnlyPublicKey::from_slice(&self.key).map_err(|_| "the key is not an x-only public key of secp256k1")?;
        Ok(())
    }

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

impl Controller for SchnorrController {
    type State = SchnorrState;
    const ACTOR: &'static str = SCHNORR_CONTROLLER;
    const WHAT: &'static str = "Schnorr controller";

    fn new(id: Hash, coin: Coin, state: SchnorrState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &SchnorrState {
        &self.state
    }

    fn artifact(state: &SchnorrState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// [`SchnorrState::check`].
    fn check_state(state: &SchnorrState, _id: Hash) -> Result<()> {
        state.check()
    }
}

impl SchnorrController {
    /// The signature script that spends a controller holding `state` with
    /// `signature` and leaves it holding `next_key`. This is the direct
    /// form of what [`Spend`] builds through the Argent runtime.
    pub fn unlock(kit: &Kit<'_>, state: &SchnorrState, signature: &[u8; SIGNATURE_BYTES], next_key: Word) -> Result<Vec<u8>> {
        let args = [ArtifactValue::Bytes(signature.to_vec()), ArtifactValue::Bytes(next_key.to_vec())];
        kit.unlock(SCHNORR_CONTROLLER, state.artifact(), "authorize", &args)
    }
}
