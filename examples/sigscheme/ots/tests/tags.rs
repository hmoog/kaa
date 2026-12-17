//! The tags of this crate.
//!
//! Each hash this crate tags carries one byte of its own: a private constant of
//! `src/one_time_signature.rs`, spelled in the one Rust function that makes that hash, in that file
//! or in one of its types under `src/one_time_signature/`, and nowhere else in Rust. No other file
//! under `src/` declares a byte constant. No two are the same. The three that a script computes
//! have a function in `contracts/ots.ag` with the same byte, for other crates to import. This
//! crate's own script, `contracts/sigscheme.ag`, writes the three out itself: each expression is
//! the body of the Argent function with the script's arguments in place of its parameters. The
//! first test reads that from the sources. The second runs, for each of the three hashes, the
//! Argent function and the script's own expression against the bytes the Rust function gives: the
//! functions in a fixture, [`tests/contracts/hashes.ag`](contracts/hashes.ag), and the script's
//! expressions in a fixture the test writes from the text of `contracts/sigscheme.ag`.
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

/// The parameter names and the body lines of function `name` of an Argent source: the lines between
/// its `fn` line and its closing brace.
fn function<'a>(source: &'a str, name: &str) -> (Vec<&'a str>, Vec<&'a str>) {
    let lines: Vec<&str> = source.lines().collect();
    let opened: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with(&format!("fn {name}(")))
        .map(|(at, _)| at)
        .collect();
    assert_eq!(opened.len(), 1, "{name}");
    let signature = lines[opened[0]];
    let params = &signature[signature.find('(').unwrap() + 1..signature.find(')').unwrap()];
    let params = params.split(", ").map(|param| param.rsplit(' ').next().unwrap()).collect();
    let closed = opened[0] + lines[opened[0]..].iter().position(|line| *line == "}").unwrap();
    (params, lines[opened[0] + 1..closed].to_vec())
}

/// `text` with every identifier in `from` replaced by the one at the same place in `to`, all at
/// once. A run of letters, digits and underscores is one word, so a hexadecimal literal is never
/// touched.
fn substitute(text: &str, from: &[&str], to: &[&str]) -> String {
    let mut out = String::new();
    let mut word = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        match from.iter().position(|name| *name == word) {
            Some(at) => out.push_str(to[at]),
            None => out.push_str(&word),
        }
        word.clear();
        out.push(c);
    }
    out.pop();
    out
}

/// What a call of the one-line Argent function `name` with `args` computes: its returned expression
/// with the arguments in place of the parameters.
fn expression(source: &str, name: &str, args: &[&str]) -> String {
    let (params, body) = function(source, name);
    assert_eq!(body.len(), 1, "{name}");
    let returned =
        body[0].trim().strip_prefix("return ").and_then(|rest| rest.strip_suffix(';')).unwrap();
    substitute(returned, &params, args)
}

/// The body of `recover_key` as an entry holds it: each line indented once more, and the returned
/// key bound to `pk`.
fn verifier_body(source: &str) -> String {
    let (params, body) = function(source, "recover_key");
    assert_eq!(params, ["digest", "proof"]);
    let mut lines: Vec<String> = body
        .iter()
        .map(|line| if line.is_empty() { String::new() } else { format!("    {line}") })
        .collect();
    let last = lines.last_mut().unwrap();
    assert_eq!(last, "        return blake3(ends);");
    *last = "        byte[32] pk = blake3(ends);".to_string();
    lines.join("\n")
}

