//! The framework is the two scripts in `contracts/`, and nothing else.
//!
//! `contracts/generated/` holds the Silverscript the pinned compiler makes
//! of them, so that a reader can see what is deployed without a build. These
//! tests keep it current and count what is in it.

use std::{collections::BTreeMap, fs, path::Path, sync::OnceLock};

use kaa_account::Framework;

/// The framework, and the Silverscript the compiler wrote for each
/// contract, by file name.
struct Built {
    framework: Framework,
    silverscript: BTreeMap<String, String>,
}

fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let framework = Framework::compile(directory.path()).unwrap();
        let mut silverscript = BTreeMap::new();
        for (app, artifact) in [("account", &framework.account), ("address", &framework.address)] {
            for name in artifact.sil_abi.contracts.keys() {
                let path = directory.path().join(app).join("sil").join(format!("{name}.sil"));
                silverscript.insert(format!("{name}.sil"), fs::read_to_string(path).unwrap());
            }
        }
        Built { framework, silverscript }
    })
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead of
/// comparing against it.
#[test]
fn checked_in_silverscript_is_what_the_compiler_produces() {
    let generated = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let fresh = &built().silverscript;
    for (name, text) in fresh {
        let path = generated.join(name);
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, text).unwrap();
        }
        let stored = fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is missing", path.display()));
        assert!(stored == *text, "{} is stale: rerun with KAA_UPDATE_GENERATED=1", path.display());
    }
    let names: Vec<&String> = fresh.keys().collect();
    assert_eq!(names, ["Account.sil", "Address.sil"]);
    // Nothing else lives there.
    let mut present: Vec<String> =
        fs::read_dir(&generated).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    present.sort();
    assert_eq!(present, ["Account.sil", "Address.sil"]);
}

#[test]
fn each_app_holds_one_actor_with_one_entry() {
    let framework = &built().framework;
    for (artifact, actor, entry) in [(&framework.account, "Account", "use"), (&framework.address, "Address", "spend")] {
        // One actor per app: no other script can sit in its lineage.
        let contracts: Vec<&String> = artifact.sil_abi.contracts.keys().collect();
        assert_eq!(contracts, [actor]);
        // One entry per actor: there is one way to spend each output.
        let entries: Vec<&String> = artifact.sil_abi.contracts[actor].entries.keys().collect();
        assert_eq!(entries, [entry], "{actor}");
    }
    // The account's entry takes the next controller and nothing else. No
    // key, no signature.
    let params: Vec<&str> =
        framework.account.sil_abi.contracts["Account"].entries["use"].params.iter().map(|param| param.name.as_str()).collect();
    assert_eq!(params, ["next_controller"]);
    assert!(framework.address.sil_abi.contracts["Address"].entries["spend"].params.is_empty());
}

#[test]
fn the_compiled_scripts_are_147_and_59_bytes() {
    assert_eq!(built().framework.script_bytes(), [("Account".to_string(), 147), ("Address".to_string(), 59)]);
}
