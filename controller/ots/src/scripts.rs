//! The script of this package, compiled, its output and how it is
//! opened.
//!
//! An [`OtsController`] holds the head of a chain of one-time keys and is
//! spent by one signature of the next key over the whole transaction. It
//! is an endpoint: it names no other controller. An account names it
//! directly, or a controller that holds no key does.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use kaa_account::{
    Account, Coin, Framework, Kit, Output, Result, Word, check_live, continued, framework::entry_witness,
    genesis::verify_singleton_genesis, kcc20::Token,
};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction},
};
use kaspa_ots_chain::ots::Signature;
use serde::{Deserialize, Serialize};

use crate::message::Bounds;

/// The actor, qualified by its app.
pub const OTS_CONTROLLER: &str = "kaa_controller_ots::OtsController";
const OTS_CONTRACT: &str = "OtsController";

/// Every contract source of this package, relative to `contracts/`.
/// `ots_controller.ag` imports `effects.ag` and kaspa-ots-chain's
/// verifier.
pub const SOURCES: [&str; 2] = ["ots_controller.ag", "effects.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this package: one app with one actor.
pub struct Scripts {
    /// The one-time-signature controller.
    pub ots: Artifact,
    /// The loop bounds it was compiled with.
    pub bounds: Bounds,
}

impl Scripts {
    /// Compile `contracts/`. The compiler writes the artifact and its
    /// generated Silverscript under `out`.
    pub fn compile(out: &Path) -> Result<Self> {
        Self::compile_from(&root().join("contracts"), out, Bounds::SHIPPED)
    }

    /// Compile the contracts in the directory `sources`, laid out as
    /// `contracts/` is and holding `bounds`.
    pub fn compile_from(sources: &Path, out: &Path, bounds: Bounds) -> Result<Self> {
        Ok(Self { ots: argent::build_file(sources.join("ots_controller.ag"), out.join("ots_controller"))?, bounds })
    }

    /// Copy the contract sources into `work`, laid out as the imports
    /// expect, after passing each through `edit`. Returns the compiled
    /// result, which claims the shipped bounds. Tests use this to remove
    /// one rule and show what it stops.
    pub fn compile_edited(work: &Path, edit: impl Fn(&str, String) -> Result<String>) -> Result<Self> {
        Self::compile_copy(work, Bounds::SHIPPED, edit)
    }

    /// Compile a copy with other loop bounds. That is another script, so
    /// its outputs are another kind of controller.
    pub fn compile_with_bounds(bounds: Bounds, work: &Path) -> Result<Self> {
        let shipped = Bounds::SHIPPED;
        let line = |name: &str, value: usize| format!("const int {name} = {value};");
        let rows = [("MAX_INPUTS", shipped.inputs, bounds.inputs), ("MAX_OUTPUTS", shipped.outputs, bounds.outputs)];
        Self::compile_copy(work, bounds, |name, mut source| {
            if name != "effects.ag" {
                return Ok(source);
            }
            for (constant, from, to) in rows {
                if source.matches(&line(constant, from)).count() != 1 {
                    return Err(format!("effects.ag does not hold the shipped {constant}").into());
                }
                source = source.replace(&line(constant, from), &line(constant, to));
            }
            Ok(source)
        })
    }

    fn compile_copy(work: &Path, bounds: Bounds, edit: impl Fn(&str, String) -> Result<String>) -> Result<Self> {
        let contracts = work.join("controller/ots/contracts");
        let upstream = work.join("upstream/kaspa-ots-chain/contracts");
        std::fs::create_dir_all(&contracts)?;
        std::fs::create_dir_all(&upstream)?;
        std::fs::copy(root().join("../../upstream/kaspa-ots-chain/contracts/ots.ag"), upstream.join("ots.ag"))?;
        for name in SOURCES {
            let source = std::fs::read_to_string(root().join("contracts").join(name))?;
            std::fs::write(contracts.join(name), edit(name, source)?)?;
        }
        Self::compile_from(&contracts, &work.join("build"), bounds)
    }

    /// The app, for a kit that somebody else assembles.
    pub fn app(&self) -> &Artifact {
        &self.ots
    }

    /// A kit over the framework, this script and the given apps: the
    /// controllers that stand between an account and this one, and
    /// whatever else a transaction of the account may contain.
    pub fn kit<'a>(&'a self, framework: &'a Framework, others: &[&'a Artifact]) -> Result<OtsKit<'a>> {
        self.kit_holding(framework, others, &[])
    }

    /// As [`Scripts::kit`], for a wallet that also moves tokens of these
    /// KCC-20 programs.
    pub fn kit_holding<'a>(&'a self, framework: &'a Framework, others: &[&'a Artifact], tokens: &[&'a Token]) -> Result<OtsKit<'a>> {
        let mut apps = vec![&self.ots];
        apps.extend_from_slice(others);
        Ok(OtsKit { kit: framework.kit_holding(&apps, tokens)?, scripts: self })
    }

    /// Compiled size of the script, with its state left blank.
    pub fn script_bytes(&self) -> Result<usize> {
        Ok(self.ots.sil_abi.contracts.get(OTS_CONTRACT).ok_or("missing OtsController contract")?.compiled.bytecode.len())
    }
}

