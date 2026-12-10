//! kaa-policy-recovery: the recovery policy, a policy for
//! [kaa-account](../kaa_account/index.html).
//!
//! A recovery policy names a *spend controller* and a *recovery
//! controller* by covenant ID, holds no key and checks no signature. Its
//! live output is a [`Recoverable`]. It has one path for each name:
//!
//! - on its **spend path** it is spent beside the spend controller and
//!   comes back as it was, and so does the input right before it, where
//!   the account that names it stands;
//! - on its **recovery path** it is spent beside the recovery controller
//!   and comes back holding two new names.
//!
//! Either slot takes a sigscheme, the closed policy of kaa-policy-closed,
//! or another recovery policy, which gives chains of recovery.
//! [`Recoverable::spend_policy`] and [`Recoverable::recovery_policy`] hand
//! it out as a [`Policy`] for the spend builder of kaa-account, which the
//! library of whatever signs uses.
//!
//! This crate authorizes nothing, signs nothing and knows no sigscheme.
//! Experimental research code: see `README.md`.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, state};
pub use kaa_account::{Account, AccountState, Coin, Controller, Kit, Output, Policy, Result, Word};
use kaa_account::{Framework, kcc20::Token};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

/// The actor, qualified by its app.
pub const RECOVERABLE: &str = "kaa_policy_recovery::Policy";
const RECOVERABLE_CONTRACT: &str = "Policy";

/// Where a recovery policy stands beside an account at input 0: the
/// account asks for the controller it names at the input right after it.
/// The policy's script fixes no input index and no output index: its
/// successor is the one output bound to its input, wherever it stands.
pub const BESIDE_ACCOUNT: usize = 1;

/// Every contract source of this package, relative to `contracts/`.
pub const SOURCES: [&str; 1] = ["policy.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this package: one app with one actor.
pub struct Scripts {
    /// The recovery policy.
    pub recoverable: Artifact,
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
        Ok(Self { recoverable: argent::build_file(sources.join("policy.ag"), out.join("policy"))? })
    }

    /// Copy the contract sources into `work` after passing each through
    /// `edit`, and compile the copy. Tests use this to remove one rule and
    /// show what it stops. A copy is another script: whatever is opened
    /// with it is not a recovery policy.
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
        vec![&self.recoverable]
    }

    /// A kit over the framework, this script and the given apps: the
    /// controllers that stand in the two slots, and whatever else a
    /// transaction may contain.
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
        Ok(self.recoverable.sil_abi.contracts.get(RECOVERABLE_CONTRACT).ok_or("missing Policy contract")?.compiled.bytecode.len())
    }
}

// ---------------------------------------------------------------------------
// The recovery policy
// ---------------------------------------------------------------------------

/// What a recovery policy holds: the two controllers it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoverableState {
    /// The covenant ID of the spend controller.
    pub spend: Hash,
    /// The covenant ID of the recovery controller.
    pub recovery: Hash,
}

impl RecoverableState {
    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this policy in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { spend: self.spend.as_bytes(), recovery: self.recovery.as_bytes() }
    }

    /// Whether the names can be the two controllers of the recovery policy
    /// with covenant ID `id`. The script holds whatever 32 bytes it is given.
    /// A path that names zero is never taken, because no input counts as
    /// an input of covenant zero. One output in both slots opens both
    /// paths with what was meant to open one. The policy's own ID opens
    /// its path to anybody, because the policy is always among the inputs
    /// when it is spent.
    pub fn check(&self, id: Hash) -> Result<()> {
        if self.spend == Hash::default() || self.recovery == Hash::default() {
            return Err("a recovery policy names two nonzero covenant IDs".into());
        }
        if self.spend == self.recovery {
            return Err("the spend controller and the recovery controller are two outputs".into());
        }
        if self.spend == id || self.recovery == id {
            return Err("a recovery policy does not name itself".into());
        }
        Ok(())
    }
}

/// The live output of one recovery policy: what an account names, or
/// what another recovery policy names for its recovery path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recoverable {
    /// Its covenant ID.
    pub id: Hash,
    pub coin: Coin,
    pub state: RecoverableState,
}

impl Controller for Recoverable {
    type State = RecoverableState;
    const ACTOR: &'static str = RECOVERABLE;
    const WHAT: &'static str = "recovery policy";

    fn new(id: Hash, coin: Coin, state: RecoverableState) -> Self {
        Self { id, coin, state }
    }

    fn id(&self) -> Hash {
        self.id
    }

    fn coin(&self) -> &Coin {
        &self.coin
    }

    fn state(&self) -> &RecoverableState {
        &self.state
    }

    fn artifact(state: &RecoverableState) -> BTreeMap<String, ArtifactValue> {
        state.artifact()
    }

    /// [`RecoverableState::check`].
    fn check_state(state: &RecoverableState, id: Hash) -> Result<()> {
        state.check(id)
    }
}

impl Recoverable {
    /// The signature script that takes the spend path of a recovery policy
    /// holding `state`. It holds nothing: the path asks for the spend
    /// controller among the inputs, and that controller decides.
    pub fn unlock_spend(kit: &Kit<'_>, state: &RecoverableState) -> Result<Vec<u8>> {
        kit.unlock(RECOVERABLE, state.artifact(), "spend", &[])
    }

    /// The signature script that takes the recovery path of a recovery
    /// policy holding `state` and leaves it holding `next`. It holds no secret:
    /// the path asks for the recovery controller among the inputs, and
    /// that controller decides.
    pub fn unlock_recovery(kit: &Kit<'_>, state: &RecoverableState, next: &RecoverableState) -> Result<Vec<u8>> {
        let args = [ArtifactValue::Bytes(next.spend.as_bytes().to_vec()), ArtifactValue::Bytes(next.recovery.as_bytes().to_vec())];
        kit.unlock(RECOVERABLE, state.artifact(), "recover", &args)
    }

    /// This recovery policy on its spend path: spent beside its spend
    /// controller and returned as it is. For the spend builder of
    /// kaa-account, which lays the policy in. The path asks that the input
    /// right before it come back as it was, so the policy says so:
    /// [`Policy::holds_input_before`].
    pub fn spend_policy(&self, kit: &Kit<'_>) -> Result<Policy> {
        self.check(kit)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: Self::unlock_spend(kit, &self.state)?,
            script: self.coin.utxo.script_public_key.clone(),
            holds_input_before: true,
            asks_for: Some(self.state.spend),
            names: vec![self.state.spend, self.state.recovery],
        })
    }

    /// This recovery policy on its recovery path: spent beside its
    /// recovery controller and returned naming `next`. Refused if
    /// [`RecoverableState::check`] refuses `next`.
    pub fn recovery_policy(&self, kit: &Kit<'_>, next: &RecoverableState) -> Result<Policy> {
        self.check(kit)?;
        next.check(self.id)?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: Self::unlock_recovery(kit, &self.state, next)?,
            script: Self::script(kit, next)?,
            holds_input_before: false,
            asks_for: Some(self.state.recovery),
            names: vec![next.spend, next.recovery],
        })
    }
}
