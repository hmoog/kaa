//! The checked-in Silverscript is what the pinned compiler produces, and
//! the script is built from the parts its documents say it is.
//!
//! No transaction runs in this file. It compares files, sizes, sources and
//! the opcodes of the compiled script.

use std::{fs, path::Path, sync::OnceLock};

use kaa_controller_masked_schnorr::{KEY_TAG, MASKED_SCHNORR_CONTROLLER, SOURCES, Scripts};
use kaspa_consensus_core::{hashing::sighash::SigHashReusedValuesUnsync, tx::PopulatedTransaction};
use kaspa_txscript::{opcodes::codes, parse_script};

/// The compiled script in bytes, with its state left blank.
const SCRIPT_BYTES: usize = 191;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join("contracts").join(name)).unwrap()
}

/// The shipped script, and the Silverscript the compiler wrote for it.
struct Built {
    scripts: Scripts,
    silverscript: Vec<(String, String)>,
}

fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let build = tempfile::tempdir().unwrap();
        let scripts = Scripts::compile(build.path()).unwrap();
        let silverscript = scripts
            .masked
            .sil_abi
            .contracts
            .keys()
            .map(|name| {
                let path = build.path().join("masked_schnorr_controller/sil").join(format!("{name}.sil"));
                (format!("{name}.sil"), fs::read_to_string(path).unwrap())
            })
            .collect();
        Built { scripts, silverscript }
    })
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead
/// of comparing against it.
#[test]
fn checked_in_silverscript_is_current() {
    // Shows: `contracts/generated/MaskedSchnorrController.sil` is byte for
    // byte what the compiler writes for the contract as it is, and nothing
    // else lives beside it.
    let generated = root().join("contracts/generated");
    let update = std::env::var_os("KAA_UPDATE_GENERATED").is_some();
    let fresh = &built().silverscript;
    for (name, text) in fresh {
        let path = generated.join(name);
        if update {
            fs::create_dir_all(&generated).unwrap();
            fs::write(&path, text).unwrap();
        }
        let stored =
            fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} is missing: rerun with KAA_UPDATE_GENERATED=1", path.display()));
        assert!(stored == *text, "{} is stale: rerun with KAA_UPDATE_GENERATED=1", path.display());
    }
    let names: Vec<&str> = fresh.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["MaskedSchnorrController.sil"]);
    let present: Vec<String> =
        fs::read_dir(&generated).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(present, names);
}

#[test]
fn the_script_size_is_the_recorded_one() {
    // Shows: the compiled script has the size the documents quote.
    // Printed with `--nocapture`. If this fails, the contract or the
    // compiler changed: read the change, then record the new size here
    // and wherever a document quotes it.
    let bytes = built().scripts.script_bytes().unwrap();
    println!("masked Schnorr controller: {bytes} bytes");
    assert_eq!(bytes, SCRIPT_BYTES);
    assert_eq!(built().scripts.masked.sil_abi.contracts["MaskedSchnorrController"].compiled.bytecode.len(), SCRIPT_BYTES);
}

#[test]
fn the_app_holds_one_actor_with_one_entry() {
    // Shows: one actor, so nothing else can ever sit in the lineage of a
    // masked Schnorr controller. One entry, which takes the key, the
    // signature and the next commitment, in that order.
    let contracts = &built().scripts.masked.sil_abi.contracts;
    assert_eq!(contracts.keys().collect::<Vec<_>>(), ["MaskedSchnorrController"]);
    let entries = &contracts["MaskedSchnorrController"].entries;
    assert_eq!(entries.keys().collect::<Vec<_>>(), ["authorize"]);
    let params: Vec<&str> = entries["authorize"].params.iter().map(|param| param.name.as_str()).collect();
    assert_eq!(params, ["key", "signature", "next_commitment"]);
    assert_eq!(built().scripts.apps()[0].app, "KaaControllerMaskedSchnorr");
    assert_eq!(MASKED_SCHNORR_CONTROLLER, "kaa_controller_masked_schnorr::MaskedSchnorrController");

    // The same in the source.
    let source = read("masked_schnorr_controller.ag");
    assert_eq!(source.matches("\n    entry ").count(), 1);
    assert_eq!(
        source
            .matches(
                "\n    entry authorize(byte[32] key, byte[64] signature, byte[32] next_commitment) emits next: MaskedSchnorrController {"
            )
            .count(),
        1
    );
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(source.matches("\napp KaaControllerMaskedSchnorr {\n    actor MaskedSchnorrController;\n}").count(), 1);
    assert_eq!(source.matches("MaskedSchnorrState updated = { commitment: next_commitment };").count(), 1);

    // Every source the library compiles exists, and every source is
    // compiled.
    let on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    assert_eq!(on_disk, SOURCES);
}

