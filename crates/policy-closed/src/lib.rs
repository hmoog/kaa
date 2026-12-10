//! kaa-policy-closed: a policy for
//! [kaa-account](../kaa_account/index.html) that names nothing and refuses
//! every transaction.
//!
//! A [`Closed`] is the live output of the closed policy. Its script
//! refuses every witness, so the output never moves and holds its value
//! for good. That makes it a building block for closing things for good:
//! whatever names it by covenant ID asks for an output that is never
//! spent. A slot of a policy that names it never opens, and an account
//! that names it never moves again.
//!
//! In kaa-account's words it is a *policy* that names nothing: it checks
//! no signature and asks for no other output. A path of names can end in
//! it.
//!
//! This crate holds the script, its output, its opening and the check of
//! an opening, and the one witness its script has. It authorizes nothing
//! and signs nothing.
//!
//! Experimental research code. See `README.md`.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue};
pub use kaa_account::{Account, AccountState, Coin, Controller, Kit, Output, Result, Word};
use kaa_account::{Framework, kcc20::Token};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

/// The actor, qualified by its app.
pub const CLOSED: &str = "kaa_policy_closed::Policy";
const CLOSED_CONTRACT: &str = "Policy";

/// Every contract source of this package, relative to `contracts/`.
pub const SOURCES: [&str; 1] = ["policy.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this package: one app with one actor.
pub struct Scripts {
    /// The closed policy.
    pub closed: Artifact,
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
        Ok(Self { closed: argent::build_file(sources.join("policy.ag"), out.join("policy"))? })
    }

    /// The apps of this package, for a kit that somebody else assembles.
    pub fn apps(&self) -> Vec<&Artifact> {
        vec![&self.closed]
    }

    /// A kit over the framework, this script and the given apps: whatever
    /// names a closed policy, and whatever else a transaction may contain.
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

    /// Compiled size of the script. It holds no state.
    pub fn script_bytes(&self) -> Result<usize> {
        Ok(self.closed.sil_abi.contracts.get(CLOSED_CONTRACT).ok_or("missing Policy contract")?.compiled.bytecode.len())
    }
}

// ---------------------------------------------------------------------------
// The closed policy
// ---------------------------------------------------------------------------

/// What a closed policy holds: nothing. Every closed policy is the same
/// script, and one is told from another by its covenant ID alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClosedState {}

impl ClosedState {
    /// The state as the Argent runtime takes it: no field.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        BTreeMap::new()
    }
}

/// The live output of one closed policy. Its script refuses every
/// transaction, so the output never moves and holds its value for good.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Closed {
    /// Its covenant ID: what an account or a policy names to be closed
    /// for good.
    pub id: Hash,
    pub coin: Coin,
    pub state: ClosedState,
}

impl Controller for Closed {
    type State = ClosedState;
    const ACTOR: &'static str = CLOSED;
    const WHAT: &'static str = "closed policy";

    fn new(id: Hash, coin: Coin, state: ClosedState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &ClosedState {
        &self.state
    }

    fn artifact(state: &ClosedState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }
}

impl Closed {
    /// The only signature script a closed policy has. Its script refuses
    /// it: this exists so that a test can show that.
    pub fn unlock(kit: &Kit<'_>, state: &ClosedState) -> Result<Vec<u8>> {
        kit.unlock(CLOSED, state.artifact(), "never", &[])
    }
}
