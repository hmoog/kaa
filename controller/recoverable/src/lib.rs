//! kaa-controller-recoverable: a controller for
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
//! either: a controller that verifies a signature, the [`Closed`]
//! placeholder, which refuses every transaction, or another controller of
//! this script. The script fixes no input index, so controllers of this
//! script nest: a recovery controller can have a recovery controller of
//! its own.
//!
//! In kaa-account's words the controller is a *step*: it stands between
//! the account and an *endpoint*, a controller that names nobody and
//! decides by itself. [`Recoverable::spend_step`] and
//! [`Recoverable::recovery_step`] hand it out as a [`Step`] for the
//! library of whatever signs the transaction, which lays it in without
//! knowing this crate.
//!
//! This crate authorizes nothing and signs nothing, and it knows no
//! endpoint that checks a signature. It holds the two scripts, their
//! outputs and how each is opened.
//!
//! Experimental research code. See `README.md`.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use kaa_account::{
    Account, Coin, Framework, Kit, Output, Result, Step, Word, check_live, continued, framework::entry_witness,
    genesis::verify_singleton_genesis, kcc20::Token,
};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction},
};
use serde::{Deserialize, Serialize};

/// The two actors, each qualified by its app.
pub const RECOVERABLE: &str = "kaa_controller_recoverable::Recoverable";
pub const CLOSED: &str = "kaa_controller_closed::Closed";
const RECOVERABLE_CONTRACT: &str = "Recoverable";
const CLOSED_CONTRACT: &str = "Closed";

/// Where a controller stands beside its account, and where its successor
/// stands then. The account's own script asks for its controller at this
/// input. The controller's script fixes no input index. It puts its
/// successor at the output with the index it is spent at.
pub const BESIDE_ACCOUNT: usize = 1;

/// Every contract source of this package, relative to `contracts/`.
pub const SOURCES: [&str; 2] = ["recoverable.ag", "closed.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled scripts of this package: two apps with one actor each.
pub struct Scripts {
    /// The recoverable controller.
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
            recoverable: argent::build_file(sources.join("recoverable.ag"), out.join("recoverable"))?,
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

    /// The two apps, for a kit that somebody else assembles.
    pub fn apps(&self) -> [&Artifact; 2] {
        [&self.recoverable, &self.closed]
    }

    /// A kit over the framework, these scripts and the given apps: the
    /// controllers that stand in the two slots, and whatever else a
    /// transaction may contain.
    pub fn kit<'a>(&'a self, framework: &'a Framework, others: &[&'a Artifact]) -> Result<RecoverableKit<'a>> {
        self.kit_holding(framework, others, &[])
    }

    /// As [`Scripts::kit`], for a wallet that also moves tokens of these
    /// KCC-20 programs.
    pub fn kit_holding<'a>(
        &'a self,
        framework: &'a Framework,
        others: &[&'a Artifact],
        tokens: &[&'a Token],
    ) -> Result<RecoverableKit<'a>> {
        let mut apps = self.apps().to_vec();
        apps.extend_from_slice(others);
        Ok(RecoverableKit { kit: framework.kit_holding(&apps, tokens)?, scripts: self })
    }

    /// Compiled size of each script, with its state left blank.
    pub fn script_bytes(&self) -> Result<ScriptBytes> {
        let size = |artifact: &Artifact, contract: &str| -> Result<usize> {
            Ok(artifact.sil_abi.contracts.get(contract).ok_or_else(|| format!("missing {contract} contract"))?.compiled.bytecode.len())
        };
        Ok(ScriptBytes { recoverable: size(&self.recoverable, RECOVERABLE_CONTRACT)?, closed: size(&self.closed, CLOSED_CONTRACT)? })
    }
}

/// The framework's kit with these scripts in it.
pub struct RecoverableKit<'a> {
    kit: Kit<'a>,
    scripts: &'a Scripts,
}

