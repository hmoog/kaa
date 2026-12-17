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

/// The compiled script in bytes, with its state left blank.
const SCRIPT_BYTES: usize = 6540;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join("contracts").join(name)).unwrap()
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead of comparing against it.
#[test]
fn checked_in_silverscript_is_current() {
    let build = tempfile::tempdir().unwrap();
    let ots = Ots::CONTRACTS.compile(build.path()).unwrap();
    let generated = root().join("contracts/generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let mut names = Vec::new();
    for name in ots.artifact.sil_abi.contracts.keys() {
        let fresh =
            fs::read_to_string(build.path().join("sigscheme/sil").join(format!("{name}.sil")))
                .unwrap();
        let path = generated.join(format!("{name}.sil"));
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, &fresh).unwrap();
        }
        let stored =
            fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is missing", path.display()));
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
    names.sort();
    assert_eq!(present, names);
}

#[test]
fn the_app_holds_one_actor_with_one_entry() {
    // One actor: nothing else can ever sit in the lineage of a one-time-signature sigscheme. One
    // entry: there is one way to spend it, and it asks for a signature over the whole transaction.
    let contracts = &scripts().artifact.sil_abi.contracts;
    assert_eq!(contracts.keys().collect::<Vec<_>>(), ["SigScheme"]);
    assert_eq!(contracts["SigScheme"].entries.keys().collect::<Vec<_>>(), ["authorize"]);
    assert!(Ots::ACTOR.ends_with("::SigScheme"));

    // The same in the source.
    let source = read("sigscheme.ag");
    assert_eq!(source.matches("\n    entry ").count(), 1);
    assert_eq!(
        source
            .matches(
                "\n    entry authorize(byte[2] request, int account_input, byte[32] previous, byte[32] salt, byte[] proof, byte[32] m, byte[64] helper) emits next: SigScheme {"
            )
            .count(),
        1
    );
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(source.matches("    actor SigScheme;").count(), 1);

    // The entry checks the helper signature against the engine's signing hash and against `m`, and
    // verifies a digest of a message that holds `m`. It writes the digest and the verifier out: see
    // tests/tags.rs.
    assert_eq!(
        source
            .matches(
                "require(checkSig(sig(byte[65](byte[](helper + byte[1](0x01)))), helper_key));"
            )
            .count(),
        1
    );
    assert_eq!(source.matches("require(checkMsgSig(datasig(helper), m, helper_key));").count(), 1);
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
fn the_script_has_no_bound_and_holds_the_public_helper_key() {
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

    // The helper key is spelled once, and it is the public key of the private key 1, which the
    // library signs with.
    let key = format!("pubkey(byte[32](0x{}))", hex::encode(Ots::HELPER_PUBLIC_KEY));
    assert_eq!(source.matches(&key).count(), 1);
    assert_eq!(source.matches("helper_key").count(), 3);
    let keypair =
        secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, &Ots::HELPER_SECRET).unwrap();
    assert_eq!(keypair.x_only_public_key().0.serialize(), Ots::HELPER_PUBLIC_KEY);
    assert_eq!(Ots::HELPER_SECRET[..31], [0; 31]);
    assert_eq!(Ots::HELPER_SECRET[31], 1);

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
    assert_eq!(scripts().script_len().unwrap(), SCRIPT_BYTES);
    assert_eq!(
        scripts().artifact.sil_abi.contracts["SigScheme"].compiled.bytecode.len(),
        SCRIPT_BYTES
    );
}

/// The opcodes of the compiled script, by value, with their text.
fn opcodes() -> Vec<(u8, String)> {
    let bytecode = &scripts().artifact.sil_abi.contracts["SigScheme"].compiled.bytecode;
    parse_script::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(bytecode)
        .map(|opcode| opcode.map(|opcode| (opcode.value(), opcode.to_string())).unwrap())
        .collect()
}

#[test]
fn the_compiler_emits_one_check_against_the_engine_and_one_against_the_stack() {
    let ops = opcodes();
    for (code, pushed) in [
        (codes::OpCheckSig, "OpData1 0x01 OpCat OpOver"),
        (codes::OpCheckSigFromStack, "Op2 OpPick"),
    ] {
        let found: Vec<usize> = ops
            .iter()
            .enumerate()
            .filter(|(_, (value, _))| *value == code)
            .map(|(at, _)| at)
            .collect();
        assert_eq!(found.len(), 1, "opcode {code:#04x}");
        let at = found[0];
        // What the check is handed, and the `OpVerify` of its `require`.
        let before: Vec<&str> = ops[at - 4..at].iter().map(|(_, text)| text.as_str()).collect();
        assert!(before.join(" ").ends_with(pushed), "{before:?}");
        assert_eq!(ops[at + 1].0, codes::OpVerify);
    }
    // The helper key is pushed once.
    let key = format!("OpData32 0x{}", hex::encode(Ots::HELPER_PUBLIC_KEY));
    assert_eq!(ops.iter().filter(|(_, text)| *text == key).count(), 1);
    // The length of the helper, the one argument of 64 bytes, is checked on entry, before either
    // check.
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
    assert!(
        ops[..sized[0]]
            .iter()
            .all(|(value, _)| *value != codes::OpCheckSig && *value != codes::OpCheckSigFromStack)
    );
}