#[test]
fn every_tag_is_one_private_byte_spelled_in_its_two_functions_and_in_the_crates_script() {
    let source = signature_module();
    let lines: Vec<&str> = source.lines().collect();
    let verifier = read("contracts/ots.ag");
    let verifier_lines: Vec<&str> = verifier.lines().collect();
    let mut bytes = Vec::new();
    for (name, rust, argent) in TAGS {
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
        // In Argent, the same byte, spelled once, in the function of the same hash.
        let literal = format!("byte[1](0x{byte:02x})");
        let spelled: Vec<usize> = verifier_lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.contains(&literal))
            .map(|(at, _)| at)
            .collect();
        match argent {
            Some(function) => {
                assert_eq!(spelled.len(), 1, "{name}");
                assert_eq!(function_around(&verifier_lines, spelled[0]), function, "{name}");
            }
            None => assert!(spelled.is_empty(), "{name}"),
        }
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

    // The crate's own script writes the three hashes out instead of calling the functions. Each is
    // the body of the function with the script's arguments in place of the parameters: the digest a
    // key signs, the public key recovered from a proof, and a guard over the guard that follows and
    // over zero.
    let script = read("contracts/sigscheme.ag");
    let mut rest = script.clone();
    for written in [
        format!(
            "        byte[32] digest = {};\n",
            expression(&verifier, "spend_digest", &["salt", "message"])
        ),
        format!("{}\n", verifier_body(&verifier)),
        format!(
            "        if ({} != guard) {{\n",
            expression(&verifier, "link", &["previous", "pk"])
        ),
        format!(
            "            require({} == guard);\n",
            expression(&verifier, "link", &["zero", "pk"])
        ),
    ] {
        assert_eq!(rest.matches(&written).count(), 1, "{written}");
        rest = rest.replacen(&written, "", 1);
    }
    // Apart from them the code of the script calls no function of `ots.ag` that makes a tagged
    // hash, hashes nothing and spells no tag. The one byte 0x01 left is the hash type the script
    // appends to the helper signature.
    let code: Vec<&str> =
        rest.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
    let code = code.join("\n");
    for call in ["spend_digest(", "recover_key(", "link("] {
        assert_eq!(code.matches(call).count(), 0, "{call}");
    }
    assert_eq!(code.matches("blake3(").count(), 0);
    for byte in bytes {
        let literal = format!("byte[1](0x{byte:02x})");
        let left = if byte == 0x01 { 1 } else { 0 };
        assert_eq!(code.matches(&literal).count(), left, "{literal}");
    }
    assert_eq!(code.matches("helper + byte[1](0x01)").count(), 1);
}

// ---------------------------------------------------------------------------
// The fixtures
// ---------------------------------------------------------------------------

/// A fixture contract, compiled: its app, the actor by its qualified name and the contract.
struct Fixture {
    artifact: Artifact,
    actor: &'static str,
    contract: &'static str,
}

/// The functions of `contracts/ots.ag`, in `tests/contracts/hashes.ag`.
fn functions() -> &'static Fixture {
    static BUILT: OnceLock<Fixture> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        let artifact = argent::build_file(
            root().join("tests/contracts/hashes.ag"),
            directory.path().join("hashes"),
        )
        .unwrap();
        Fixture { artifact, actor: "kaa_hashes_fixture::Hashes", contract: "Hashes" }
    })
}

/// The one line of `source` that holds `marker`, without its indentation.
fn line_with<'a>(source: &'a str, marker: &str) -> &'a str {
    let found: Vec<&str> = source.lines().filter(|line| line.contains(marker)).collect();
    assert_eq!(found.len(), 1, "{marker}");
    found[0].trim_start()
}

