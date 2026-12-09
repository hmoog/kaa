//! The checked-in Silverscript is what the pinned compiler produces, and
//! the script is built from the parts its documents say it is.
//!
//! The recoverable controller and the placeholder have the same checks in
//! their own package, `kaa-controller-recoverable`.

mod common;

use std::{fs, path::Path};

use common::*;
use kaa_controller_ots::{
    Scripts,
    message::{HELPER_PUBLIC_KEY, HELPER_SECRET, SPEND_TAG},
    scripts::{OTS_CONTROLLER, SOURCES},
};
use kaspa_consensus_core::{hashing::sighash::SigHashReusedValuesUnsync, tx::PopulatedTransaction};
use kaspa_txscript::{opcodes::codes, parse_script};

/// The compiled script in bytes, with its state left blank.
const SCRIPT_BYTES: usize = 6586;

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
        source
            .matches(
                "\n    entry authorize(int account_input, byte[32] previous, byte[32] salt, byte[] proof, byte[32] m, byte[64] helper) emits next: OtsController {"
            )
            .count(),
        1
    );
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp ").count(), 1);
    assert_eq!(source.matches("    actor OtsController;").count(), 1);

    // The entry checks the helper signature against the engine's signing
    // hash and against `m`, and verifies a digest of a message that holds
    // `m`.
    assert_eq!(source.matches("require(checkSig(sig(byte[65](byte[](helper + byte[1](0x01)))), helper_key));").count(), 1);
    assert_eq!(source.matches("require(checkMsgSig(datasig(helper), m, helper_key));").count(), 1);
    assert_eq!(source.matches("byte[] message = byte[](byte[](\"KOA1/spend\") + id + account + guard + previous + m);").count(), 1);
    assert_eq!(source.matches("byte[32] digest = blake3(byte[](byte[](\"KOC2/msg\") + salt + message));").count(), 1);
    assert_eq!(source.matches("byte[32] pk = recover_key(digest, proof);").count(), 1);
    assert_eq!(source.matches("OtsState updated = { guard: previous };").count(), 1);
}

#[test]
fn the_script_has_no_bound_and_holds_the_public_helper_key() {
    let source = read("ots_controller.ag");
    // No loop and no bound: the script reads no input or output by index
    // but its own successor's.
    assert_eq!(source.matches("for (").count(), 0);
    assert_eq!(source.matches("const ").count(), 0);
    assert_eq!(source.matches("tx.inputs").count(), 0);
    assert_eq!(source.matches("tx.outputs").count(), 0);

    // The helper key is spelled once, and it is the public key of the
    // private key 1, which the library signs with.
    let key = format!("pubkey(byte[32](0x{}))", hex::encode(HELPER_PUBLIC_KEY));
    assert_eq!(source.matches(&key).count(), 1);
    assert_eq!(source.matches("helper_key").count(), 3);
    assert_eq!(x_only(&HELPER_SECRET), HELPER_PUBLIC_KEY);
    assert_eq!(HELPER_SECRET[..31], [0; 31]);
    assert_eq!(HELPER_SECRET[31], 1);

    // The message tag is spelled once, where the Rust side expects it.
    let spelled = format!("byte[](\"{}\")", std::str::from_utf8(SPEND_TAG).unwrap());
    assert_eq!(source.matches(&spelled).count(), 1);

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
    assert_eq!(source.matches("import ").count(), 1);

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

/// The opcodes of the compiled script, by value, with their text.
fn opcodes() -> Vec<(u8, String)> {
    let bytecode = &scripts().ots.sil_abi.contracts["OtsController"].compiled.bytecode;
    parse_script::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(bytecode)
        .map(|opcode| opcode.map(|opcode| (opcode.value(), opcode.to_string())).unwrap())
        .collect()
}

#[test]
fn the_compiler_emits_one_check_against_the_engine_and_one_against_the_stack() {
    let ops = opcodes();
    for (code, pushed) in [(codes::OpCheckSig, "OpData1 0x01 OpCat OpOver"), (codes::OpCheckSigFromStack, "Op2 OpPick")] {
        let found: Vec<usize> = ops.iter().enumerate().filter(|(_, (value, _))| *value == code).map(|(at, _)| at).collect();
        assert_eq!(found.len(), 1, "opcode {code:#04x}");
        let at = found[0];
        // What the check is handed, and the `OpVerify` of its `require`.
        let before: Vec<&str> = ops[at - 4..at].iter().map(|(_, text)| text.as_str()).collect();
        assert!(before.join(" ").ends_with(pushed), "{before:?}");
        assert_eq!(ops[at + 1].0, codes::OpVerify);
    }
    // The helper key is pushed once.
    let key = format!("OpData32 0x{}", hex::encode(HELPER_PUBLIC_KEY));
    assert_eq!(ops.iter().filter(|(_, text)| *text == key).count(), 1);
    // The length of the helper, the one argument of 64 bytes, is checked
    // on entry, before either check.
    let sized: Vec<usize> = ops
        .windows(3)
        .enumerate()
        .filter(|(_, three)| three[0].0 == codes::OpSize && three[1].1 == "OpData1 0x40" && three[2].0 == codes::OpNumEqualVerify)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(sized.len(), 1);
    assert!(ops[..sized[0]].iter().all(|(value, _)| *value != codes::OpCheckSig && *value != codes::OpCheckSigFromStack));
}
