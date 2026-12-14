//! The Argent sources of a controller's crate.

use std::path::Path;

use kaa_devkit_wallet::Result;

use crate::Compiled;

/// The Argent sources of a controller's crate: the folder they are in, each source, the app first,
/// and the contract of the app that is the controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contracts {
    /// The folder of the sources, the crate's `contracts/`, as an absolute path.
    pub folder: &'static str,
    /// Every source, relative to [`Contracts::folder`]: the app first, then what it imports.
    pub sources: &'static [&'static str],
    /// The contract of the app that is the controller.
    pub contract: &'static str,
}

impl Contracts {
    /// Compile the app. The compiler writes the artifact and its generated Silverscript under
    /// `out`, in a folder named after the app's source.
    pub fn compile(&self, out: &Path) -> Result<Compiled> {
        self.compile_from(Path::new(self.folder), out)
    }

    /// Copy the sources into `work` after passing each through `edit`, and compile the copy. Tests
    /// use this to remove one rule and show what it stops. A copy is another script: whatever is
    /// opened with it is not a controller of the crate.
    ///
    /// Only with the feature `test-hooks`, which only the tests turn on.
    #[cfg(feature = "test-hooks")]
    pub fn compile_edited(
        &self,
        work: &Path,
        edit: impl Fn(&str, String) -> Result<String>,
    ) -> Result<Compiled> {
        let contracts = work.join("contracts");
        std::fs::create_dir_all(&contracts)?;
        for name in self.sources {
            let source = std::fs::read_to_string(Path::new(self.folder).join(name))?;
            std::fs::write(contracts.join(name), edit(name, source)?)?;
        }
        self.compile_from(&contracts, &work.join("build"))
    }

    /// Compile the app of the sources in `folder`, laid out as [`Contracts::folder`] is.
    fn compile_from(&self, folder: &Path, out: &Path) -> Result<Compiled> {
        let app = self.sources.first().ok_or("a crate's contracts name their app")?;
        let name = Path::new(app).file_stem().ok_or("an app's source has a file name")?;
        Ok(Compiled {
            artifact: argent::build_file(folder.join(app), out.join(name))?,
            contract: self.contract,
        })
    }
}
