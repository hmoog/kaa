//! The script of this crate, compiled, its output and how it is
//! opened.
//!
//! An [`Ots`] holds the guard of a chain of one-time keys and is spent by
//! one signature of the next key over the whole transaction. It is a
//! sigscheme: it names no other controller. An account names it directly,
//! or a policy does.

use std::{collections::BTreeMap, path::Path};

use argent_runtime::{Artifact, ArtifactValue, state};
use kaa_account::{Coin, Framework, Result, Word};
use kaa_devkit_argent::{Controller, Kit, kcc20::Token};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::{message::helper_signature, ots::Signature};

/// The actor, qualified by its app.
pub const OTS: &str = "kaa_sigscheme_ots::SigScheme";
const OTS_CONTRACT: &str = "SigScheme";

/// Every contract source of this crate, relative to `contracts/`.
/// `sigscheme.ag` imports `ots.ag`, the verifier, for its two helpers, and
/// writes the tagged hashes and the body of the verifier out itself.
pub const SOURCES: [&str; 2] = ["sigscheme.ag", "ots.ag"];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The compiled script of this crate: one app with one actor.
pub struct Scripts {
    /// The one-time-signature sigscheme.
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
    fn compile_from(sources: &Path, out: &Path) -> Result<Self> {
        Ok(Self { ots: argent::build_file(sources.join("sigscheme.ag"), out.join("sigscheme"))? })
    }

    /// Copy the contract sources into `work` after passing each through
    /// `edit`, and compile the copy. Tests use this to remove one rule and
    /// show what it stops.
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
        vec![&self.ots]
    }

    /// A kit over the framework, this script and the given apps: the
    /// policies that stand between an account and this sigscheme, and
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
        Ok(self.ots.sil_abi.contracts.get(OTS_CONTRACT).ok_or("missing SigScheme contract")?.compiled.bytecode.len())
    }
}

// ---------------------------------------------------------------------------
// The one-time-signature sigscheme
// ---------------------------------------------------------------------------

/// What a one-time-signature sigscheme holds: the guard of its key chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OtsState {
    /// `link(previous guard, next one-time public key)`
    /// ([`crate::ots::link`]). The chain's last key commits to a zero
    /// predecessor.
    pub guard: Word,
}

impl OtsState {
    /// The state as the Argent runtime takes it, for code that builds a
    /// transaction with this sigscheme in it.
    pub fn artifact(&self) -> BTreeMap<String, ArtifactValue> {
        state! { guard: self.guard }
    }

    /// Whether the guard can be one. A script holds whatever 32 bytes it is
    /// given.
    pub fn check(&self) -> Result<()> {
        if self.guard == [0; 32] {
            return Err("a one-time-signature sigscheme needs a nonzero guard".into());
        }
        Ok(())
    }
}

/// The live output of one one-time-signature sigscheme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ots {
    /// Its covenant ID: what an account names, or a policy.
    pub id: Hash,
    pub coin: Coin,
    pub state: OtsState,
}

impl Controller for Ots {
    type State = OtsState;
    const ACTOR: &'static str = OTS;
    const WHAT: &'static str = "one-time-signature sigscheme";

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

impl Ots {
    /// The signature script that spends a sigscheme holding `state` with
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
        Self::unlock_presenting(kit, state, account_input, previous, signature, m, &helper_signature(&m))
    }

    /// As [`Ots::unlock`], with `helper` in the place of the helper
    /// signature. Tests use it to present a wrong one. Only with the
    /// feature `test-hooks`, which only the tests turn on.
    #[cfg(feature = "test-hooks")]
    pub fn unlock_with_helper(
        kit: &Kit<'_>,
        state: &OtsState,
        account_input: usize,
        previous: Word,
        signature: &Signature,
        m: Word,
        helper: &[u8],
    ) -> Result<Vec<u8>> {
        Self::unlock_presenting(kit, state, account_input, previous, signature, m, helper)
    }

    /// The witness of [`Ots::unlock`], presenting `helper` as the helper
    /// signature.
    fn unlock_presenting(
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
        kit.unlock(OTS, state.artifact(), "authorize", &args)
    }
}
