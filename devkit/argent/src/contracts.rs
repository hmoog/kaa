//! The Argent sources of a controller's crate.

use std::path::Path;

use argent_runtime::Artifact;
use kaa_devkit_wallet::Result;

/// The Argent sources of a controller's crate: the folder they are in and each source, the app
/// first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contracts {
    /// The folder of the sources, the crate's `contracts/`, as an absolute path.
    pub folder: &'static str,
    /// Every source, relative to [`Contracts::folder`]: the app first.
    pub sources: &'static [&'static str],
}

impl Contracts {
    /// Compile the app. The compiler writes the artifact and its generated Silverscript under
    /// `out`, in a folder named after the app's source.
    pub fn compile(&self, out: &Path) -> Result<Artifact> {
        let app = self.sources.first().ok_or("a crate's contracts name their app")?;
        let name = Path::new(app).file_stem().ok_or("an app's source has a file name")?;
        Ok(argent::build_file(Path::new(self.folder).join(app), out.join(name))?)
    }
}
