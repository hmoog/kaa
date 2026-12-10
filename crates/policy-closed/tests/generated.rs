//! The checked-in Silverscript is what the pinned compiler produces, and
//! the script is built from the parts its documents say it is.
//!
//! No transaction runs in this file. It compares files, sizes and
//! sources.

mod common;

use std::{fs, path::Path};

use common::*;
use kaa_policy_closed::{CLOSED, SOURCES, Scripts};

/// The compiled script in bytes. It holds no state.
const SCRIPT_BYTES: usize = 30;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join("contracts").join(name)).unwrap()
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead
/// of comparing against it.
#[test]
fn checked_in_silverscript_is_current() {
    // Shows: `contracts/generated/Policy.sil` is byte for byte what the
    // compiler writes for the contract as it is, and nothing else lives
    // beside it.
    let build = tempfile::tempdir().unwrap();
    let compiled = Scripts::compile(build.path()).unwrap();
    let generated = root().join("contracts/generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let mut names = Vec::new();
    for name in compiled.closed.sil_abi.contracts.keys() {
        let fresh = fs::read_to_string(build.path().join("policy/sil").join(format!("{name}.sil"))).unwrap();
        let path = generated.join(format!("{name}.sil"));
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, &fresh).unwrap();
        }
        let stored =
            fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is missing: rerun with KAA_UPDATE_GENERATED=1", path.display()));
        assert!(stored == fresh, "{} is stale: rerun with KAA_UPDATE_GENERATED=1", path.display());
        names.push(format!("{name}.sil"));
    }
    assert_eq!(names, ["Policy.sil"]);
    // Nothing else lives there.
    let mut present: Vec<String> =
        fs::read_dir(&generated).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    present.sort();
    assert_eq!(present, names);
}

#[test]
fn the_app_holds_one_actor_with_one_entry() {
    // Shows: one actor, so nothing else can ever sit in the lineage of a
    // closed policy. One entry, which takes no argument: its witness can
    // carry nothing. The entry refuses with `require(false)`, and the
    // state holds no field.
    let contracts = &scripts().closed.sil_abi.contracts;
    assert_eq!(contracts.keys().collect::<Vec<_>>(), ["Policy"]);
    let entries = &contracts["Policy"].entries;
    assert_eq!(entries.keys().collect::<Vec<_>>(), ["never"]);
    assert!(entries["never"].params.is_empty());
    assert_eq!(scripts().apps()[0].app, "KaaPolicyClosed");
    assert_eq!(CLOSED, "kaa_policy_closed::Policy");

    // The same in the source.
    let source = read("policy.ag");
    assert_eq!(source.matches("\n    entry ").count(), 1);
    assert_eq!(source.matches("\n    entry never() emits next: Policy {\n        require(false);\n").count(), 1);
    assert_eq!(source.matches("\nstate PolicyState {}\n").count(), 1);
    // The generated contract takes no state either.
    assert_eq!(read("generated/Policy.sil").matches("\ncontract Policy() {\n").count(), 1);
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(source.matches("\napp KaaPolicyClosed {\n    actor Policy;\n}").count(), 1);
    // It imports nothing and names no other output.
    for absent in ["import ", "co_spent", "cov_id", "OpInputCovenantId"] {
        assert_eq!(source.matches(absent).count(), 0, "{absent}");
    }

    // Every source the library compiles exists, and every source is
    // compiled.
    let mut on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    on_disk.sort();
    assert_eq!(on_disk, SOURCES);
}

#[test]
fn the_script_size_is_the_recorded_one() {
    // Shows: the compiled script has the size the documents quote.
    // Printed with `--nocapture`. If this fails, the contract or the
    // compiler changed: read the change, then record the new size here
    // and wherever a document quotes it.
    let bytes = scripts().script_bytes().unwrap();
    println!("closed policy: {bytes} bytes");
    assert_eq!(bytes, SCRIPT_BYTES);
}