impl<'a> std::ops::Deref for RecoverableKit<'a> {
    type Target = Kit<'a>;
    fn deref(&self) -> &Self::Target {
        &self.kit
    }
}

// ---------------------------------------------------------------------------
// The recoverable controller
// ---------------------------------------------------------------------------

/// What a recoverable controller holds: the two controllers it names.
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

    /// Whether both names can be covenant IDs. A script holds whatever 32
    /// bytes it is given, and a path that names zero can never be taken.
    pub fn check(&self) -> Result<()> {
        if self.spend == Hash::default() || self.recovery == Hash::default() {
            return Err("a recoverable controller names two nonzero covenant IDs".into());
        }
        if self.spend == self.recovery {
            return Err("the spend controller and the recovery controller are two outputs".into());
        }
        Ok(())
    }
}

/// The live output of one recoverable controller: what an account names,
/// or what another recoverable controller names for its recovery path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recoverable {
    /// Its covenant ID.
    pub id: Hash,
    pub coin: Coin,
    pub state: RecoverableState,
}

impl Recoverable {
    /// Whether this is the live controller output it claims to be.
    pub fn check(&self, kit: &RecoverableKit<'_>) -> Result<()> {
        check_live(&self.coin, self.id, &kit.recoverable_script(&self.state)?, "controller")
    }

    /// As [`Recoverable::check`], and whether `account` names it.
    pub fn check_named_by(&self, kit: &RecoverableKit<'_>, account: &Account) -> Result<()> {
        self.check(kit)?;
        if account.state.controller != self.id.as_bytes() {
            return Err("the account does not name this controller".into());
        }
        Ok(())
    }

    /// The controller after a transaction that spent it at input `index`
    /// and leaves it holding `next`. Its script puts the successor at the
    /// output of the same index. The spend path leaves the state as it
    /// is.
    pub fn successor(&self, next: &RecoverableState, tx: &Transaction, index: usize) -> Result<Recoverable> {
        Ok(Recoverable { id: self.id, coin: continued(tx, index, self.id, "controller")?, state: *next })
    }

    /// This controller as a step on its spend path: spent beside its
    /// spend controller and returned as it is. For the library of
    /// whatever signs the transaction, which lays the step in.
    pub fn spend_step(&self, kit: &RecoverableKit<'_>) -> Result<Step> {
        self.check(kit)?;
        Ok(Step {
            id: self.id,
            coin: self.coin.clone(),
            unlock: kit.recoverable_unlock_spend(&self.state)?,
            script: self.coin.utxo.script_public_key.clone(),
        })
    }

