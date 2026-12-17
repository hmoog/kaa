//! The tags of this crate.
//!
//! Each hash this crate tags carries one byte of its own: a private constant of
//! `src/one_time_signature.rs`, spelled in the one Rust function that makes that hash, in one of
//! its types under `src/one_time_signature/`, and nowhere else in Rust. No other file under `src/`
//! declares a byte constant. No two are the same. The two that a script computes are written out in
//! this crate's script, `contracts/sigscheme.ag`, with the same bytes. The first test reads that
//! from the sources. The second runs the script's own expressions against the bytes the Rust
//! functions give, in a fixture the test writes from the text of `contracts/sigscheme.ag`.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant rules on. It is not
//! acceptance by a node. Every key is a public test value.

mod common;

use std::{collections::BTreeMap, fs, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, InputSigScript, state};
use common::*;
use kaa_devkit_argent::{ArtifactExt, Kit};
use kaa_devkit_wallet::{Coin, TransactionExt, Word};
use kaa_examples_sigscheme_ots::{Signature, SigningKey};
use kaspa_consensus_core::tx::{CovenantBinding, TransactionOutput};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap()
}

/// The signature module: `src/one_time_signature.rs`, then the files of its types under
/// `src/one_time_signature/`.
fn signature_module() -> String {
    let mut types: Vec<String> = fs::read_dir(root().join("src/one_time_signature"))
        .unwrap()
        .map(|entry| {
            format!("src/one_time_signature/{}", entry.unwrap().file_name().to_str().unwrap())
        })
        .collect();
    types.sort();
    assert!(!types.is_empty());
    let mut files = vec!["src/one_time_signature.rs".to_string()];
    files.extend(types);
    files.iter().map(|file| read(file)).collect::<Vec<_>>().join("\n")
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

/// The name of the function whose body holds line `at`: the nearest `fn` above it.
fn function_around<'a>(lines: &[&'a str], at: usize) -> &'a str {
    let line = lines[..at]
        .iter()
        .rev()
        .find(|line| {
            let line = line.trim_start();
            line.starts_with("fn ")
                || line.starts_with("pub fn ")
                || line.starts_with("pub(super) fn ")
        })
        .unwrap();
    let name = line
        .trim_start()
        .trim_start_matches("pub(super) ")
        .trim_start_matches("pub ")
        .trim_start_matches("fn ");
    &name[..name.find('(').unwrap()]
}

/// `source` without its comment lines.
fn code_of(source: &str) -> String {
    let code: Vec<&str> =
        source.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
    code.join("\n")
}

#[test]
fn every_tag_is_one_private_byte_spelled_in_one_function_and_in_the_crates_script() {
    let source = signature_module();
    let lines: Vec<&str> = source.lines().collect();
    let script = read("contracts/sigscheme.ag");
    let mut bytes = Vec::new();
    for (name, rust, in_script) in TAGS {
        // Declared once, private, as one byte.
        let declared: Vec<&str> = lines
            .iter()
            .filter(|line| line.contains(&format!("const {name}: ")))
            .copied()
            .collect();
        assert_eq!(declared.len(), 1, "{name}");
        let byte = declared[0]
            .strip_prefix(&format!("const {name}: u8 = 0x"))
            .and_then(|rest| rest.strip_suffix(';'))
            .unwrap();
        let byte = u8::from_str_radix(byte, 16).unwrap();
        bytes.push(byte);
        // Spelled once, in the function that makes the hash.
        let spelled: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                line.contains(&format!("[{name}]")) && !line.trim_start().starts_with("//")
            })
            .map(|(at, _)| at)
            .collect();
        assert_eq!(spelled.len(), 1, "{name}");
        assert_eq!(function_around(&lines, spelled[0]), rust, "{name}");
        // In the script, the same byte: as often as the script computes that hash.
        let literal = format!("byte[1](0x{byte:02x})");
        assert_eq!(code_of(&script).matches(&literal).count(), in_script, "{name}");
    }
    // No two tags of the crate are the same.
    let mut distinct = bytes.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), bytes.len(), "{bytes:?}");

    // No other source of the crate declares a byte constant.
    for file in sources_but("src/one_time_signature.rs") {
        assert_eq!(read(&file).matches(": u8 = ").count(), 0, "{file}");
    }

    // The script writes the two hashes out: the message hash a key signs, and a guard over the
    // guard that follows and over zero.
    let (spend, link) = (bytes[0], bytes[1]);
    let mut rest = script.clone();
    for written in [
        format!("        byte[32] digest = blake3(byte[](byte[1](0x{spend:02x}) + message));\n"),
        format!("        if (blake3(byte[](byte[1](0x{link:02x}) + previous + pk)) != guard) {{\n"),
        format!(
            "            require(blake3(byte[](byte[1](0x{link:02x}) + zero + pk)) == guard);\n"
        ),
    ] {
        assert_eq!(rest.matches(&written).count(), 1, "{written}");
        rest = rest.replacen(&written, "", 1);
    }
    // Apart from them the code of the script hashes nothing and spells no tag.
    let code = code_of(&rest);
    assert_eq!(code.matches("blake3(").count(), 0);
    for byte in bytes {
        let literal = format!("byte[1](0x{byte:02x})");
        assert_eq!(code.matches(&literal).count(), 0, "{literal}");
    }
}

// ---------------------------------------------------------------------------
// The fixture
// ---------------------------------------------------------------------------

/// A fixture contract, compiled: its app, the actor by its qualified name and the contract.
struct Fixture {
    artifact: Artifact,
    actor: &'static str,
    contract: &'static str,
}