/// The framework's kit with this script in it.
pub struct OtsKit<'a> {
    kit: Kit<'a>,
    scripts: &'a Scripts,
}

impl<'a> std::ops::Deref for OtsKit<'a> {
    type Target = Kit<'a>;
    fn deref(&self) -> &Self::Target {
        &self.kit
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
    pub(crate) fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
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

impl OtsController {
    /// Whether this is the live output it claims to be.
    pub fn check(&self, kit: &OtsKit<'_>) -> Result<()> {
        check_live(&self.coin, self.id, &kit.ots_controller_script(&self.state)?, "one-time-signature controller")
    }

    /// As [`OtsController::check`], and whether `account` names it.
    pub fn check_named_by(&self, kit: &OtsKit<'_>, account: &Account) -> Result<()> {
        self.check(kit)?;
        if account.state.controller != self.id.as_bytes() {
            return Err("the account does not name this controller".into());
        }
        Ok(())
    }

    /// The controller after a transaction it signed at input `index`,
    /// which leaves it holding `next`. Its script puts the successor at
    /// the output of the same index.
    pub fn successor(&self, next: &OtsState, tx: &Transaction, index: usize) -> Result<OtsController> {
        Ok(OtsController { id: self.id, coin: continued(tx, index, self.id, "one-time-signature controller")?, state: *next })
    }
}

// ---------------------------------------------------------------------------
// Script, witness and opening
// ---------------------------------------------------------------------------

impl OtsKit<'_> {
    /// The loop bounds of the compiled script.
    pub fn bounds(&self) -> &Bounds {
        &self.scripts.bounds
    }

    /// The P2SH script of a one-time-signature controller holding `state`.
    pub fn ots_controller_script(&self, state: &OtsState) -> Result<ScriptPublicKey> {
        self.actor_script(OTS_CONTROLLER, state.artifact())
    }

    /// The signature script that spends a controller holding `state` with
    /// `signature` and leaves it holding the guard `previous`. This is the
    /// direct form of what [`crate::Spend`] builds through the Argent
    /// runtime.
    pub fn ots_controller_unlock(&self, state: &OtsState, previous: Word, signature: &Signature) -> Result<Vec<u8>> {
        let args = [
            ArtifactValue::Bytes(previous.to_vec()),
            ArtifactValue::Bytes(signature.salt.to_vec()),
            ArtifactValue::Bytes(signature.proof.clone()),
        ];
        entry_witness(&self.scripts.ots, OTS_CONTRACT, state.artifact(), "authorize", &args)
    }

    /// Fund a new one-time-signature controller. `funding` is input 0 and
    /// authorizes the single output, which is output 0. `change` outputs
    /// follow it.
    ///
    /// It names nobody. Open it before the account or the controller
    /// that will name it, which needs its covenant ID.
    pub fn ots_controller_genesis(
        &self,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &OtsState,
        reserve: u64,
        change: &[Output],
    ) -> Result<Transaction> {
        initial.check()?;
        self.launch(funding, unlock, OTS_CONTROLLER, initial.artifact(), reserve, change)
    }
}

/// Verify the singleton one-time-signature controller in an accepted
/// funding transaction and return it with its covenant ID.
///
/// "This output verifies one-time signatures of this chain" means exactly
/// that this check passed: the lineage starts with one output, and that
/// output holds the script with `state`. Every later output of the lineage
/// holds the same script, because its one entry returns one successor of
/// itself.
///
/// The caller must separately establish that the transaction was accepted
/// on the intended network.
pub fn verify_ots_controller_genesis(tx: &Transaction, kit: &OtsKit<'_>, state: &OtsState) -> Result<OtsController> {
    state.check()?;
    let (id, coin) = verify_singleton_genesis(tx, &kit.ots_controller_script(state)?, "one-time-signature controller")?;
    Ok(OtsController { id, coin, state: *state })
}
