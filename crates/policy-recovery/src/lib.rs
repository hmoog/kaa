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
//! Either slot takes a sigscheme or another recovery policy, which gives
//! chains of recovery. The recovery slot may also name no recovery
//! controller ([`Recovery`]): not yet, and then it holds the spend
//! controller's ID, which opens both paths, or never, and then it holds
//! zero, which opens nothing.
//! [`Recoverable::spend_policy`] and [`Recoverable::recovery_policy`] hand
//! it out as a [`Policy`] for the spend builder of kaa-account, which the
//! library of whatever signs uses.
//!
//! This crate approves nothing, signs nothing and knows no sigscheme.
//! Experimental research code: see `README.md`.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, state};
use kaa_account::Framework;
pub use kaa_account::{Account, AccountState, Coin, Result, Word};
use kaa_devkit_argent::kcc20::Token;
pub use kaa_devkit_argent::{Controller, Kit, Output, Policy};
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

/// Every contract source of this crate, relative to `contracts/`.
pub const SOURCES: [&str; 1] = ["policy.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this crate: one app with one actor.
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
    fn compile_from(sources: &Path, out: &Path) -> Result<Self> {
        Ok(Self { recoverable: argent::build_file(sources.join("policy.ag"), out.join("policy"))? })
    }

    /// Copy the contract sources into `work` after passing each through
    /// `edit`, and compile the copy. Tests use this to remove one rule and
    /// show what it stops. A copy is another script: whatever is opened
    /// with it is not a recovery policy.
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
        Kit::holding(framework, &apps, tokens)
    }

    /// Compiled size of the script, with its state left blank.
    pub fn script_bytes(&self) -> Result<usize> {
        Ok(self.recoverable.sil_abi.contracts.get(RECOVERABLE_CONTRACT).ok_or("missing Policy contract")?.compiled.bytecode.len())
    }
}

// ---------------------------------------------------------------------------
// The recovery policy
// ---------------------------------------------------------------------------

/// What a recovery policy names in its recovery slot. The script holds a
/// covenant ID there and asks for an input that carries it, so the three
/// names differ only in which ID the slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Recovery {
    /// The recovery controller with this covenant ID: a sigscheme, or a
    /// recovery policy one level down.
    Controller(Hash),
    /// No recovery controller yet. The slot holds the spend controller's
    /// ID, so the spend controller opens the recovery path as well, and
    /// may name a recovery controller later. Until then it holds the
    /// account completely: through the recovery path it may also move the
    /// account or close it.
    NotYet,
    /// No recovery controller, ever. The slot holds zero, and no input
    /// carries covenant ID zero, an ordinary coin included, so the
    /// recovery path never opens and the names never change.
    Never,
}

/// What a recovery policy holds: the two controllers it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoverableState {
    /// The covenant ID of the spend controller.
    pub spend: Hash,
    /// The recovery controller, if any.
    pub recovery: Recovery,
}

impl RecoverableState {
    /// The covenant ID the recovery slot holds.
    pub fn recovery_id(&self) -> Hash {
        match self.recovery {
            Recovery::Controller(id) => id,
            Recovery::NotYet => self.spend,
            Recovery::Never => Hash::default(),
        }
    }

    /// The controller that opens the recovery path: the recovery
    /// controller, or the spend controller while there is none yet. `None`
    /// when the path never opens.
    pub fn recoverer(&self) -> Option<Hash> {
        match self.recovery {
            Recovery::Never => None,
            _ => Some(self.recovery_id()),
        }
    }

    /// The controllers the policy names: the spend controller, and the
    /// recovery controller if it is another output.
    pub fn named(&self) -> Vec<Hash> {
        match self.recovery {
            Recovery::Controller(id) => vec![self.spend, id],
            _ => vec![self.spend],
        }
    }

    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this policy in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { spend: self.spend.as_bytes(), recovery: self.recovery_id().as_bytes() }
    }

    /// Whether the names can be the two controllers of the recovery policy
    /// with covenant ID `id`. The script holds whatever 32 bytes it is
    /// given. A spend slot that holds zero closes the spend path, which no
    /// one wants. Zero and the spend controller's ID in the recovery slot
    /// have their own names, so neither is named by accident. The policy's
    /// own ID opens its path to anybody, because the policy is always among
    /// the inputs when it is spent.
    pub fn check(&self, id: Hash) -> Result<()> {
        if self.spend == Hash::default() {
            return Err("the spend controller of a recovery policy has a nonzero covenant ID".into());
        }
        if let Recovery::Controller(recovery) = self.recovery {
            if recovery == Hash::default() {
                return Err("a recovery controller has a nonzero covenant ID: Recovery::Never names none".into());
            }
            if recovery == self.spend {
                return Err("the spend controller and the recovery controller are two outputs: Recovery::NotYet leaves recovery to the spend controller".into());
            }
        }
        if self.named().contains(&id) {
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
        let args =
            [ArtifactValue::Bytes(next.spend.as_bytes().to_vec()), ArtifactValue::Bytes(next.recovery_id().as_bytes().to_vec())];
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
            names: self.state.named(),
        })
    }

    /// This recovery policy on its recovery path: spent beside its
    /// recovery controller, or beside its spend controller while it names
    /// no recovery controller yet, and returned naming `next`. Refused if
    /// [`RecoverableState::check`] refuses `next`, and for a policy whose
    /// recovery path never opens.
    pub fn recovery_policy(&self, kit: &Kit<'_>, next: &RecoverableState) -> Result<Policy> {
        self.check(kit)?;
        next.check(self.id)?;
        let recoverer = self.state.recoverer().ok_or("the recovery path of this recovery policy never opens")?;
        Ok(Policy {
            id: self.id,
            coin: self.coin.clone(),
            unlock: Self::unlock_recovery(kit, &self.state, next)?,
            script: Self::script(kit, next)?,
            holds_input_before: false,
            asks_for: Some(recoverer),
            names: next.named(),
        })
    }
}
