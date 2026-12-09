//! The checked-in Silverscript is what the pinned compiler produces, and
//! the package holds the two scripts its documents say it does.
//!
//! `contracts/generated/` holds the Silverscript the compiler makes of
//! `contracts/policy.ag` and `contracts/closed.ag`, so that a reader can
//! see what is deployed without a build. These tests keep it current, count
//! what is in each app and pin the sizes of the compiled scripts.
//!
//! No transaction runs in this file and it needs no fixture. It compares
//! files, sizes and sources. The other test files run transactions in
//! Rusty Kaspa's script engine with covenant rules on, with a fixture that
//! checks nothing in both slots of the recoverable policy. That is local
//! execution, not acceptance by a node.

use std::{fs, path::Path, sync::OnceLock};

use argent_runtime::Artifact;
use kaa_policy_recoverable::{CLOSED, RECOVERABLE, SOURCES, ScriptBytes, Scripts};

/// The size of each compiled script in bytes, as `Scripts::script_bytes`
/// counts it: the recoverable policy and the placeholder.
const SCRIPT_BYTES: ScriptBytes = ScriptBytes { recoverable: 247, closed: 109 };

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join("contracts").join(name)).unwrap()
}

/// The shipped scripts, and the Silverscript the compiler wrote for each
/// contract, by file name.
struct Built {
    scripts: Scripts,
    silverscript: Vec<(String, String)>,
}

fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let build = tempfile::tempdir().unwrap();
        let scripts = Scripts::compile(build.path()).unwrap();
        let mut silverscript = Vec::new();
        // Each artifact, with the directory under `build` that
        // `Scripts::compile` has it compiled into. Both contracts are named
        // Policy, so each keeps that directory in `contracts/generated/`
        // too.
        for (directory, artifact) in [("policy", &scripts.recoverable), ("closed", &scripts.closed)] {
            for name in artifact.sil_abi.contracts.keys() {
                let path = build.path().join(directory).join("sil").join(format!("{name}.sil"));
                silverscript.push((format!("{directory}/{name}.sil"), fs::read_to_string(path).unwrap()));
            }
        }
        Built { scripts, silverscript }
    })
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead
/// of comparing against it.
#[test]
fn checked_in_silverscript_is_current() {
    // Shows: `contracts/generated/policy/Policy.sil` and
    // `contracts/generated/closed/Policy.sil` are byte for byte what the
    // compiler writes for the contracts as they are, and nothing else lives
    // beside them.
    let generated = root().join("contracts/generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let fresh = &built().silverscript;
    for (name, text) in fresh {
        let path = generated.join(name);
        if update {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
        }
        let stored =
            fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is missing: rerun with KAA_UPDATE_GENERATED=1", path.display()));
        assert!(stored == *text, "{} is stale: rerun with KAA_UPDATE_GENERATED=1", path.display());
    }
    let names: Vec<&str> = fresh.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["policy/Policy.sil", "closed/Policy.sil"]);
    let mut present: Vec<String> = Vec::new();
    for directory in fs::read_dir(&generated).unwrap() {
        let directory = directory.unwrap();
        let prefix = directory.file_name().into_string().unwrap();
        for entry in fs::read_dir(directory.path()).unwrap() {
            present.push(format!("{prefix}/{}", entry.unwrap().file_name().into_string().unwrap()));
        }
    }
    present.sort();
    assert_eq!(present, ["closed/Policy.sil", "policy/Policy.sil"]);
}

