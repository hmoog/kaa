//! The checked-in Silverscript is what the pinned compiler produces, and the script is built from
//! the parts its documents say it is.
//!
//! No transaction runs in this file. It compares files, sizes, sources and the opcodes of the
//! compiled script.

use std::{fs, path::Path, sync::OnceLock};

use kaa_devkit_argent::{Compiled, Controller};
use kaa_examples_sigscheme_schnorr_masked::SchnorrMasked;
use kaspa_consensus_core::{hashing::sighash::SigHashReusedValuesUnsync, tx::PopulatedTransaction};
use kaspa_txscript::{opcodes::codes, parse_script};

/// The compiled script in bytes, with its state left blank.
const SCRIPT_BYTES: usize = 170;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(name: &str) -> String {
    fs::read_to_string(root().join("contracts").join(name)).unwrap()
}

/// Every Rust file under `src/` but `except`, by its path in the crate.
fn sources_but(except: &str) -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                out.push(path.strip_prefix(root()).unwrap().to_str().unwrap().to_string());
            }
        }
    }
    let mut files = Vec::new();
    walk(&root().join("src"), &mut files);
    assert!(
        files.iter().any(|file| file == except) && files.iter().any(|file| file == "src/lib.rs"),
        "{files:?}"
    );
    files.retain(|file| file != except);
    files.sort();
    files
}

/// The shipped script, and the Silverscript the compiler wrote for it.
struct Built {
    scripts: Compiled,
    silverscript: Vec<(String, String)>,
}

fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let build = tempfile::tempdir().unwrap();
        let scripts = SchnorrMasked::CONTRACTS.compile(build.path()).unwrap();
        let silverscript = scripts
            .artifact
            .sil_abi
            .contracts
            .keys()
            .map(|name| {
                let path = build.path().join("sigscheme/sil").join(format!("{name}.sil"));
                (format!("{name}.sil"), fs::read_to_string(path).unwrap())
            })
            .collect();
        Built { scripts, silverscript }
    })
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead of comparing against it.
#[test]
fn checked_in_silverscript_is_current() {
    // Shows: `contracts/generated/SigScheme.sil` is byte for byte what the compiler writes for the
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
    assert_eq!(names, ["SigScheme.sil"]);
    let present: Vec<String> = fs::read_dir(&generated)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(present, names);
}

#[test]
fn the_script_size_is_the_recorded_one() {
    // Shows: the compiled script has the size the documents quote. Printed with `--nocapture`. If
    // this fails, the contract or the compiler changed: read the change, then record the new size
    // here and wherever a document quotes it.
    let bytes = built().scripts.script_len().unwrap();
    println!("masked Schnorr sigscheme: {bytes} bytes");
    assert_eq!(bytes, SCRIPT_BYTES);
    assert_eq!(
        built().scripts.artifact.sil_abi.contracts["SigScheme"].compiled.bytecode.len(),
        SCRIPT_BYTES
    );
}