    /// This controller as a step on its recovery path: spent beside its
    /// recovery controller and returned naming `next`.
    ///
    /// The script would accept the controller's own ID as a name, and the
    /// path that names it would then be open to anybody. This refuses it.
    pub fn recovery_step(&self, kit: &RecoverableKit<'_>, next: &RecoverableState) -> Result<Step> {
        self.check(kit)?;
        next.check()?;
        if next.spend == self.id || next.recovery == self.id {
            return Err("a recoverable controller does not name itself".into());
        }
        Ok(Step {
            id: self.id,
            coin: self.coin.clone(),
            unlock: kit.recoverable_unlock_recovery(&self.state, next)?,
            script: kit.recoverable_script(next)?,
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

impl Closed {
    /// Whether this is the placeholder output it claims to be.
    pub fn check(&self, kit: &RecoverableKit<'_>) -> Result<()> {
        check_live(&self.coin, self.id, &kit.closed_script(&self.state)?, "placeholder")
    }
}

// ---------------------------------------------------------------------------
// Scripts, witnesses and openings
// ---------------------------------------------------------------------------

impl RecoverableKit<'_> {
    /// The P2SH script of a recoverable controller holding `state`.
    pub fn recoverable_script(&self, state: &RecoverableState) -> Result<ScriptPublicKey> {
        self.kit.actor_script(RECOVERABLE, state.artifact())
    }

    /// The P2SH script of a placeholder holding `state`.
    pub fn closed_script(&self, state: &ClosedState) -> Result<ScriptPublicKey> {
        self.kit.actor_script(CLOSED, state.artifact())
    }

    /// The signature script that takes the spend path of a controller
    /// holding `state`. It holds nothing: the path asks for the spend
    /// controller among the inputs, and that controller decides.
    pub fn recoverable_unlock_spend(&self, state: &RecoverableState) -> Result<Vec<u8>> {
        entry_witness(&self.scripts.recoverable, RECOVERABLE_CONTRACT, state.artifact(), "spend", &[])
    }

    /// The signature script that takes the recovery path of a controller
    /// holding `state` and leaves it holding `next`. It holds no secret:
    /// the path asks for the recovery controller among the inputs, and
    /// that controller decides.
    pub fn recoverable_unlock_recovery(&self, state: &RecoverableState, next: &RecoverableState) -> Result<Vec<u8>> {
        let args = [ArtifactValue::Bytes(next.spend.as_bytes().to_vec()), ArtifactValue::Bytes(next.recovery.as_bytes().to_vec())];
        entry_witness(&self.scripts.recoverable, RECOVERABLE_CONTRACT, state.artifact(), "recover", &args)
    }

    /// The only signature script a placeholder has. Its script refuses
    /// it: this exists so that a test can show that.
    pub fn closed_unlock(&self, state: &ClosedState) -> Result<Vec<u8>> {
        entry_witness(&self.scripts.closed, CLOSED_CONTRACT, state.artifact(), "never", &[])
    }

    /// Fund a new recoverable controller that names the two controllers
    /// in `initial`. `funding` is input 0 and authorizes the single
    /// output, which is output 0. `change` outputs follow it.
    ///
    /// A controller does not name the account it serves. Open it before
    /// the account, or the controller, that will name it, and after the
    /// two it names.
    pub fn recoverable_genesis(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &RecoverableState,
        reserve: u64,
        change: &[Output],
    ) -> Result<Transaction> {
        initial.check()?;
        self.kit.launch(funding, unlock, RECOVERABLE, initial.artifact(), reserve, change)
    }

    /// Fund a new placeholder, laid out as
    /// [`RecoverableKit::recoverable_genesis`] lays out its transaction.
    /// `reserve` stays in the output for good.
    pub fn closed_genesis(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &ClosedState,
        reserve: u64,
        change: &[Output],
    ) -> Result<Transaction> {
        self.kit.launch(funding, unlock, CLOSED, initial.artifact(), reserve, change)
    }
}

/// Verify the singleton recoverable controller in an accepted funding
/// transaction and return it with its covenant ID.
///
/// "This controller names these two outputs" means exactly that this
/// check passed: the lineage starts with one output, and that output
/// holds the controller script with `state`. Every later output of the
/// lineage holds the same script, because each of its two entries returns
/// one successor of itself. What the two names lead to is a separate
/// question, answered by the check of each one's own opening.
///
/// The caller must separately establish that the transaction was accepted
/// on the intended network.
pub fn verify_recoverable_genesis(tx: &Transaction, kit: &RecoverableKit<'_>, state: &RecoverableState) -> Result<Recoverable> {
    state.check()?;
    let (id, coin) = verify_singleton_genesis(tx, &kit.recoverable_script(state)?, "controller")?;
    Ok(Recoverable { id, coin, state: *state })
}

/// Verify the singleton placeholder in an accepted funding transaction
/// and return it with its covenant ID.
///
/// "This path is closed" means exactly that this check passed for the
/// output a controller names for it: the lineage starts with one output,
/// and that output holds the placeholder script, which refuses every
/// transaction.
pub fn verify_closed_genesis(tx: &Transaction, kit: &RecoverableKit<'_>, state: &ClosedState) -> Result<Closed> {
    let (id, coin) = verify_singleton_genesis(tx, &kit.closed_script(state)?, "placeholder")?;
    Ok(Closed { id, coin, state: *state })
}
