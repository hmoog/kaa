//! The checked-in Silverscript is what the pinned compiler produces, and the script is built from
//! the parts its documents say it is.
//!
//! No transaction runs in this file. It compares files, sizes, sources and the opcodes of the
//! compiled script.

mod common;

use std::{fs, path::Path};

use common::*;
use kaa_devkit_argent::Controller;
use kaa_examples_sigscheme_schnorr::Schnorr;
use kaspa_consensus_core::{hashing::sighash::SigHashReusedValuesUnsync, tx::PopulatedTransaction};
use kaspa_txscript::{opcodes::codes, parse_script};

/// The compiled script in bytes, with its state left blank.
const SCRIPT_BYTES: usize = 144;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join("contracts").join(name)).unwrap()
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead of comparing against it.
#[test]
fn checked_in_silverscript_is_current() {
    // Shows: `contracts/generated/SigScheme.sil` is byte for byte what the compiler writes for the
    // contract as it is, and nothing else lives beside it.
    let build = tempfile::tempdir().unwrap();
    let compiled = Schnorr::CONTRACTS.compile(build.path()).unwrap();
    let generated = root().join("contracts/generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let mut names = Vec::new();
    for name in compiled.artifact.sil_abi.contracts.keys() {
        let fresh =
            fs::read_to_string(build.path().join("sigscheme/sil").join(format!("{name}.sil")))
                .unwrap();
        let path = generated.join(format!("{name}.sil"));
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, &fresh).unwrap();
        }
        let stored = fs::read_to_string(&path).unwrap_or_else(|_| {
            panic!("{} is missing: rerun with KAA_UPDATE_GENERATED=1", path.display())
        });
        assert!(stored == fresh, "{} is stale: rerun with KAA_UPDATE_GENERATED=1", path.display());
        names.push(format!("{name}.sil"));
    }
    assert_eq!(names, ["SigScheme.sil"]);
    // Nothing else lives there.
    let mut present: Vec<String> = fs::read_dir(&generated)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    present.sort();
    assert_eq!(present, names);
}

#[test]
fn the_app_holds_one_actor_with_one_entry() {
    // Shows: one actor, so nothing else can ever sit in the lineage of a Schnorr sigscheme. One
    // entry, which takes its caller's request, the signature and the next key, and nothing else:
    // no field of the transaction and no ID.
    let contracts = &scripts().artifact.sil_abi.contracts;
    assert_eq!(contracts.keys().collect::<Vec<_>>(), ["SigScheme"]);
    let entries = &contracts["SigScheme"].entries;
    assert_eq!(entries.keys().collect::<Vec<_>>(), ["authorize"]);
    let params: Vec<&str> =
        entries["authorize"].params.iter().map(|param| param.name.as_str()).collect();
    assert_eq!(params, ["request", "signature", "next_key"]);
    assert_eq!(scripts().artifact.app, "KaaExamplesSigschemeSchnorr");
    assert_eq!(Schnorr::ACTOR, "kaa_examples_sigscheme_schnorr::SigScheme");

    // The same in the source.
    let source = read("sigscheme.ag");
    assert_eq!(source.matches("\n    entry ").count(), 1);
    assert_eq!(source.matches("\n    entry authorize(byte[2] request, byte[64] signature, byte[32] next_key) emits next: SigScheme {").count(), 1);
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(
        source.matches("\napp KaaExamplesSigschemeSchnorr {\n    actor SigScheme;\n}").count(),
        1
    );
    assert_eq!(source.matches("import ").count(), 0);

    // The state is the key, and the successor holds the next key.
    assert_eq!(source.matches("\nstate SigSchemeState {\n    // The x-only public key that signs.\n    byte[32] key;\n}").count(), 1);
    assert_eq!(source.matches("SigSchemeState updated = { key: next_key };").count(), 1);

    // Every source the library compiles exists, and every source is compiled.
    let mut on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    on_disk.sort();
    assert_eq!(on_disk, Schnorr::CONTRACTS.sources);
}

#[test]
fn the_script_reads_no_account_and_no_other_input_or_output() {
    // Shows: the source reads nothing of the transaction but what the compiler needs for its own
    // successor. It names no covenant ID and no input or output index, loops over nothing, and
    // spells the hash type once.
    let source = read("sigscheme.ag");
    for absent in [
        "tx.inputs",
        "tx.outputs",
        "OpInputCovenantId",
        "OpAuthOutputIdx",
        "co_spent",
        "cov_id",
        "for (",
        "const ",
    ] {
        assert_eq!(source.matches(absent).count(), 0, "{absent}");
    }
    assert_eq!(source.matches("require(").count(), 2);
    assert_eq!(
        source
            .matches(
                "require(checkSig(sig(byte[65](byte[](signature + byte[1](0x01)))), pubkey(key)));"
            )
            .count(),
        1
    );
    assert_eq!(source.matches("0x01").count(), 1);
}

/// The opcodes of the compiled script, by value, with their text.
fn opcodes() -> Vec<(u8, String)> {
    let bytecode = &scripts().artifact.sil_abi.contracts["SigScheme"].compiled.bytecode;
    parse_script::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(bytecode)
        .map(|opcode| opcode.map(|opcode| (opcode.value(), opcode.to_string())).unwrap())
        .collect()
}

#[test]
fn the_compiler_emits_one_signature_check_with_the_type_byte_appended() {
    // Shows: the compiled script holds one `OpCheckSig`, handed the signature with the byte 0x01
    // appended, followed by `OpVerify`. It holds no other signature opcode. The length of the
    // signature, the one argument of 64 bytes, is checked on entry, before the check.
    let ops = opcodes();
    let found: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, (value, _))| *value == codes::OpCheckSig)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(found.len(), 1);
    let at = found[0];
    let before: Vec<&str> = ops[at - 4..at].iter().map(|(_, text)| text.as_str()).collect();
    // The signature with 0x01 appended, and the key picked from the stack.
    assert_eq!(before.join(" "), "OpData1 0x01 OpCat Op2 OpPick");
    assert_eq!(ops[at + 1].0, codes::OpVerify);
    for other in [
        codes::OpCheckSigVerify,
        codes::OpCheckSigFromStack,
        codes::OpCheckMultiSig,
        codes::OpCheckSigECDSA,
    ] {
        assert!(ops.iter().all(|(value, _)| *value != other), "opcode {other:#04x}");
    }
    let sized: Vec<usize> = ops
        .windows(3)
        .enumerate()
        .filter(|(_, three)| {
            three[0].0 == codes::OpSize
                && three[1].1 == "OpData1 0x40"
                && three[2].0 == codes::OpNumEqualVerify
        })
        .map(|(at, _)| at)
        .collect();
    assert_eq!(sized.len(), 1);
    assert!(sized[0] < at);
}

#[test]
fn the_script_size_is_the_recorded_one() {
    // Shows: the compiled script has the size the documents quote. Printed with `--nocapture`. If
    // this fails, the contract or the compiler changed: read the change, then record the new size
    // here and wherever a document quotes it.
    let bytes = scripts().script_len().unwrap();
    println!("Schnorr sigscheme: {bytes} bytes");
    assert_eq!(bytes, SCRIPT_BYTES);
}