#[test]
fn the_app_holds_one_actor_with_one_entry() {
    // Shows: one actor, so nothing else can ever sit in the lineage of a masked Schnorr sigscheme.
    // One entry, which takes its caller's request, the key, the signature and the next commitment,
    // in that order.
    let contracts = &built().scripts.artifact.sil_abi.contracts;
    assert_eq!(contracts.keys().collect::<Vec<_>>(), ["SigScheme"]);
    let entries = &contracts["SigScheme"].entries;
    assert_eq!(entries.keys().collect::<Vec<_>>(), ["authorize"]);
    let params: Vec<&str> =
        entries["authorize"].params.iter().map(|param| param.name.as_str()).collect();
    assert_eq!(params, ["request", "key", "signature", "next_commitment"]);
    assert_eq!(built().scripts.artifact.app, "KaaExamplesSigschemeSchnorrMasked");
    assert_eq!(SchnorrMasked::ACTOR, "kaa_examples_sigscheme_schnorr_masked::SigScheme");

    // The same in the source.
    let source = read("sigscheme.ag");
    assert_eq!(source.matches("\n    entry ").count(), 1);
    assert_eq!(
        source
            .matches("\n    entry authorize(byte[2] request, byte[32] key, byte[64] signature, byte[32] next_commitment) emits next: SigScheme {")
            .count(),
        1
    );
    assert_eq!(source.matches("\nactor ").count(), 1);
    assert_eq!(
        source
            .matches("\napp KaaExamplesSigschemeSchnorrMasked {\n    actor SigScheme;\n}")
            .count(),
        1
    );
    assert_eq!(
        source.matches("SigSchemeState updated = { commitment: next_commitment };").count(),
        1
    );

    // Every source the library compiles exists, and every source is compiled.
    let mut on_disk: Vec<String> = fs::read_dir(root().join("contracts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ag"))
        .collect();
    on_disk.sort();
    let mut sources = SchnorrMasked::CONTRACTS.sources.to_vec();
    sources.sort();
    assert_eq!(on_disk, sources);
    // `sigscheme.ag` imports nothing. `commitment.ag` holds one function, for other crates to
    // import, and nothing an app holds.
    assert_eq!(source.matches("import ").count(), 0);
    let commitment = read("commitment.ag");
    assert_eq!(commitment.matches("\nfn ").count(), 1);
    for absent in ["import ", "state ", "actor ", "app ", "entry "] {
        assert_eq!(commitment.matches(absent).count(), 0, "{absent}");
    }
}

#[test]
fn the_script_reads_no_account_and_no_other_input() {
    // Shows: the script names no other input and no output but its own successor. It reads no
    // covenant ID, has no loop and asks for no other output among the inputs. What binds the
    // account, the coins and every other output is the signature check against the engine's signing
    // hash.
    for absent in
        ["tx.inputs", "tx.outputs", "OpInputCovenantId", "co_spent", "for (", "checkMsgSig"]
    {
        for name in SchnorrMasked::CONTRACTS.sources {
            assert_eq!(read(name).matches(absent).count(), 0, "{absent} in {name}");
        }
    }
    let ops = opcodes();
    for code in [
        codes::OpInputCovenantId,
        codes::OpOutputCovenantId,
        codes::OpCovInputCount,
        codes::OpCovInputIdx,
    ] {
        assert!(ops.iter().all(|(value, _)| *value != code), "opcode {code:#04x}");
    }
    // Every opcode that reads an input is handed this input's index, which `OpTxInputIndex` pushes,
    // directly or through `OpDup`.
    let reads = [codes::OpTxInputAmount, codes::OpTxInputScriptSigLen];
    for (at, (value, text)) in ops.iter().enumerate() {
        if reads.contains(value) {
            let before: Vec<u8> =
                ops[at.saturating_sub(2)..at].iter().map(|(value, _)| *value).collect();
            assert!(
                before.ends_with(&[codes::OpTxInputIndex])
                    || before == [codes::OpTxInputIndex, codes::OpDup],
                "{text} at {at}"
            );
        }
    }
}

#[test]
fn the_compiler_checks_each_argument_and_hands_the_signature_check_the_type_byte_all() {
    // Shows: the compiled script holds one signature check, `OpCheckSig`, handed the 64 bytes of
    // the witness with the byte 0x01 appended and followed by `OpVerify`. No other signature opcode
    // is in it. The length of each argument, 32, 64 and 32 bytes, is checked on entry, before the
    // check. The commitment is one BLAKE3 over the one-byte tag and the key.
    let ops = opcodes();
    let found: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, (value, _))| *value == codes::OpCheckSig)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(found.len(), 1);
    let at = found[0];
    // What the check is handed: the signature with 0x01 appended, then the key, picked from the
    // stack.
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
    assert_eq!(sized, ["Op2", "OpData1 0x20", "OpData1 0x40", "OpData1 0x20"]);

    let hashed: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, (value, _))| *value == codes::OpBlake3)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(hashed.len(), 1);
    // What it hashes: the tag, pushed as one byte, and the key, picked from the witness's arguments
    // on the stack.
    let before: Vec<&str> =
        ops[hashed[0] - 4..hashed[0]].iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(before.join(" "), "OpData1 0x01 Op5 OpPick OpCat");
}

