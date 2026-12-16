//! The Silverscript a controller's crate checks in.

use std::{fs, path::Path};

use kaa_devkit_argent::Contracts;

/// Assert that the folder `generated` beside the sources of `contracts` holds what the compiler
/// writes for them: the Silverscript of each contract of the app, byte for byte, in the files
/// `names`, and nothing else. With the environment variable `KAA_UPDATE_GENERATED` set, the files
/// are written first.
pub fn assert_silverscript_current(contracts: &Contracts, names: &[&str]) {
    let build = tempfile::tempdir().unwrap();
    let compiled = contracts.compile(build.path()).unwrap();
    let written = build.path().join(Path::new(contracts.sources[0]).file_stem().unwrap());
    let generated = Path::new(contracts.folder).join("generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let mut fresh = Vec::new();
    for contract in compiled.sil_abi.contracts.keys() {
        let name = format!("{contract}.sil");
        let text = fs::read_to_string(written.join("sil").join(&name)).unwrap();
        let path = generated.join(&name);
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, &text).unwrap();
        }
        let stored = fs::read_to_string(&path).unwrap_or_else(|_| {
            panic!("{} is missing: rerun with KAA_UPDATE_GENERATED=1", path.display())
        });
        assert!(stored == text, "{} is stale: rerun with KAA_UPDATE_GENERATED=1", path.display());
        fresh.push(name);
    }
    assert_eq!(fresh, names);

    // Nothing else lives there.
    let mut present: Vec<String> = fs::read_dir(&generated)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    present.sort();
    fresh.sort();
    assert_eq!(present, fresh);
}
