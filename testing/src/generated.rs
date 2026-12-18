//! What a controller's crate checks in of the compiler's output: the Silverscript, for a reader,
//! and the artifact, which the crate ships.

use std::{fs, path::Path};

use argent_runtime::Artifact;

use crate::Contracts;

/// Assert that the folder `generated` beside the sources of `contracts` holds what the compiler
/// writes for them, and nothing else: the Silverscript of each contract of the app, byte for byte,
/// in the files `names`, and the app's artifact in `artifact.json`, the same in everything but the
/// paths of the sources, which say where the compiler ran. With the environment variable
/// `KAA_UPDATE_GENERATED` set, the files are written first.
///
/// The panic for files that are missing or differ holds what the compiler writes for each: its text
/// as it is, between a line that names the file and the line `----- end -----`.
pub fn assert_generated_current(contracts: &Contracts, names: &[&str]) {
    let build = tempfile::tempdir().unwrap();
    let compiled = contracts.compile(build.path());
    let written = contracts.written(build.path());
    let generated = Path::new(contracts.folder).join("generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();

    // What the compiler wrote: the Silverscript of each contract, then the artifact.
    let mut files: Vec<(String, String)> = Vec::new();
    for contract in compiled.sil_abi.contracts.keys() {
        let name = format!("{contract}.sil");
        let text = fs::read_to_string(written.join("sil").join(&name)).unwrap();
        files.push((name, text));
    }
    let silverscript: Vec<String> = files.iter().map(|(name, _)| name.clone()).collect();
    files.push((ARTIFACT.into(), fs::read_to_string(written.join(ARTIFACT)).unwrap()));

    let mut stale = Vec::new();
    for (name, text) in &files {
        let path = generated.join(name);
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, text).unwrap();
        }
        let checked_in = fs::read_to_string(&path).unwrap_or_default();
        let current = match name.as_str() {
            ARTIFACT => same_artifact(&checked_in, &compiled),
            _ => checked_in == *text,
        };
        if !current {
            stale.push(format!("----- {} -----\n{text}----- end -----", path.display()));
        }
    }
    assert!(
        stale.is_empty(),
        "missing or stale: rerun with KAA_UPDATE_GENERATED=1, or write each file as the compiler gives it\n{}",
        stale.join("\n")
    );
    assert_eq!(silverscript, names);

    // Nothing else lives there.
    let mut present: Vec<String> = fs::read_dir(&generated)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    present.sort();
    let mut expected: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    expected.sort();
    assert_eq!(present, expected);
}

/// Whether `checked_in` is the JSON of the artifact `compiled`, the paths of its sources aside.
fn same_artifact(checked_in: &str, compiled: &Artifact) -> bool {
    /// `artifact` without the paths of its sources.
    fn without_paths(mut artifact: Artifact) -> Artifact {
        artifact.root.clear();
        artifact.modules.clear();
        artifact
    }

    serde_json::from_str::<Artifact>(checked_in)
        .is_ok_and(|checked_in| without_paths(checked_in) == without_paths(compiled.clone()))
}

/// The file the compiler writes an app's artifact to, and the file of `generated` that holds it.
const ARTIFACT: &str = "artifact.json";