#[test]
fn each_app_holds_one_actor_with_the_expected_entries() {
    // Shows: each of the two apps holds one actor, so no other script can
    // ever sit in the lineage of a recoverable policy or of a placeholder.
    // The recoverable policy has one entry for each of its two paths, and
    // the placeholder has one entry, which refuses.
    let scripts = &built().scripts;
    // The entries of the one contract of `artifact`, each with the names
    // of its arguments.
    let entries = |artifact: &Artifact, contract: &str| -> Vec<(String, Vec<String>)> {
        let contracts = &artifact.sil_abi.contracts;
        assert_eq!(contracts.keys().collect::<Vec<_>>(), [contract]);
        let mut entries: Vec<(String, Vec<String>)> = contracts[contract]
            .entries
            .iter()
            .map(|(name, entry)| (name.clone(), entry.params.iter().map(|param| param.name.clone()).collect()))
            .collect();
        entries.sort();
        entries
    };
    let entry = |name: &str, arguments: &[&str]| (name.to_string(), arguments.iter().map(|argument| argument.to_string()).collect());
    // The spend path takes no argument at all: its witness can carry no
    // signature and nothing about the transaction. The recovery path
    // takes the two names it installs.
    assert_eq!(entries(&scripts.recoverable, "Policy"), [entry("recover", &["next_spend", "next_recovery"]), entry("spend", &[])]);
    assert_eq!(entries(&scripts.closed, "Policy"), [entry("never", &[])]);

    // Two apps, not one app under two names, and the library qualifies
    // each actor by its own app.
    assert_eq!(
        scripts.apps().iter().map(|artifact| artifact.app.as_str()).collect::<Vec<_>>(),
        ["KaaPolicyRecoverable", "KaaPolicyClosed"]
    );
    assert_eq!(RECOVERABLE, "kaa_policy_recoverable::Policy");
    assert_eq!(CLOSED, "kaa_policy_closed::Policy");

    // The same in the sources.
    for (file, actor, app, entries) in [
        ("policy.ag", "Policy", "KaaPolicyRecoverable", &["spend()", "recover(byte[32] next_spend, byte[32] next_recovery)"][..]),
        ("closed.ag", "Policy", "KaaPolicyClosed", &["never()"]),
    ] {
        let source = read(file);
        assert_eq!(source.matches("\n    entry ").count(), entries.len(), "{file}");
        for entry in entries {
            assert_eq!(source.matches(&format!("\n    entry {entry} emits next: {actor} {{")).count(), 1, "{entry} in {file}");
        }
        assert_eq!(source.matches("\nactor ").count(), 1, "{file}");
        assert_eq!(source.matches("\napp ").count(), 1, "{file}");
        assert_eq!(source.matches(&format!("\napp {app} {{\n    actor {actor};\n}}")).count(), 1, "{file}");
        // Neither script imports anything: no verifier, no helper.
        assert_eq!(source.matches("import ").count(), 0, "{file}");
    }

    // Each path of the recoverable policy asks for one of the two outputs
    // it names, and for nothing else of that kind.
    let source = read("policy.ag");
    assert_eq!(source.matches("require(spend.co_spent());").count(), 1);
    assert_eq!(source.matches("require(recovery.co_spent());").count(), 1);
    assert_eq!(source.matches(".co_spent()").count(), 2);

    // Every source the library compiles exists, and every source is
    // compiled.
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
fn the_script_sizes_are_the_recorded_ones() {
    // Shows: the compiled scripts have the sizes the documents quote.
    // Printed with `--nocapture`. If this fails, a contract or the
    // compiler changed: read the change, then record the new sizes here,
    // in `tests/chain.rs` and wherever a document quotes them.
    let scripts = &built().scripts;
    let bytes = scripts.script_bytes().unwrap();
    println!("recoverable policy: {} bytes, placeholder: {} bytes", bytes.recoverable, bytes.closed);
    assert_eq!(bytes, SCRIPT_BYTES);
    for (artifact, contract, bytes) in
        [(&scripts.recoverable, "Policy", SCRIPT_BYTES.recoverable), (&scripts.closed, "Policy", SCRIPT_BYTES.closed)]
    {
        assert_eq!(artifact.sil_abi.contracts[contract].compiled.bytecode.len(), bytes, "{contract}");
    }
}