#[test]
fn the_script_reads_no_account_and_no_other_input() {
    // Shows: the script names no other input and no output but its own
    // successor. It reads no covenant ID, imports nothing, has no loop and
    // asks for no other output among the inputs. What binds the account,
    // the assets and every other output is the signature check against
    // the engine's signing hash.
    let source = read("masked_schnorr_controller.ag");
    for absent in ["tx.inputs", "tx.outputs", "OpInputCovenantId", "co_spent", "import ", "for (", "checkMsgSig"] {
        assert_eq!(source.matches(absent).count(), 0, "{absent}");
    }
    let ops = opcodes();
    for code in [codes::OpInputCovenantId, codes::OpOutputCovenantId, codes::OpCovInputCount, codes::OpCovInputIdx] {
        assert!(ops.iter().all(|(value, _)| *value != code), "opcode {code:#04x}");
    }
    // Every opcode that reads an input is handed this input's index, which
    // `OpTxInputIndex` pushes, directly or through `OpDup`.
    let reads = [codes::OpTxInputAmount, codes::OpTxInputScriptSigLen];
    for (at, (value, text)) in ops.iter().enumerate() {
        if reads.contains(value) {
            let before: Vec<u8> = ops[at.saturating_sub(2)..at].iter().map(|(value, _)| *value).collect();
            assert!(before.ends_with(&[codes::OpTxInputIndex]) || before == [codes::OpTxInputIndex, codes::OpDup], "{text} at {at}");
        }
    }
}

#[test]
fn the_compiler_checks_each_argument_and_hands_the_signature_check_the_type_byte_all() {
    // Shows: the compiled script holds one signature check, `OpCheckSig`,
    // handed the 64 bytes of the witness with the byte 0x01 appended and
    // followed by `OpVerify`. No other signature opcode is in it. The
    // length of each argument, 32, 64 and 32 bytes, is checked on entry,
    // before the check. The commitment is one BLAKE3 over the tag, pushed
    // once, and the key.
    let ops = opcodes();
    let found: Vec<usize> = ops.iter().enumerate().filter(|(_, (value, _))| *value == codes::OpCheckSig).map(|(at, _)| at).collect();
    assert_eq!(found.len(), 1);
    let at = found[0];
    // What the check is handed: the signature with 0x01 appended, then
    // the key, picked from the stack.
    let before: Vec<&str> = ops[at - 4..at].iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(before.join(" "), "OpData1 0x01 OpCat Op5 OpPick");
    assert_eq!(ops[at + 1].0, codes::OpVerify);
    for code in [
        codes::OpCheckSigVerify,
        codes::OpCheckSigECDSA,
        codes::OpCheckSigFromStack,
        codes::OpCheckSigFromStackECDSA,
        codes::OpCheckMultiSig,
        codes::OpCheckMultiSigVerify,
        codes::OpCheckMultiSigECDSA,
    ] {
        assert!(ops.iter().all(|(value, _)| *value != code), "opcode {code:#04x}");
    }

    let sized: Vec<&str> = ops
        .windows(3)
        .enumerate()
        .filter(|(_, three)| three[0].0 == codes::OpSize && three[2].0 == codes::OpNumEqualVerify)
        .map(|(start, three)| {
            assert!(start < at);
            three[1].1.as_str()
        })
        .collect();
    assert_eq!(sized, ["OpData1 0x20", "OpData1 0x40", "OpData1 0x20"]);

    let tag = format!("OpData{} 0x{}", KEY_TAG.len(), hex::encode(KEY_TAG));
    assert_eq!(ops.iter().filter(|(_, text)| *text == tag).count(), 1);
    assert_eq!(ops.iter().filter(|(value, _)| *value == codes::OpBlake3).count(), 1);
    let source = read("masked_schnorr_controller.ag");
    assert_eq!(source.matches(&format!("byte[](\"{}\")", std::str::from_utf8(KEY_TAG).unwrap())).count(), 1);
}

#[test]
fn the_tag_is_this_packages_own() {
    // Shows: the tag of the commitment is new. It is none of the
    // one-time-signature controller's `KOA` tags or kaspa-ots-chain's
    // `KOC` tags, and no source of another package in this workspace
    // spells it.
    let tag = std::str::from_utf8(KEY_TAG).unwrap();
    assert!(!tag.starts_with("KOA") && !tag.starts_with("KOC"));
    let workspace = root().join("../..");
    let mut stack = vec![workspace.join("account"), workspace.join("controller")];
    let mut read_files = 0;
    while let Some(path) = stack.pop() {
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") || path.ends_with("controller/masked-schnorr") {
                continue;
            }
            stack.extend(fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
        } else if path.extension().is_some_and(|extension| extension == "ag" || extension == "rs" || extension == "sil") {
            read_files += 1;
            assert!(!fs::read_to_string(&path).unwrap().contains(tag), "{}", path.display());
        }
    }
    assert!(read_files > 20);
}

/// The opcodes of the compiled script, by value, with their text.
fn opcodes() -> Vec<(u8, String)> {
    let bytecode = &built().scripts.masked.sil_abi.contracts["MaskedSchnorrController"].compiled.bytecode;
    parse_script::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(bytecode)
        .map(|opcode| opcode.map(|opcode| (opcode.value(), opcode.to_string())).unwrap())
        .collect()
}
