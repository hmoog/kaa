//! The checked-in Silverscript and the artifact the crate ships are what the pinned compiler
//! produces, and the script is built from the parts its documents say it is.
//!
//! The recovery policy has the same checks in its own crate,
//! `kaa-examples-policy-recovery-contract`.

use std::{fs, path::Path};

use kaa_devkit_argent::Controller;
use kaa_examples_sigscheme_ots_contract::Ots;
use kaa_examples_sigscheme_ots_testing::*;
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
    // Shows: `contracts/generated/` holds what the compiler writes for the sources as they are, and
    // nothing else: `SigScheme.sil` byte for byte, and `artifact.json`, which the crate ships, the
    // same in everything but the paths of the sources.
    assert_generated_current(&CONTRACTS, &["SigScheme.sil"]);
}

#[test]
fn the_app_holds_one_actor_with_one_entry() {
    // One actor: nothing else can ever sit in the lineage of a one-time-signature sigscheme. One
    // entry: there is one way to spend it, and it asks for a signature over the whole transaction.
    let contracts = &scripts().sil_abi.contracts;
    assert_eq!(contracts.keys().collect::<Vec<_>>(), ["SigScheme"]);
    assert_eq!(contracts["SigScheme"].entries.keys().collect::<Vec<_>>(), ["authorize"]);
    assert!(Ots::ACTOR.ends_with("::SigScheme"));

    // The same in the source.
    let source = read("sigscheme.ag");
    assert_eq!(source.matches("\n    entry ").count(), 1);
    assert_eq!(
        source
            .matches(
                "\n    entry authorize(byte[2] caller_ref, byte[32] next_public_key, byte[1728] signature) emits next: SigScheme {"
            )
            .count(),
        1
    );
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(source.matches("    actor SigScheme;").count(), 1);

    // The entry takes the engine's signing hash of its input for the hash type "all", once, and has
    // the engine verify a signature over exactly those 32 bytes under the public key it holds.
    assert_eq!(source.matches("byte[32] m = OpSigHash(1);").count(), 1);
    assert_eq!(source.matches("OpSigHash(").count(), 1);
    assert_eq!(source.matches("require(OpWotsC(signature, m, public_key));").count(), 1);
    assert_eq!(source.matches("OpWotsC(").count(), 1);
    assert_eq!(
        source.matches("SigSchemeState updated = { public_key: next_public_key };").count(),
        1
    );
}

#[test]
fn the_script_has_no_bound_and_spells_no_hash() {
    let source = read("sigscheme.ag");
    // No bound: the script reads no input or output by index but its own successor's, and it has no
    // loop.
    assert_eq!(source.matches("for (").count(), 0);
    assert_eq!(source.matches("const ").count(), 0);
    assert_eq!(source.matches("tx.inputs").count(), 0);
    assert_eq!(source.matches("tx.outputs").count(), 0);

    // The source checks no signature of a secp256k1 key, so it spells none. And it spells no hash
    // function: the one hash it uses comes from the engine.
    for word in ["pubkey", "checkSig", "checkMsgSig", "datasig", "blake3(", "sha256("] {
        assert_eq!(source.matches(word).count(), 0, "{word}");
    }
    // It is one file: it imports nothing and defines no function.
    assert_eq!(source.matches("import ").count(), 0);
    assert_eq!(source.matches("\nfn ").count(), 0);

    // Every source the tests compile exists, and every source is compiled.
    let mut on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    on_disk.sort();
    let mut listed: Vec<String> = CONTRACTS.sources.iter().map(|name| name.to_string()).collect();
    listed.sort();
    assert_eq!(on_disk, listed);
}

#[test]
fn the_script_size_is_the_recorded_one() {
    assert_eq!(Ots::script_len(scripts()).unwrap(), SCRIPT_BYTES);
    assert_eq!(scripts().sil_abi.contracts["SigScheme"].compiled.bytecode.len(), SCRIPT_BYTES);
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
    let ops = opcodes();
    let places = |code: u8| -> Vec<usize> {
        ops.iter().enumerate().filter(|(_, (value, _))| *value == code).map(|(at, _)| at).collect()
    };
    let hashed = places(codes::OpSigHash);
    assert_eq!(hashed.len(), 1);
    // It is handed one byte, the hash type "all".
    assert_eq!(ops[hashed[0] - 1].1, "OpData1 0x01");
    // The engine verifies one one-time signature, after the signing hash is taken, and the script
    // requires the result.
    let verified = places(codes::OpWotsC);
    assert_eq!(verified.len(), 1);
    assert!(hashed[0] < verified[0]);
    assert_eq!(ops[verified[0] + 1].0, codes::OpVerify);
    // No opcode checks a signature of a secp256k1 key, and none an SLH-DSA signature.
    for code in [
        codes::OpCheckSig,
        codes::OpCheckSigVerify,
        codes::OpCheckSigECDSA,
        codes::OpCheckMultiSig,
        codes::OpCheckMultiSigVerify,
        codes::OpCheckMultiSigECDSA,
        codes::OpCheckSigFromStack,
        codes::OpCheckSigFromStackECDSA,
        codes::OpSphincs,
    ] {
        assert!(ops.iter().all(|(value, _)| *value != code), "opcode {code:#04x}");
    }
}

/// The compiled script in bytes, with its state left blank.
const SCRIPT_BYTES: usize = 141;
