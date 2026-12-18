//! The checked-in Silverscript and the artifact the crate ships are what the pinned compiler
//! produces, and the script is built from the parts its documents say it is.
//!
//! No transaction runs in this file. It compares files, sizes, sources and the opcodes of the
//! compiled script.

use std::{fs, path::Path};

use kaa_devkit_argent::Controller;
use kaa_examples_sigscheme_slh_dsa_contract::SlhDsa;
use kaa_examples_sigscheme_slh_dsa_testing::*;
use kaspa_consensus_core::{hashing::sighash::SigHashReusedValuesUnsync, tx::PopulatedTransaction};
use kaspa_txscript::{opcodes::codes, parse_script};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join("contracts").join(name)).unwrap()
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead of comparing against it.
#[test]
fn the_generated_files_are_current() {
    // Shows: `contracts/generated/` holds what the compiler writes for the source as it is, and
    // nothing else: `SigScheme.sil` byte for byte, and `artifact.json`, which the crate ships, the
    // same in everything but the path of the source.
    assert_generated_current(&CONTRACTS, &["SigScheme.sil"]);
}

#[test]
fn the_app_holds_one_actor_with_one_entry() {
    // Shows: one actor, so nothing else can ever sit in the lineage of an SLH-DSA sigscheme. One
    // entry, which takes the reference to its caller, the signature and the next key, and nothing
    // else: no field of the transaction and no ID.
    let contracts = &scripts().sil_abi.contracts;
    assert_eq!(contracts.keys().collect::<Vec<_>>(), ["SigScheme"]);
    let entries = &contracts["SigScheme"].entries;
    assert_eq!(entries.keys().collect::<Vec<_>>(), ["authorize"]);
    let params: Vec<&str> =
        entries["authorize"].params.iter().map(|param| param.name.as_str()).collect();
    assert_eq!(params, ["caller_ref", "signature", "next_key"]);
    assert_eq!(scripts().app, "KaaExamplesSigschemeSlhDsaContract");
    assert_eq!(SlhDsa::ACTOR, "kaa_examples_sigscheme_slh_dsa_contract::SigScheme");

    // The same in the source.
    let source = read("sigscheme.ag");
    assert_eq!(source.matches("\n    entry ").count(), 1);
    assert_eq!(
        source
            .matches("\n    entry authorize(byte[2] caller_ref, byte[7856] signature, byte[32] next_key) emits next: SigScheme {")
            .count(),
        1
    );
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(
        source
            .matches("\napp KaaExamplesSigschemeSlhDsaContract {\n    actor SigScheme;\n}")
            .count(),
        1
    );
    assert_eq!(source.matches("import ").count(), 0);

    // The state is the key, and the successor holds the next key.
    assert_eq!(source.matches("\n    byte[32] key;\n}").count(), 1);
    assert_eq!(source.matches("SigSchemeState updated = { key: next_key };").count(), 1);

    // Every source the tests compile exists, and every source is compiled.
    let mut on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    on_disk.sort();
    assert_eq!(on_disk, CONTRACTS.sources);
}

#[test]
fn the_script_reads_no_account_and_no_other_input_or_output() {
    // Shows: the source reads nothing of the transaction but what the compiler needs for its own
    // successor. It names no covenant ID and no input or output index, and loops over nothing. It
    // takes the engine's signing hash once, for the hash type "all", and has the engine verify one
    // signature over exactly those 32 bytes under the key it holds, for the parameter set the
    // library names. It spells no hash function and checks no signature of a secp256k1 key.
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
        "pubkey",
        "checkSig",
        "blake3(",
        "sha256(",
    ] {
        assert_eq!(source.matches(absent).count(), 0, "{absent}");
    }
    assert_eq!(source.matches("require(").count(), 1);
    assert_eq!(source.matches("byte[32] m = OpSigHash(1);").count(), 1);
    assert_eq!(source.matches("OpSigHash(").count(), 1);
    let verified = format!(
        "require(OpSphincs(byte[](signature), m, byte[](key), {}));",
        SlhDsa::PARAMETER_SET
    );
    assert_eq!(source.matches(&verified).count(), 1);
    assert_eq!(source.matches("OpSphincs(").count(), 1);
}

/// The opcodes of the compiled script, by value, with their text.
fn opcodes() -> Vec<(u8, String)> {
    let bytecode = &scripts().sil_abi.contracts["SigScheme"].compiled.bytecode;
    parse_script::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(bytecode)
        .map(|opcode| opcode.map(|opcode| (opcode.value(), opcode.to_string())).unwrap())
        .collect()
}

#[test]
fn the_compiled_script_takes_one_signing_hash_and_verifies_one_signature() {
    // Shows: the compiled script holds one `OpSigHash`, handed the one byte of the hash type "all",
    // and one `OpSphincs` after it, handed the parameter set last and followed by `OpVerify`. It
    // holds no opcode that checks a signature of a secp256k1 key, and none that verifies a one-time
    // signature. The length of the signature, the one argument of 7,856 bytes, is checked on entry,
    // before the signature is.
    let ops = opcodes();
    let places = |code: u8| -> Vec<usize> {
        ops.iter().enumerate().filter(|(_, (value, _))| *value == code).map(|(at, _)| at).collect()
    };
    let hashed = places(codes::OpSigHash);
    assert_eq!(hashed.len(), 1);
    assert_eq!(ops[hashed[0] - 1].1, "OpData1 0x01");
    let verified = places(codes::OpSphincs);
    assert_eq!(verified.len(), 1);
    assert!(hashed[0] < verified[0]);
    // The number 0, the parameter set, is the empty push.
    assert_eq!(SlhDsa::PARAMETER_SET, 0);
    assert_eq!(ops[verified[0] - 1].0, codes::OpFalse);
    assert_eq!(ops[verified[0] + 1].0, codes::OpVerify);
    for code in [
        codes::OpCheckSig,
        codes::OpCheckSigVerify,
        codes::OpCheckSigECDSA,
        codes::OpCheckMultiSig,
        codes::OpCheckMultiSigVerify,
        codes::OpCheckMultiSigECDSA,
        codes::OpCheckSigFromStack,
        codes::OpCheckSigFromStackECDSA,
        codes::OpWotsC,
    ] {
        assert!(ops.iter().all(|(value, _)| *value != code), "opcode {code:#04x}");
    }

    // 7,856 is 0x1eb0, which a script number holds in two bytes, the low one first.
    let sized: Vec<usize> = ops
        .windows(3)
        .enumerate()
        .filter(|(_, three)| {
            three[0].0 == codes::OpSize
                && three[1].1 == "OpData2 0xb01e"
                && three[2].0 == codes::OpNumEqualVerify
        })
        .map(|(at, _)| at)
        .collect();
    assert_eq!(sized.len(), 1);
    assert!(sized[0] < verified[0]);
}

#[test]
fn the_script_size_is_the_recorded_one() {
    // Shows: the compiled script has the size the documents quote. Printed with `--nocapture`. If
    // this fails, the contract or the compiler changed: read the change, then record the new size
    // here and wherever a document quotes it.
    let bytes = SlhDsa::script_len(scripts()).unwrap();
    println!("SLH-DSA sigscheme: {bytes} bytes");
    assert_eq!(bytes, SCRIPT_BYTES);
}

/// The compiled script in bytes, with its state left blank.
const SCRIPT_BYTES: usize = 142;
