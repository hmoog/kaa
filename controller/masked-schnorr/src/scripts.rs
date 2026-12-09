//! The script of this package, compiled, its output, its witness and how
//! it is opened.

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
use serde::{Deserialize, Serialize};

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

    /// The app, for a kit that somebody else assembles.
    pub fn app(&self) -> &Artifact {
        &self.masked
    }

    /// A kit over the framework, this script and the given apps: the
    /// controllers that stand between an account and this one, and
    /// whatever else a transaction of the account may contain.
    pub fn kit<'a>(&'a self, framework: &'a Framework, others: &[&'a Artifact]) -> Result<MaskedSchnorrKit<'a>> {
        let mut apps = vec![&self.masked];
        apps.extend_from_slice(others);
        Ok(MaskedSchnorrKit { kit: framework.kit(&apps)?, scripts: self })
    }

    /// Compiled size of the script, with its state left blank.
    pub fn script_bytes(&self) -> Result<usize> {
        Ok(self.masked.sil_abi.contracts.get(CONTRACT).ok_or("missing MaskedSchnorrController contract")?.compiled.bytecode.len())
    }
}

/// The framework's kit with this script in it.
pub struct MaskedSchnorrKit<'a> {
    kit: Kit<'a>,
    scripts: &'a Scripts,
}

impl<'a> std::ops::Deref for MaskedSchnorrKit<'a> {
    type Target = Kit<'a>;
    fn deref(&self) -> &Self::Target {
        &self.kit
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

impl MaskedSchnorrController {
    /// Whether this is the live output it claims to be.
    pub fn check(&self, kit: &MaskedSchnorrKit<'_>) -> Result<()> {
        check_live(&self.coin, self.id, &kit.controller_script(&self.state)?, "masked Schnorr controller")
    }

    /// As [`MaskedSchnorrController::check`], and whether `account` names
    /// it.
    pub fn check_named_by(&self, kit: &MaskedSchnorrKit<'_>, account: &Account) -> Result<()> {
        self.check(kit)?;
        if account.state.controller != self.id.as_bytes() {
            return Err("the account does not name this controller".into());
        }
        Ok(())
    }

    /// The controller after a transaction that spent it at input `index`
    /// and leaves it holding `next`. Its script puts the successor at the
    /// output of the same index.
    pub fn successor(&self, next: &MaskedSchnorrState, tx: &Transaction, index: usize) -> Result<MaskedSchnorrController> {
        Ok(MaskedSchnorrController { id: self.id, coin: continued(tx, index, self.id, "masked Schnorr controller")?, state: *next })
    }
}

// ---------------------------------------------------------------------------
// Script, witness and opening
// ---------------------------------------------------------------------------

impl MaskedSchnorrKit<'_> {
    /// The P2SH script of a masked Schnorr controller holding `state`.
    pub fn controller_script(&self, state: &MaskedSchnorrState) -> Result<ScriptPublicKey> {
        self.actor_script(MASKED_SCHNORR_CONTROLLER, state.artifact())
    }

    /// The signature script that spends a controller holding `state` with
    /// the x-only public key `key`, `signature` by it, and leaves it
    /// holding `next`. This is the direct form of what [`crate::Spend`]
    /// builds through the Argent runtime.
    pub fn controller_unlock(
        &self,
        state: &MaskedSchnorrState,
        key: &Word,
        signature: &[u8; 64],
        next: &MaskedSchnorrState,
    ) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(key.to_vec()),
            ArtifactValue::Bytes(signature.to_vec()),
            ArtifactValue::Bytes(next.commitment.to_vec()),
        ];
        entry_witness(&self.scripts.masked, CONTRACT, state.artifact(), "authorize", &args)
    }

    /// Fund a new masked Schnorr controller. `funding` is input 0 and
    /// authorizes the single output, which is output 0. `change` outputs
    /// follow it.
    ///
    /// It names nobody. Open it before the account or the controller that
    /// will name it, which needs its covenant ID.
    pub fn controller_genesis(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &MaskedSchnorrState,
        reserve: u64,
        change: &[Output],
    ) -> Result<Transaction> {
        self.launch(funding, unlock, MASKED_SCHNORR_CONTROLLER, initial.artifact(), reserve, change)
    }
}

/// Verify the singleton masked Schnorr controller in an accepted funding
/// transaction and return it with its covenant ID.
///
/// "This output is spent by the key `state` commits to" means exactly that
/// this check passed: the lineage starts with one output, and that output
/// holds the script with `state`. Every later output of the lineage holds
/// the same script, because its one entry returns one successor of
/// itself.
///
/// The caller must separately establish that the transaction was accepted
/// on the intended network.
pub fn verify_controller_genesis(
    tx: &Transaction,
    kit: &MaskedSchnorrKit<'_>,
    state: &MaskedSchnorrState,
) -> Result<MaskedSchnorrController> {
    let (id, coin) = verify_singleton_genesis(tx, &kit.controller_script(state)?, "masked Schnorr controller")?;
    Ok(MaskedSchnorrController { id, coin, state: *state })
}
