//! The script of this crate, compiled, its output, its witness and how
//! it is opened: [`SchnorrMasked`] implements kaa-account's `Controller`.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, state};
use kaa_account::{Coin, Framework, Result, Word};
use kaa_devkit_argent::{Controller, Kit, kcc20::Token};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::signing::MaskedSignature;

/// The actor, qualified by its app.
pub const SCHNORR_MASKED: &str = "kaa_sigscheme_schnorr_masked::SigScheme";
const CONTRACT: &str = "SigScheme";

/// Every contract source of this crate, relative to `contracts/`.
/// `commitment.ag` holds the commitment as a function for other crates
/// to import. `sigscheme.ag` writes it out and imports nothing.
pub const SOURCES: [&str; 2] = ["sigscheme.ag", "commitment.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this crate: one app with one actor.
pub struct Scripts {
    /// The masked Schnorr sigscheme.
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
    fn compile_from(sources: &Path, out: &Path) -> Result<Self> {
        Ok(Self { masked: argent::build_file(sources.join(SOURCES[0]), out.join("sigscheme"))? })
    }

    /// Copy the contract sources into `work` after passing each through
    /// `edit`, and compile the copy. Tests use this to remove one rule and
    /// show what it stops. A copy is another script: whatever is opened
    /// with it is not a controller of this crate.
    ///
    /// Only with the feature `test-hooks`, which only the tests turn on.
    #[cfg(feature = "test-hooks")]
    pub fn compile_edited(work: &Path, edit: impl Fn(&str, String) -> Result<String>) -> Result<Self> {
        let contracts = work.join("contracts");
        std::fs::create_dir_all(&contracts)?;
        for name in SOURCES {
            let source = std::fs::read_to_string(root().join("contracts").join(name))?;
            std::fs::write(contracts.join(name), edit(name, source)?)?;
        }
        Self::compile_from(&contracts, &work.join("build"))
    }

    /// The apps of this crate, for a kit that somebody else assembles.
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
        Kit::holding(framework, &apps, tokens)
    }

    /// Compiled size of the script, with its state left blank.
    pub fn script_bytes(&self) -> Result<usize> {
        Ok(self.masked.sil_abi.contracts.get(CONTRACT).ok_or("missing SigScheme contract")?.compiled.bytecode.len())
    }
}

// ---------------------------------------------------------------------------
// The masked Schnorr sigscheme
// ---------------------------------------------------------------------------

/// What a masked Schnorr sigscheme holds: the commitment to the key that
/// spends it next, [`crate::commitment`] of that key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchnorrMaskedState {
    pub commitment: Word,
}

impl SchnorrMaskedState {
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
            return Err("a masked Schnorr sigscheme holds a nonzero commitment".into());
        }
        Ok(())
    }
}

/// The live output of one masked Schnorr sigscheme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchnorrMasked {
    /// Its covenant ID: what an account or a policy names.
    pub id: Hash,
    pub coin: Coin,
    pub state: SchnorrMaskedState,
}

impl Controller for SchnorrMasked {
    type State = SchnorrMaskedState;
    const ACTOR: &'static str = SCHNORR_MASKED;
    const WHAT: &'static str = "masked Schnorr sigscheme";

    fn new(id: Hash, coin: Coin, state: SchnorrMaskedState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &SchnorrMaskedState {
        &self.state
    }

    fn artifact(state: &SchnorrMaskedState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// [`SchnorrMaskedState::check`].
    fn check_state(state: &SchnorrMaskedState, _id: Hash) -> Result<()> {
        state.check()
    }
}

impl SchnorrMasked {
    /// The signature script that spends a controller holding `state` with
    /// `signature`, the key it reveals and the signature by it, and leaves
    /// it holding `next`. This is the direct form of what [`crate::Spend`]
    /// builds through the Argent runtime.
    pub fn unlock(
        kit: &Kit<'_>,
        state: &SchnorrMaskedState,
        signature: &MaskedSignature,
        next: &SchnorrMaskedState,
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(signature.key.to_vec()),
            ArtifactValue::Bytes(signature.signature.to_vec()),
            ArtifactValue::Bytes(next.commitment.to_vec()),
        ];
        kit.unlock(SCHNORR_MASKED, state.artifact(), "authorize", &args)
    }
}
