//! kaa-policy-recoverable: a policy for
//! [kaa-account](../kaa_account/index.html) that names two controllers.
//!
//! An account names one controller and is spent only beside it. A
//! [`Recoverable`] controller does the same thing one level down. It holds
//! no key. It names a *spend controller* and a *recovery controller* by
//! covenant ID and is spent only beside one of them:
//!
//! - on its **spend path**, beside the spend controller, the account and
//!   the controller come back as they were;
//! - on its **recovery path**, beside the recovery controller, it comes
//!   back holding two new names.
//!
//! "Spend controller" and "recovery controller" name the two slots, not a
//! script. Anything that authenticates a whole transaction can stand in
//! either: a sigscheme, the [`Closed`] placeholder (a policy that names
//! nothing and refuses every transaction), or another controller of this
//! script. The script fixes no input index, so controllers of this script
//! nest: a recovery controller can have a recovery controller of its own.
//!
//! In kaa-account's words the controller is a *policy*: it names other
//! controllers and checks no signature. It stands between the account and
//! a *sigscheme*, a controller that checks a signature and names no other
//! controller. [`Recoverable::spend_policy`] and
//! [`Recoverable::recovery_policy`] hand it out as a [`Policy`] for the
//! library of whatever signs the transaction, which lays it in without
//! knowing this crate.
//!
//! This crate authorizes nothing and signs nothing, and it knows no
//! sigscheme. It holds the two scripts, their outputs and how each is
//! opened.
//!
//! Experimental research code. See `README.md`.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, state};
pub use kaa_account::{Account, AccountState, Coin, Controller, Kit, Output, Policy, Result, Word};
use kaa_account::{Framework, kcc20::Token};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

/// The two actors, each qualified by its app.
pub const RECOVERABLE: &str = "kaa_policy_recoverable::Policy";
pub const CLOSED: &str = "kaa_policy_closed::Policy";
const RECOVERABLE_CONTRACT: &str = "Policy";
const CLOSED_CONTRACT: &str = "Policy";

/// Where a controller stands beside its account, and where its successor
/// stands then. The account's own script asks for its controller at this
/// input. The controller's script fixes no input index. It puts its
/// successor at the output with the index it is spent at.
pub const BESIDE_ACCOUNT: usize = 1;

/// Every contract source of this package, relative to `contracts/`.
pub const SOURCES: [&str; 2] = ["policy.ag", "closed.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled scripts of this package: two apps with one actor each.
pub struct Scripts {
    /// The recoverable policy.
    pub recoverable: Artifact,
    /// The placeholder that refuses everything.
    pub closed: Artifact,
}

/// Compiled size of each script, with its state left blank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptBytes {
    pub recoverable: usize,
    pub closed: usize,
}

impl Scripts {
    /// Compile `contracts/`. The compiler writes the artifacts and their
    /// generated Silverscript under `out`.
    pub fn compile(out: &Path) -> Result<Self> {
        Self::compile_from(&root().join("contracts"), out)
    }

    /// Compile the contracts in the directory `sources`, laid out as
    /// `contracts/` is.
    pub fn compile_from(sources: &Path, out: &Path) -> Result<Self> {
        Ok(Self {
            recoverable: argent::build_file(sources.join("policy.ag"), out.join("policy"))?,
            closed: argent::build_file(sources.join("closed.ag"), out.join("closed"))?,
        })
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
        vec![&self.recoverable, &self.closed]
    }

    /// A kit over the framework, these scripts and the given apps: the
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

    /// Compiled size of each script, with its state left blank.
    pub fn script_bytes(&self) -> Result<ScriptBytes> {
        let size = |artifact: &Artifact, contract: &str| -> Result<usize> {
            Ok(artifact.sil_abi.contracts.get(contract).ok_or_else(|| format!("missing {contract} contract"))?.compiled.bytecode.len())
        };
        Ok(ScriptBytes { recoverable: size(&self.recoverable, RECOVERABLE_CONTRACT)?, closed: size(&self.closed, CLOSED_CONTRACT)? })
    }
}

// ---------------------------------------------------------------------------
// The recoverable policy
// ---------------------------------------------------------------------------

/// What a recoverable policy holds: the two controllers it names.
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
    /// transaction with this controller in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { spend: self.spend.as_bytes(), recovery: self.recovery.as_bytes() }
    }

    /// Whether the names can be two controllers of the controller with
    /// covenant ID `id`. The script holds whatever 32 bytes it is given.
    /// A path that names zero is never taken, because no input counts as
    /// an input of covenant zero. One output in both slots opens both
    /// paths with what was meant to open one. The controller's own ID
    /// opens its path to anybody, because the controller is always among
    /// the inputs when it is spent.
    pub fn check(&self, id: Hash) -> Result<()> {
        if self.spend == Hash::default() || self.recovery == Hash::default() {
            return Err("a recoverable policy names two nonzero covenant IDs".into());
        }
        if self.spend == self.recovery {
            return Err("the spend controller and the recovery controller are two outputs".into());
        }
        if self.spend == id || self.recovery == id {
            return Err("a recoverable policy does not name itself".into());
        }
        Ok(())
    }
}

/// The live output of one recoverable policy: what an account names, or
/// what another recoverable policy names for its recovery path.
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
    const WHAT: &'static str = "recoverable policy";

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
    /// The signature script that takes the spend path of a controller
    /// holding `state`. It holds nothing: the path asks for the spend
    /// controller among the inputs, and that controller decides.
    pub fn unlock_spend(kit: &Kit<'_>, state: &RecoverableState) -> Result<Vec<u8>> {
        kit.unlock(RECOVERABLE, state.artifact(), "spend", &[])
    }

    /// The signature script that takes the recovery path of a controller
    /// holding `state` and leaves it holding `next`. It holds no secret:
    /// the path asks for the recovery controller among the inputs, and
    /// that controller decides.
    pub fn unlock_recovery(kit: &Kit<'_>, state: &RecoverableState, next: &RecoverableState) -> Result<Vec<u8>> {
        let args = [ArtifactValue::Bytes(next.spend.as_bytes().to_vec()), ArtifactValue::Bytes(next.recovery.as_bytes().to_vec())];
        kit.unlock(RECOVERABLE, state.artifact(), "recover", &args)
    }

    /// This controller as a policy on its spend path: spent beside its
    /// spend controller and returned as it is. For the library of
    /// whatever signs the transaction, which lays the policy in. The path
    /// asks that the input right before it come back as it was, so the
    /// policy says so: [`Policy::holds_input_before`].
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

    /// This controller as a policy on its recovery path: spent beside its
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

// ---------------------------------------------------------------------------
// The placeholder
// ---------------------------------------------------------------------------

/// What a placeholder holds: a tag that nothing reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClosedState {
    pub tag: Word,
}

impl ClosedState {
    /// The state as the Argent runtime takes it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { tag: self.tag }
    }
}

/// The live output of one placeholder. Its script refuses every
/// transaction, so the output never moves and holds its value for good.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Closed {
    /// Its covenant ID: what a controller names for the path it closes.
    pub id: Hash,
    pub coin: Coin,
    pub state: ClosedState,
}

impl Controller for Closed {
    type State = ClosedState;
    const ACTOR: &'static str = CLOSED;
    const WHAT: &'static str = "placeholder";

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
    /// The only signature script a placeholder has. Its script refuses
    /// it: this exists so that a test can show that.
    pub fn unlock(kit: &Kit<'_>, state: &ClosedState) -> Result<Vec<u8>> {
        kit.unlock(CLOSED, state.artifact(), "never", &[])
    }
}
