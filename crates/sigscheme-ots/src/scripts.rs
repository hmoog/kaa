//! The script of this package, compiled, its output and how it is
//! opened.
//!
//! An [`OtsController`] holds the head of a chain of one-time keys and is
//! spent by one signature of the next key over the whole transaction. It
//! is an endpoint: it names no other controller. An account names it
//! directly, or a controller that holds no key does.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, state};
use kaa_account::{Coin, Controller, Framework, Kit, Result, Word, kcc20::Token};
use kaspa_consensus_core::Hash;
use kaspa_ots_chain::ots::Signature;
use serde::{Deserialize, Serialize};

use crate::message::helper_signature;

/// The actor, qualified by its app.
pub const OTS_CONTROLLER: &str = "kaa_controller_ots::OtsController";
const OTS_CONTRACT: &str = "OtsController";

/// Every contract source of this package, relative to `contracts/`.
/// `ots_controller.ag` imports kaspa-ots-chain's verifier.
pub const SOURCES: [&str; 1] = ["ots_controller.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this package: one app with one actor.
pub struct Scripts {
    /// The one-time-signature controller.
    pub ots: Artifact,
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
        Ok(Self { ots: argent::build_file(sources.join("ots_controller.ag"), out.join("ots_controller"))? })
    }

    /// Copy the contract sources into `work`, laid out as the imports
    /// expect, after passing each through `edit`, and compile the copy.
    /// Tests use this to remove one rule and show what it stops.
    pub fn compile_edited(work: &Path, edit: impl Fn(&str, String) -> Result<String>) -> Result<Self> {
        let contracts = work.join("crates/sigscheme-ots/contracts");
        let upstream = work.join("upstream/kaspa-ots-chain/contracts");
        std::fs::create_dir_all(&contracts)?;
        std::fs::create_dir_all(&upstream)?;
        std::fs::copy(root().join("../../upstream/kaspa-ots-chain/contracts/ots.ag"), upstream.join("ots.ag"))?;
        for name in SOURCES {
            let source = std::fs::read_to_string(root().join("contracts").join(name))?;
            std::fs::write(contracts.join(name), edit(name, source)?)?;
        }
        Self::compile_from(&contracts, &work.join("build"))
    }

    /// The apps of this package, for a kit that somebody else assembles.
    pub fn apps(&self) -> Vec<&Artifact> {
        vec![&self.ots]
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
        Ok(self.ots.sil_abi.contracts.get(OTS_CONTRACT).ok_or("missing OtsController contract")?.compiled.bytecode.len())
    }
}

// ---------------------------------------------------------------------------
// The one-time-signature controller
// ---------------------------------------------------------------------------

/// What a one-time-signature controller holds: the head of its key chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OtsState {
    /// `link(previous guard, next one-time public key)`, as kaspa-ots-chain
    /// defines it. The chain's last key commits to a zero predecessor.
    pub guard: Word,
}

impl OtsState {
    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this controller in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { guard: self.guard }
    }

    /// Whether the guard can be one. A script holds whatever 32 bytes it is
    /// given.
    pub fn check(&self) -> Result<()> {
        if self.guard == [0; 32] {
            return Err("a one-time-signature controller needs a nonzero guard".into());
        }
        Ok(())
    }
}

/// The live output of one one-time-signature controller.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OtsController {
    /// Its covenant ID: what an account names, or a controller that
    /// holds no key.
    pub id: Hash,
    pub coin: Coin,
    pub state: OtsState,
}

impl Controller for OtsController {
    type State = OtsState;
    const ACTOR: &'static str = OTS_CONTROLLER;
    const WHAT: &'static str = "one-time-signature controller";

    fn new(id: Hash, coin: Coin, state: OtsState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &OtsState {
        &self.state
    }

    fn artifact(state: &OtsState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// A zero guard is refused: [`OtsState::check`].
    fn check_state(state: &OtsState, _id: Hash) -> Result<()> {
        state.check()
    }
}

impl OtsController {
    /// The signature script that spends a controller holding `state` with
    /// `signature` over a message with `m`, for the account at input
    /// `account_input`, and leaves it holding the guard `previous`. It
    /// carries the helper signature over `m`. This is the direct form of
    /// what [`crate::Spend`] builds through the Argent runtime.
    pub fn unlock(
        kit: &Kit<'_>,
        state: &OtsState,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
    ) -> Result<Vec<u8>> {
        Self::unlock_with_helper(kit, state, account_input, previous, signature, m, &helper_signature(&m))
    }

    /// As [`OtsController::unlock`], with `helper` in the place of the
    /// helper signature. Tests use it to present a wrong one.
    pub fn unlock_with_helper(
        kit: &Kit<'_>,
        state: &OtsState,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
        helper: &[u8],
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Int(i64::try_from(account_input)?),
            ArtifactValue::Bytes(previous.to_vec()),
            ArtifactValue::Bytes(signature.salt.to_vec()),
            ArtifactValue::Bytes(signature.proof.clone()),
            ArtifactValue::Bytes(m.to_vec()),
            ArtifactValue::Bytes(helper.to_vec()),
        ];
        kit.unlock(OTS_CONTROLLER, state.artifact(), "authorize", &args)
    }
}
