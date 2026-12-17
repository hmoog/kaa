//! The checked-in Silverscript is what the pinned compiler produces, and the script is built from
//! the parts its documents say it is.
//!
//! The recovery policy has the same checks in its own crate, `kaa-examples-policy-recovery`.

mod common;

use std::{fs, path::Path};

use common::*;
use kaa_devkit_argent::Controller;
use kaa_examples_sigscheme_ots::Ots;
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
fn checked_in_silverscript_is_current() {
    assert_silverscript_current(&Ots::CONTRACTS, &["SigScheme.sil"]);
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
                "\n    entry authorize(byte[2] caller_ref, int account_input, byte[32] previous, byte[32] salt, byte[] proof) emits next: SigScheme {"
            )
            .count(),
        1
    );
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(source.matches("    actor SigScheme;").count(), 1);

    // The entry takes the engine's signing hash of its input for the hash type "all", once, and
    // verifies a digest of a message that holds it. It writes the digest and the verifier out: see
    // tests/tags.rs.
    assert_eq!(source.matches("byte[32] m = OpSigHash(1);").count(), 1);
    assert_eq!(source.matches("OpSigHash(").count(), 1);
    assert_eq!(
        source.matches("byte[] message = byte[](id + account + guard + previous + m);").count(),
        1
    );
    assert_eq!(
        source.matches("byte[32] digest = blake3(byte[](byte[1](0x01) + salt + message));").count(),
        1
    );
    assert_eq!(source.matches("byte[32] pk = blake3(ends);").count(), 1);
    assert_eq!(source.matches("SigSchemeState updated = { guard: previous };").count(), 1);
}

#[test]
fn the_script_has_no_bound_and_holds_no_key() {
    let source = read("sigscheme.ag");
    // No bound: the script reads no input or output by index but its own successor's. Its two loops
    // are the verifier's, over the 64 chain values of the proof, the body of `recover_key`
    // (tests/tags.rs).
    assert_eq!(source.matches("for (").count(), 2);
    assert_eq!(source.matches("for (group, 0, 4, 4) {").count(), 1);
    assert_eq!(source.matches("for (i, 0, 8, 8) {").count(), 1);
    assert_eq!(source.matches("const ").count(), 0);
    assert_eq!(source.matches("tx.inputs").count(), 0);
    assert_eq!(source.matches("tx.outputs").count(), 0);

    // No key: the script checks no signature of a secp256k1 key, so it spells none. What it holds
    // is a guard, a hash.
    for word in ["pubkey", "checkSig", "checkMsgSig", "datasig"] {
        assert_eq!(source.matches(word).count(), 0, "{word}");
    }

    // Every source the build copies exists, and every source is copied.
    let mut on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    on_disk.sort();
    let mut listed: Vec<String> =
        Ots::CONTRACTS.sources.iter().map(|name| name.to_string()).collect();
    listed.sort();
    assert_eq!(on_disk, listed);
}

#[test]
fn the_verifier_is_imported_from_its_own_file() {
    // The script imports the verifier from `ots.ag` beside it, and from nowhere else.
    let source = read("sigscheme.ag");
    assert_eq!(source.matches("import \"ots.ag\";").count(), 1);
    assert_eq!(source.matches("import ").count(), 1);
    assert_eq!(source.matches("\nfn ").count(), 0);

    // `ots.ag` holds functions and nothing else, and it defines the verifier once.
    let verifier = read("ots.ag");
    assert_eq!(
        verifier.matches("\nfn recover_key(byte[32] digest, byte[] proof) -> byte[32] {").count(),
        1
    );
    for word in ["import ", "\nstate ", "\nactor ", "\napp ", "entry "] {
        assert_eq!(verifier.matches(word).count(), 0, "{word}");
    }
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
fn the_compiled_script_takes_one_signing_hash_and_checks_no_signature_of_a_key() {
    let ops = opcodes();
    let found: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, (value, _))| *value == codes::OpSigHash)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(found.len(), 1);
    // It is handed one byte, the hash type "all".
    assert_eq!(ops[found[0] - 1].1, "OpData1 0x01");
    // No opcode checks a signature of a secp256k1 key, and neither of the engine's own
    // post-quantum checks stands in the script: the one-time signature is verified in script.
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
        codes::OpWotsC,
    ] {
        assert!(ops.iter().all(|(value, _)| *value != code), "opcode {code:#04x}");
    }
}

/// The compiled script in bytes, with its state left blank.
const SCRIPT_BYTES: usize = 6469;