/// The expressions of `contracts/sigscheme.ag`, copied out of it as they stand there, each in an
/// entry of a fixture this function writes. Each entry passes only if the expression gives the
/// bytes handed in.
fn script_expressions() -> &'static Fixture {
    static BUILT: OnceLock<Fixture> = OnceLock::new();
    BUILT.get_or_init(|| {
        let script = read("contracts/sigscheme.ag");
        let between = |line: &'static str, start: &str, end: &str| -> String {
            line_with(&script, line).strip_prefix(start).and_then(|rest| rest.strip_suffix(end)).unwrap().to_string()
        };
        let digest = between("byte[32] digest = ", "byte[32] digest = ", ";");
        let link = between(" != guard) {", "if (", " != guard) {");
        let zero_link = between(" == guard);", "require(", " == guard);");
        let lines: Vec<&str> = script.lines().collect();
        let first = lines.iter().position(|line| line.trim_start() == "require(proof.length == 2048);").unwrap();
        let last = lines.iter().position(|line| line.trim_start() == "byte[32] pk = blake3(ends);").unwrap();
        let key = lines[first..=last].join("\n");
        let entry = |name: &str, params: &str, body: &str| {
            format!(
                "    entry {name}({params}, byte[32] expected) emits next: Expressions {{\n{body}\n        require(next.value == self.value);\n        become next <- self;\n    }}\n"
            )
        };
        let source = [
            "import \"ots.ag\";\n\nstate ExpressionsState {\n    byte[32] unused;\n}\n\nactor Expressions owns ExpressionsState {\n".to_string(),
            entry("spend_digest_is", "byte[32] salt, byte[] message", &format!("        require({digest} == expected);")),
            entry("link_is", "byte[32] previous, byte[32] pk", &format!("        require({link} == expected);")),
            entry("zero_link_is", "byte[32] zero, byte[32] pk", &format!("        require({zero_link} == expected);")),
            entry("key_is", "byte[32] digest, byte[] proof", &format!("{key}\n        require(pk == expected);")),
            "}\n\napp KaaExpressionsFixture {\n    actor Expressions;\n}\n".to_string(),
        ]
        .concat();
        let directory = tempfile::tempdir().unwrap();
        fs::copy(root().join("contracts/ots.ag"), directory.path().join("ots.ag")).unwrap();
        fs::write(directory.path().join("expressions.ag"), source).unwrap();
        let artifact = argent::build_file(directory.path().join("expressions.ag"), directory.path().join("build")).unwrap();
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
    let (id, coin) = tx.verify_singleton_genesis(&script, "fixture").unwrap();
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
fn each_tagged_hash_gives_the_same_bytes_in_rust_in_its_argent_function_and_in_the_script() {
    let kit =
        Kit::new(&[scripts(), &functions().artifact, &script_expressions().artifact]).unwrap();
    let chain = Chain::new(0x60, 2);
    let pk = chain.key(0).public_key();
    // A message of the length the script signs, with every byte different.
    let message: Vec<u8> = (0..160).map(|i| i as u8).collect();
    let signature = chain.key(0).sign(&message);
    let digest = Signature::spend_digest(&signature.salt, &message);

    for fixture in [functions(), script_expressions()] {
        // The digest a one-time key signs.
        let digest_is = |expected: Word| {
            passes(
                &kit,
                fixture,
                "spend_digest_is",
                &[bytes(&signature.salt), bytes(&message), bytes(&expected)],
            )
        };
        assert!(digest_is(digest), "{}", fixture.contract);
        assert!(!digest_is(flipped(digest)), "{}", fixture.contract);
        // A guard, over the guard that follows and over zero, as the script takes each. The
        // function takes both through one entry, and the script has one expression for each.
        let over_zero = if std::ptr::eq(fixture, functions()) { "link_is" } else { "zero_link_is" };
        for (entry, previous) in [("link_is", chain.after(0)), (over_zero, [0; 32])] {
            let link_is = |expected: Word| {
                passes(&kit, fixture, entry, &[bytes(&previous), bytes(&pk), bytes(&expected)])
            };
            assert!(link_is(SigningKey::link(previous, pk)), "{} {entry}", fixture.contract);
            assert!(
                !link_is(flipped(SigningKey::link(previous, pk))),
                "{} {entry}",
                fixture.contract
            );
        }
        // The commitment to the chain ends, recovered from a signature: the public key.
        let key_is = |expected: Word| {
            passes(
                &kit,
                fixture,
                "key_is",
                &[bytes(&digest), bytes(&signature.proof), bytes(&expected)],
            )
        };
        assert!(key_is(pk), "{}", fixture.contract);
        // Each entry refuses any other bytes, so a pass above is a comparison.
        assert!(!key_is(flipped(pk)), "{}", fixture.contract);
    }
}

/// Each tag of `src/one_time_signature.rs`, the Rust function that spells it, and the function of
/// `contracts/ots.ag` that spells it, for a hash a script computes.
const TAGS: [(&str, &str, Option<&str>); 6] = [
    ("SPEND", "spend_digest", Some("spend_digest")),
    ("LINK", "link", Some("link")),
    ("KEY", "key_hasher", Some("recover_key")),
    ("START", "start", None),
    ("NONCE", "nonce_key", None),
    ("SALT", "salt", None),
];
