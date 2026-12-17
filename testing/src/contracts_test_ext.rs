//! What a test asks of a controller's Argent sources.

use std::path::Path;

use argent_runtime::Artifact;
use kaa_devkit_argent::Contracts;
use kaa_devkit_wallet::Result;

/// What a test asks of a crate's [`Contracts`].
pub trait ContractsTestExt {
    /// Copy the sources into `work` after passing each, with its name, through `edit`, and compile
    /// the copy: another script than the crate ships.
    fn compile_edited(
        &self,
        work: &Path,
        edit: impl Fn(&str, String) -> Result<String>,
    ) -> Result<Artifact>;
}

impl ContractsTestExt for Contracts {
    fn compile_edited(
        &self,
        work: &Path,
        edit: impl Fn(&str, String) -> Result<String>,
    ) -> Result<Artifact> {
        let contracts = work.join("contracts");
        std::fs::create_dir_all(&contracts)?;
        for name in self.sources {
            let source = std::fs::read_to_string(Path::new(self.folder).join(name))?;
            std::fs::write(contracts.join(name), edit(name, source)?)?;
        }
        let app = self.sources.first().ok_or("a crate's contracts name their app")?;
        let name = Path::new(app).file_stem().ok_or("an app's source has a file name")?;
        Ok(argent::build_file(contracts.join(app), work.join("build").join(name))?)
    }
}
