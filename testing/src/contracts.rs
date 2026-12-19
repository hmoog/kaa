//! The Argent sources of a controller's crate, for a test that compiles them.

use std::{
    fs,
    path::{Path, PathBuf},
};

use argent_runtime::Artifact;

/// The Argent sources of a controller's crate: the folder they are in and each source, the app
/// first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contracts {
    /// The folder of the sources, as an absolute path.
    pub folder: &'static str,
    /// Every source, relative to [`Contracts::folder`]: the app first.
    pub sources: &'static [&'static str],
}

impl Contracts {
    /// Compile the app. The compiler writes the artifact and its generated Silverscript under `out`
    /// ([`Contracts::written`]).
    pub fn compile(&self, out: &Path) -> Artifact {
        let folder = fs::canonicalize(self.folder).unwrap();
        argent::build_file(folder.join(self.sources[0]), self.written(out)).unwrap()
    }

    /// The folder under `out` that the compiler writes the app to: the one named after the app's
    /// source.
    pub fn written(&self, out: &Path) -> PathBuf {
        out.join(Path::new(self.sources[0]).file_stem().unwrap())
    }
}
