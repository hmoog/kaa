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
    /// The folder of the sources, the crate's `contracts/`, as an absolute path.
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

    /// Copy the sources into `work` after passing each, with its name, through `edit`, and compile
    /// the copy: another script than the crate ships.
    pub fn compile_edited(&self, work: &Path, edit: impl Fn(&str, String) -> String) -> Artifact {
        let contracts = work.join("contracts");
        fs::create_dir_all(&contracts).unwrap();
        for name in self.sources {
            let source = fs::read_to_string(Path::new(self.folder).join(name)).unwrap();
            fs::write(contracts.join(name), edit(name, source)).unwrap();
        }
        let out = self.written(&work.join("build"));
        argent::build_file(contracts.join(self.sources[0]), out).unwrap()
    }

    /// The folder under `out` that the compiler writes the app to: the one named after the app's
    /// source.
    pub fn written(&self, out: &Path) -> PathBuf {
        out.join(Path::new(self.sources[0]).file_stem().unwrap())
    }
}
