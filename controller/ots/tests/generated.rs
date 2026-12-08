//! The checked-in Silverscript is what the pinned compiler produces, and
//! the script is built from the parts its documents say it is.
//!
//! The recoverable controller and the placeholder have the same checks in
//! their own package, `kaa-controller-recoverable`.

mod common;

use std::{fs, path::Path};

use common::*;
use kaa_controller_ots::{
    Bounds, Scripts,
    message::{EFFECTS_TAG, INPUTS_TAG, OUTPUTS_TAG, SPEND_TAG},
    scripts::{OTS_CONTROLLER, SOURCES},
};

/// The compiled script in bytes, with its state left blank. The loops of
/// `contracts/effects.ag` are unrolled, so the size changes with the
/// bounds.
const SCRIPT_BYTES: usize = 7604;

/// BLAKE3 of `kaspa-ots-chain/contracts/ots.ag` at commit 1ceab42: the
/// verifier this script imports.
const VERIFIER_BLAKE3: &str = "d45dfe8a17ce2f9a2f0e6915443a8f03a8d6b082b7a99f822eef728c8fb1f0db";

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
    let build = tempfile::tempdir().unwrap();
    let ots = Scripts::compile(build.path()).unwrap();
    let generated = root().join("contracts/generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let mut names = Vec::new();
    for name in ots.ots.sil_abi.contracts.keys() {
        let fresh = fs::read_to_string(build.path().join("ots_controller/sil").join(format!("{name}.sil"))).unwrap();
        let path = generated.join(format!("{name}.sil"));
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, &fresh).unwrap();
        }
        let stored = fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is missing", path.display()));
        assert!(stored == fresh, "{} is stale: rerun with KAA_UPDATE_GENERATED=1", path.display());
        names.push(format!("{name}.sil"));
    }
    assert_eq!(names, ["OtsController.sil"]);
    // Nothing else lives there.
    let mut present: Vec<String> =
        fs::read_dir(&generated).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    present.sort();
    names.sort();
    assert_eq!(present, names);
}

#[test]
fn the_app_holds_one_actor_with_one_entry() {
    // One actor: nothing else can ever sit in the lineage of a
    // one-time-signature controller. One entry: there is one way to spend
    // it, and it asks for a signature over the whole transaction.
    let contracts = &scripts().ots.sil_abi.contracts;
    assert_eq!(contracts.keys().collect::<Vec<_>>(), ["OtsController"]);
    assert_eq!(contracts["OtsController"].entries.keys().collect::<Vec<_>>(), ["authorize"]);
    assert!(OTS_CONTROLLER.ends_with("::OtsController"));

    // The same in the source.
    let source = read("ots_controller.ag");
    assert_eq!(source.matches("\n    entry ").count(), 1);
    assert_eq!(
        source.matches("\n    entry authorize(byte[32] previous, byte[32] salt, byte[] proof) emits next: OtsController {").count(),
        1
    );
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(source.matches("    actor OtsController;").count(), 1);
    // `effects.ag` is a function the script imports, no app.
    let effects = read("effects.ag");
    for declaration in ["\n    entry ", "\nactor ", "\napp "] {
        assert_eq!(effects.matches(declaration).count(), 0);
    }

    // The entry authenticates the effects: it verifies a digest of a
    // message that holds what checked_effects() returns.
    assert_eq!(source.matches("byte[32] effects = checked_effects(zero);").count(), 1);
    assert_eq!(
        source.matches("byte[] message = byte[](byte[](\"KOA1/spend\") + id + account + guard + previous + effects);").count(),
        1
    );
    assert_eq!(source.matches("byte[32] digest = blake3(byte[](byte[](\"KOC2/msg\") + salt + message));").count(), 1);
    assert_eq!(source.matches("byte[32] pk = recover_key(digest, proof);").count(), 1);
    assert_eq!(source.matches("OtsState updated = { guard: previous };").count(), 1);
}

#[test]
fn the_bounds_in_the_contract_are_the_shipped_bounds() {
    let effects = read("effects.ag");
    let shipped = Bounds::SHIPPED;
    for (name, value) in [("MAX_INPUTS", shipped.inputs), ("MAX_OUTPUTS", shipped.outputs)] {
        assert_eq!(effects.matches(&format!("const int {name} = {value};")).count(), 1, "{name}");
        assert_eq!(effects.matches(&format!("const int {name} = ")).count(), 1, "{name} is declared once");
        // The script refuses a transaction over the bound.
        let list = name.trim_start_matches("MAX_").to_lowercase();
        assert_eq!(effects.matches(&format!("require(tx.{list}.length <= {name});")).count(), 1, "{name}");
    }
    // These two are every bound there is.
    assert_eq!(effects.matches("const int ").count(), 2);
    for name in SOURCES {
        assert_eq!(read(name).matches("const int ").count(), if name == "effects.ag" { 2 } else { 0 }, "{name}");
    }
    assert_eq!(scripts().bounds, shipped);
    assert_eq!(kit().bounds(), &shipped);

    // Each domain tag is spelled once in the contracts, where the Rust
    // side expects it.
    for (file, tag) in
        [("effects.ag", INPUTS_TAG), ("effects.ag", OUTPUTS_TAG), ("effects.ag", EFFECTS_TAG), ("ots_controller.ag", SPEND_TAG)]
    {
        let spelled = format!("byte[](\"{}\")", std::str::from_utf8(tag).unwrap());
        for name in SOURCES {
            assert_eq!(read(name).matches(&spelled).count(), usize::from(name == file), "{spelled} in {name}");
        }
    }

    // Every source the build copies exists, and every source is copied.
    let mut on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    on_disk.sort();
    let mut listed: Vec<String> = SOURCES.iter().map(|name| name.to_string()).collect();
    listed.sort();
    assert_eq!(on_disk, listed);
}

#[test]
fn the_verifier_is_upstreams_file_imported_and_not_copied() {
    // The script imports the verifier from the kaspa-ots-chain checkout
    // under `upstream/`.
    let source = read("ots_controller.ag");
    assert_eq!(source.matches("import \"../../../upstream/kaspa-ots-chain/contracts/ots.ag\";").count(), 1);
    assert_eq!(source.matches("\nimport ").count(), 2);
    assert_eq!(source.matches("import \"./effects.ag\";").count(), 1);
    // The other source imports nothing.
    for name in SOURCES {
        assert_eq!(read(name).matches("import ").count(), if name == "ots_controller.ag" { 2 } else { 0 }, "{name}");
    }

    // Nothing in this package defines it.
    for name in SOURCES {
        let source = read(name);
        assert_eq!(source.matches("fn recover_key").count(), 0, "{name}");
        assert_eq!(source.matches("KOC1/pk").count(), 0, "{name}");
    }

    // And upstream's file is the one this script was written and measured
    // against. If this fails, upstream changed: read the change, then
    // record the new value here and in the README.
    let upstream = fs::read(root().join("../../upstream/kaspa-ots-chain/contracts/ots.ag")).unwrap();
    let text = String::from_utf8(upstream.clone()).unwrap();
    assert_eq!(text.matches("fn recover_key(byte[32] digest, byte[] proof) -> byte[32]").count(), 1);
    assert_eq!(blake3::hash(&upstream).to_hex().as_str(), VERIFIER_BLAKE3);
}

#[test]
fn the_script_size_is_the_recorded_one() {
    assert_eq!(scripts().script_bytes().unwrap(), SCRIPT_BYTES);
    assert_eq!(scripts().ots.sil_abi.contracts["OtsController"].compiled.bytecode.len(), SCRIPT_BYTES);
}