#[test]
fn the_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_crates_script() {
    // Shows: the crate's one tag, the key tag of the commitment, is a private one-byte constant of
    // `src/schnorr_masked_state.rs`, spelled once, in `SchnorrMaskedState::commitment`. In Argent
    // the same byte is spelled once, in `key_commitment` of `contracts/commitment.ag`, for other
    // crates to import. The crate's own script, `sigscheme.ag`, writes the commitment out: its
    // expression is the body of `key_commitment` with the witness's key as the argument, and apart
    // from it the script hashes nothing and spells the byte once more, as the hash type it appends
    // to the signature. Crates number their tags each for themselves, so the byte says nothing
    // about the tags of another crate.
    // `the_script_and_key_commitment_make_the_commitment_the_library_makes` in tests/spend.rs runs
    // the script's expression and the Argent function against the bytes of the Rust function.
    let signing = fs::read_to_string(root().join("src/schnorr_masked_state.rs")).unwrap();
    let declared: Vec<&str> = signing.lines().filter(|line| line.contains("const KEY: ")).collect();
    assert_eq!(declared, ["const KEY: u8 = 0x01;"]);
    let lines: Vec<&str> = signing.lines().collect();
    let spelled: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains("[KEY]") && !line.trim_start().starts_with("//"))
        .map(|(at, _)| at)
        .collect();
    assert_eq!(spelled.len(), 1);
    let function = lines[..spelled[0]]
        .iter()
        .rev()
        .map(|line| line.trim_start())
        .find(|line| line.starts_with("pub fn ") || line.starts_with("fn "))
        .unwrap();
    assert!(function.starts_with("pub fn commitment("), "{function}");
    for name in sources_but("src/schnorr_masked_state.rs") {
        assert_eq!(
            fs::read_to_string(root().join(&name)).unwrap().matches(": u8 = ").count(),
            0,
            "{name}"
        );
    }

    let commitment = read("commitment.ag");
    assert_eq!(commitment.matches("byte[1](0x01)").count(), 1);
    let body = "    return blake3(byte[](byte[1](0x01) + key));";
    assert_eq!(
        commitment
            .matches(&format!("\nfn key_commitment(byte[32] key) -> byte[32] {{\n{body}\n}}"))
            .count(),
        1
    );

    // The script's expression is that body, with the witness's argument, also named `key`, in place
    // of the parameter.
    let expression =
        body.trim().strip_prefix("return ").and_then(|rest| rest.strip_suffix(';')).unwrap();
    let source = read("sigscheme.ag");
    let written = format!("require({expression} == commitment);");
    assert_eq!(source.matches(&written).count(), 1);
    let rest = source.replacen(&written, "", 1);
    let code: Vec<&str> =
        rest.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
    let code = code.join("\n");
    assert_eq!(code.matches("blake3(").count(), 0);
    assert_eq!(code.matches("key_commitment(").count(), 0);
    assert_eq!(code.matches("byte[1](0x01)").count(), 1);
    assert_eq!(code.matches("signature + byte[1](0x01)").count(), 1);
}

/// The opcodes of the compiled script, by value, with their text.
fn opcodes() -> Vec<(u8, String)> {
    let bytecode = &built().scripts.artifact.sil_abi.contracts["SigScheme"].compiled.bytecode;
    parse_script::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(bytecode)
        .map(|opcode| opcode.map(|opcode| (opcode.value(), opcode.to_string())).unwrap())
        .collect()
}
