//! The checked-in Silverscript is what the pinned compiler produces, and the crate holds the script
//! its documents say it does.
//!
//! `contracts/generated/` holds the Silverscript the compiler makes of `contracts/policy.ag`, so
//! that a reader can see what is deployed without a build. These tests keep it current, count what
//! is in the app and pin the size of the compiled script.
//!
//! No transaction runs in this file and it needs no fixture. It compares files, sizes and sources.
//! The other test files run transactions in Rusty Kaspa's script engine with covenant rules on,
//! with a fixture that checks nothing in both slots of the recovery policy. That is local
//! execution, not acceptance by a node.

use std::{fs, path::Path, sync::OnceLock};

use argent_runtime::Artifact;
use kaa_devkit_argent::{Compiled, Controller};
use kaa_examples_policy_recovery::Recoverable;

/// The size of the compiled script in bytes, as `Compiled::script_len` counts it.
const SCRIPT_BYTES: usize = 286;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join("contracts").join(name)).unwrap()
}

/// The shipped script, and the Silverscript the compiler wrote for each contract, by file name.
struct Built {
    scripts: Compiled,
    silverscript: Vec<(String, String)>,
}

fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let build = tempfile::tempdir().unwrap();
        let scripts = Recoverable::CONTRACTS.compile(build.path()).unwrap();
        let mut silverscript = Vec::new();
        // `Recoverable::CONTRACTS.compile` compiles the contract into the directory `policy` under
        // `build`.
        for name in scripts.artifact.sil_abi.contracts.keys() {
            let path = build.path().join("policy/sil").join(format!("{name}.sil"));
            silverscript.push((format!("{name}.sil"), fs::read_to_string(path).unwrap()));
        }
        Built { scripts, silverscript }
    })
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead of comparing against it.
#[test]
fn checked_in_silverscript_is_current() {
    // Shows: `contracts/generated/Policy.sil` is byte for byte what the compiler writes for the
    // contract as it is, and nothing else lives beside it.
    let generated = root().join("contracts/generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let fresh = &built().silverscript;
    for (name, text) in fresh {
        let path = generated.join(name);
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, text).unwrap();
        }
        let stored = fs::read_to_string(&path).unwrap_or_else(|_| {
            panic!("{} is missing: rerun with KAA_UPDATE_GENERATED=1", path.display())
        });
        assert!(stored == *text, "{} is stale: rerun with KAA_UPDATE_GENERATED=1", path.display());
    }
    let names: Vec<&str> = fresh.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Policy.sil"]);
    // Nothing else lives there.
    let mut present: Vec<String> = fs::read_dir(&generated)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    present.sort();
    assert_eq!(present, names);
}

#[test]
fn each_app_holds_one_actor_with_the_expected_entries() {
    // Shows: the app holds one actor, so no other script can ever sit in the lineage of a recovery
    // policy. It has one entry for each of its two paths.
    let scripts = &built().scripts;
    // The entries of the one contract of `artifact`, each with the names of its arguments.
    let entries = |artifact: &Artifact, contract: &str| -> Vec<(String, Vec<String>)> {
        let contracts = &artifact.sil_abi.contracts;
        assert_eq!(contracts.keys().collect::<Vec<_>>(), [contract]);
        let mut entries: Vec<(String, Vec<String>)> = contracts[contract]
            .entries
            .iter()
            .map(|(name, entry)| {
                (name.clone(), entry.params.iter().map(|param| param.name.clone()).collect())
            })
            .collect();
        entries.sort();
        entries
    };
    let entry = |name: &str, arguments: &[&str]| {
        (name.to_string(), arguments.iter().map(|argument| argument.to_string()).collect())
    };
    // Each path takes the request of its caller, as every controller's entry does. The spend path
    // takes nothing else: its witness can carry no signature. The recovery path also takes the two
    // names it installs.
    assert_eq!(
        entries(&scripts.artifact, "Policy"),
        [
            entry("recover", &["request", "next_spend", "next_recovery"]),
            entry("spend", &["request"])
        ]
    );

    // One app, and the library qualifies the actor by it.
    assert_eq!(scripts.artifact.app, "KaaExamplesPolicyRecovery");
    assert_eq!(Recoverable::ACTOR, "kaa_examples_policy_recovery::Policy");

    // The same in the source.
    let source = read("policy.ag");
    assert_eq!(source.matches("\n    entry ").count(), 2);
    for entry in [
        "spend(byte[2] request)",
        "recover(byte[2] request, byte[32] next_spend, byte[32] next_recovery)",
    ] {
        assert_eq!(
            source.matches(&format!("\n    entry {entry} emits next: Policy {{")).count(),
            1,
            "{entry}"
        );
    }
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(
        source.matches("\napp KaaExamplesPolicyRecovery {\n    actor Policy;\n}").count(),
        1
    );
    // The script imports nothing: no verifier, no helper.
    assert_eq!(source.matches("import ").count(), 0);

    // Each path of the recovery policy asks one of the two outputs it names, and nothing else: it
    // reads the start of that input's signature script, and of no other input's.
    assert_eq!(
        source.matches("OpTxInputScriptSigSubstr(OpCovInputIdx(spend, 0), 0, 3)").count(),
        1
    );
    assert_eq!(
        source.matches("OpTxInputScriptSigSubstr(OpCovInputIdx(recovery, 0), 0, 3)").count(),
        1
    );
    assert_eq!(source.matches("OpTxInputScriptSigSubstr(").count(), 2);
    assert_eq!(source.matches("OpCovInputIdx(").count(), 2);

    // Every source the library compiles exists, and every source is compiled.
    let mut on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    on_disk.sort();
    let mut listed: Vec<String> =
        Recoverable::CONTRACTS.sources.iter().map(|name| name.to_string()).collect();
    listed.sort();
    assert_eq!(on_disk, listed);
}

#[test]
fn the_script_sizes_are_the_recorded_ones() {
    // Shows: the compiled script has the size the documents quote. Printed with `--nocapture`. If
    // this fails, the contract or the compiler changed: read the change, then record the new size
    // here, in `tests/chain.rs` and wherever a document quotes it.
    let scripts = &built().scripts;
    let bytes = scripts.script_len().unwrap();
    println!("recovery policy: {bytes} bytes");
    assert_eq!(bytes, SCRIPT_BYTES);
    assert_eq!(scripts.artifact.sil_abi.contracts["Policy"].compiled.bytecode.len(), SCRIPT_BYTES);
}
