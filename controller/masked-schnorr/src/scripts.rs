//! The script of this package, compiled, its output, its witness and how
//! it is opened: [`MaskedSchnorrController`] implements kaa-account's
//! `Controller`.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, state};
use kaa_account::{Coin, Controller, Framework, Kit, Result, Word, kcc20::Token};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::signing::MaskedSignature;

/// The actor, qualified by its app.
pub const MASKED_SCHNORR_CONTROLLER: &str = "kaa_controller_masked_schnorr::MaskedSchnorrController";
const CONTRACT: &str = "MaskedSchnorrController";

/// Every contract source of this package, relative to `contracts/`.
pub const SOURCES: [&str; 1] = ["masked_schnorr_controller.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this package: one app with one actor.
pub struct Scripts {
    /// The masked Schnorr controller.
    pub masked: Artifact,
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
        Ok(Self { masked: argent::build_file(sources.join(SOURCES[0]), out.join("masked_schnorr_controller"))? })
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
        vec![&self.masked]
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
        Ok(self.masked.sil_abi.contracts.get(CONTRACT).ok_or("missing MaskedSchnorrController contract")?.compiled.bytecode.len())
    }
}

// ---------------------------------------------------------------------------
// The masked Schnorr controller
// ---------------------------------------------------------------------------

/// What a masked Schnorr controller holds: the commitment to the key that
/// spends it next, [`crate::commitment`] of that key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskedSchnorrState {
    pub commitment: Word,
}

impl MaskedSchnorrState {
    /// The state that commits to the x-only public key `key`.
    pub fn of_key(key: &Word) -> Self {
        Self { commitment: crate::commitment(key) }
    }

    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this controller in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { commitment: self.commitment }
    }

    /// Whether the commitment is nonzero. The script holds any 32 bytes.
    /// Zero is what a wallet writes when it forgot to write anything, and
    /// it is the commitment of no key anybody holds: a controller holding
    /// it never signs again.
    pub fn check(&self) -> Result<()> {
        if self.commitment == [0; 32] {
            return Err("a masked Schnorr controller holds a nonzero commitment".into());
        }
        Ok(())
    }
}

/// The live output of one masked Schnorr controller.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskedSchnorrController {
    /// Its covenant ID: what an account names, or a controller that holds
    /// no key.
    pub id: Hash,
    pub coin: Coin,
    pub state: MaskedSchnorrState,
}

impl Controller for MaskedSchnorrController {
    type State = MaskedSchnorrState;
    const ACTOR: &'static str = MASKED_SCHNORR_CONTROLLER;
    const WHAT: &'static str = "masked Schnorr controller";

    fn new(id: Hash, coin: Coin, state: MaskedSchnorrState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &MaskedSchnorrState {
        &self.state
    }

    fn artifact(state: &MaskedSchnorrState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// [`MaskedSchnorrState::check`].
    fn check_state(state: &MaskedSchnorrState, _id: Hash) -> Result<()> {
        state.check()
    }
}

impl MaskedSchnorrController {
    /// The signature script that spends a controller holding `state` with
    /// `signature`, the key it reveals and the signature by it, and leaves
    /// it holding `next`. This is the direct form of what [`crate::Spend`]
    /// builds through the Argent runtime.
    pub fn unlock(
        kit: &Kit<'_>,
        state: &MaskedSchnorrState,
        signature: &MaskedSignature,
        next: &MaskedSchnorrState,
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(signature.key.to_vec()),
            ArtifactValue::Bytes(signature.signature.to_vec()),
            ArtifactValue::Bytes(next.commitment.to_vec()),
        ];
        kit.unlock(MASKED_SCHNORR_CONTROLLER, state.artifact(), "authorize", &args)
    }
}
