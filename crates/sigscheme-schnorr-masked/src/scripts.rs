//! The script of this crate, compiled.

use std::path::Path;

use argent_runtime::Artifact;
use kaa_devkit_argent::{Kit, Result, kcc20::Token};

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
    pub fn compile_edited(
        work: &Path,
        edit: impl Fn(&str, String) -> Result<String>,
    ) -> Result<Self> {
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

    /// A kit over this script and the given apps: the
    /// controllers that stand between an account and this one, and
    /// whatever else a transaction of the account may contain.
    pub fn kit<'a>(&'a self, others: &[&'a Artifact]) -> Result<Kit<'a>> {
        self.kit_holding(others, &[])
    }

    /// As [`Scripts::kit`], for a wallet that also moves tokens of these
    /// KCC-20 programs.
    pub fn kit_holding<'a>(
        &'a self,
        others: &[&'a Artifact],
        tokens: &[&'a Token],
    ) -> Result<Kit<'a>> {
        let mut apps = self.apps();
        apps.extend_from_slice(others);
        Kit::holding(&apps, tokens)
    }

    /// Compiled size of the script, with its state left blank.
    pub fn script_bytes(&self) -> Result<usize> {
        Ok(self
            .masked
            .sil_abi
            .contracts
            .get(CONTRACT)
            .ok_or("missing SigScheme contract")?
            .compiled
            .bytecode
            .len())
    }
}