/// The one line of `source` that holds `marker`, without its indentation.
fn line_with<'a>(source: &'a str, marker: &str) -> &'a str {
    let found: Vec<&str> = source.lines().filter(|line| line.contains(marker)).collect();
    assert_eq!(found.len(), 1, "{marker}");
    found[0].trim_start()
}

/// The hashes of `contracts/sigscheme.ag`, copied out of it as they stand there, each in an entry
/// of a fixture this function writes. Each entry passes only if the expression gives the bytes
/// handed in.
fn script_expressions() -> &'static Fixture {
    static BUILT: OnceLock<Fixture> = OnceLock::new();
    BUILT.get_or_init(|| {
        let script = read("contracts/sigscheme.ag");
        // What the one line with `marker` holds between `start` and `end`.
        let between = |marker: &str, start: &str, end: &str| -> String {
            let line = line_with(&script, marker);
            line.strip_prefix(start).and_then(|rest| rest.strip_suffix(end)).unwrap().to_string()
        };
        let digest = between("byte[32] digest = ", "byte[32] digest = ", ";");
        let link = between(" != guard) {", "if (", " != guard) {");
        let zero_link = between(" == guard);", "require(", " == guard);");
        let entry = |name: &str, params: &str, expression: &str| {
            [
                format!(
                    "    entry {name}({params}, byte[32] expected) emits next: Expressions {{\n"
                ),
                format!("        require({expression} == expected);\n"),
                "        require(next.value == self.value);\n".to_string(),
                "        become next <- self;\n    }\n".to_string(),
            ]
            .concat()
        };
        let source = [
            "state ExpressionsState {\n    byte[32] unused;\n}\n\n".to_string(),
            "actor Expressions owns ExpressionsState {\n".to_string(),
            entry("spend_digest_is", "byte[] message", &digest),
            entry("link_is", "byte[32] previous, byte[32] pk", &link),
            entry("zero_link_is", "byte[32] zero, byte[32] pk", &zero_link),
            "}\n\napp KaaExpressionsFixture {\n    actor Expressions;\n}\n".to_string(),
        ]
        .concat();
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("expressions.ag"), source).unwrap();
        let artifact = argent::build_file(
            directory.path().join("expressions.ag"),
            directory.path().join("build"),
        )
        .unwrap();
        Fixture { artifact, actor: "kaa_expressions_fixture::Expressions", contract: "Expressions" }
    })
}

fn fixture_state() -> BTreeMap<String, ArtifactValue> {
    state! { unused: [0u8; 32] }
}

/// Open `fixture` and spend it through `entry` with `args`: whether its script passes.
fn passes(kit: &Kit<'_>, fixture: &Fixture, entry: &str, args: &[ArtifactValue]) -> bool {
    let script = kit.script_public_key_for_actor(fixture.actor, fixture_state()).unwrap();
    let tx = kit
        .genesis(
            &Coin::funding(0x70, 5, RESERVE + FEE),
            InputSigScript::ordinary(),
            script.clone(),
            RESERVE,
            &[],
        )
        .unwrap();
    let (id, coin) = tx.verify_singleton_genesis(&script).unwrap();
    let signature_script = fixture
        .artifact
        .entry_signature_script(fixture.contract, fixture_state(), entry, args)
        .unwrap();
    let mut successor =
        TransactionOutput::new(coin.utxo.amount, coin.utxo.script_public_key.clone());
    successor.covenant = Some(CovenantBinding::new(0, id));
    let (tx, entries) = raw(&[Extra { coin, signature_script }], &[successor]);
    tx.run(&entries, 0).is_ok()
}

fn bytes(value: &[u8]) -> ArtifactValue {
    ArtifactValue::Bytes(value.to_vec())
}

/// `word` with one bit changed.
fn flipped(mut word: Word) -> Word {
    word[31] ^= 1;
    word
}

#[test]
fn each_tagged_hash_gives_the_same_bytes_in_rust_and_in_the_script() {
    let fixture = script_expressions();
    let kit = Kit::new(&[scripts(), &fixture.artifact]).unwrap();
    let chain = Chain::new(0x60, 2);
    let pk = chain.key(0).public_key();
    // A message of the length the script signs, with every byte different.
    let message: Vec<u8> = (0..160).map(|i| i as u8).collect();
    let digest = Signature::spend_digest(&message);

    // The message hash a one-time key signs.
    let digest_is = |expected: Word| {
        passes(&kit, fixture, "spend_digest_is", &[bytes(&message), bytes(&expected)])
    };
    assert!(digest_is(digest));
    // Each entry refuses any other bytes, so a pass is a comparison.
    assert!(!digest_is(flipped(digest)));
    // A guard, over the guard that follows and over zero: the script has one expression for each.
    for (entry, previous) in [("link_is", chain.after(0)), ("zero_link_is", [0; 32])] {
        let link_is = |expected: Word| {
            passes(&kit, fixture, entry, &[bytes(&previous), bytes(&pk), bytes(&expected)])
        };
        assert!(link_is(SigningKey::link(previous, pk)), "{entry}");
        assert!(!link_is(flipped(SigningKey::link(previous, pk))), "{entry}");
    }
}

/// Each tag of `src/one_time_signature.rs`, the Rust function that spells it, and how often
/// `contracts/sigscheme.ag` spells it: once for each time the script computes that hash.
const TAGS: [(&str, &str, usize); 4] = [
    ("SPEND", "spend_digest", 1),
    ("LINK", "link", 2),
    ("START", "start", 0),
    ("SEED", "public_seed", 0),
];
