//! The tags of this package.
//!
//! Each hash this package tags carries one byte of its own: a private
//! constant of `src/ots.rs`, spelled in the one function that makes that
//! hash and nowhere else. No two are the same. The three that a script
//! computes have a function in `contracts/ots.ag` with the same byte, and
//! the script calls it. The first test reads that from the sources. The
//! second runs the Argent function of each of the three against the bytes
//! the Rust function gives, in a fixture,
//! [`tests/contracts/hashes.ag`](contracts/hashes.ag).
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Every key is a public test
//! value.

mod common;

use std::{collections::BTreeMap, fs, path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, state};
use common::*;
use kaa_account::{framework::entry_witness, genesis::verify_singleton_genesis};
use kaa_sigscheme_ots::{Kit, Word, link, ots::spend_digest};
use kaspa_consensus_core::tx::{CovenantBinding, TransactionOutput};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap()
}

/// Each tag of `src/ots.rs`, the Rust function that spells it, and the
/// function of `contracts/ots.ag` that spells it, for a hash a script
/// computes.
const TAGS: [(&str, &str, Option<&str>); 6] = [
    ("SPEND", "spend_digest", Some("spend_digest")),
    ("LINK", "link", Some("link")),
    ("KEY", "key_hasher", Some("recover_key")),
    ("START", "start", None),
    ("NONCE", "nonce_key", None),
    ("SALT", "salt", None),
];

/// The name of the function whose body holds line `at`: the nearest
/// `fn` above it.
fn function_around<'a>(lines: &[&'a str], at: usize) -> &'a str {
    let line = lines[..at]
        .iter()
        .rev()
        .find(|line| line.trim_start().starts_with("fn ") || line.trim_start().starts_with("pub fn "))
        .unwrap();
    let name = line.trim_start().trim_start_matches("pub ").trim_start_matches("fn ");
    &name[..name.find('(').unwrap()]
}

#[test]
fn every_tag_is_one_private_byte_of_its_own_spelled_in_one_function() {
    let source = read("src/ots.rs");
    let lines: Vec<&str> = source.lines().collect();
    let verifier = read("contracts/ots.ag");
    let verifier_lines: Vec<&str> = verifier.lines().collect();
    let mut bytes = Vec::new();
    for (name, rust, argent) in TAGS {
        // Declared once, private, as one byte.
        let declared: Vec<&str> = lines.iter().filter(|line| line.contains(&format!("const {name}: "))).copied().collect();
        assert_eq!(declared.len(), 1, "{name}");
        let byte = declared[0].strip_prefix(&format!("const {name}: u8 = 0x")).and_then(|rest| rest.strip_suffix(';')).unwrap();
        let byte = u8::from_str_radix(byte, 16).unwrap();
        bytes.push(byte);
        // Spelled once, in the function that makes the hash.
        let spelled: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.contains(&format!("[{name}]")) && !line.trim_start().starts_with("//"))
            .map(|(at, _)| at)
            .collect();
        assert_eq!(spelled.len(), 1, "{name}");
        assert_eq!(function_around(&lines, spelled[0]), rust, "{name}");
        // In script, the same byte, spelled once, in the function of the
        // same hash.
        let literal = format!("byte[1](0x{byte:02x})");
        let spelled: Vec<usize> =
            verifier_lines.iter().enumerate().filter(|(_, line)| line.contains(&literal)).map(|(at, _)| at).collect();
        match argent {
            Some(function) => {
                assert_eq!(spelled.len(), 1, "{name}");
                assert_eq!(function_around(&verifier_lines, spelled[0]), function, "{name}");
            }
            None => assert!(spelled.is_empty(), "{name}"),
        }
    }
    // No two tags of the package are the same.
    let mut distinct = bytes.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), bytes.len(), "{bytes:?}");

    // No other source of the crate declares a byte constant, and the
    // script hashes nothing itself: every hash it computes is a function
    // of `ots.ag`.
    for file in ["src/lib.rs", "src/message.rs", "src/scripts.rs", "src/spend.rs", "src/wallet.rs"] {
        assert_eq!(read(file).matches(": u8 = ").count(), 0, "{file}");
    }
    let script = read("contracts/sigscheme.ag");
    assert_eq!(script.matches("blake3(").count(), 0);
    for function in ["spend_digest(", "recover_key(", "link("] {
        assert!(script.contains(function), "{function}");
    }
}

// ---------------------------------------------------------------------------
// The fixture
// ---------------------------------------------------------------------------

const HASHES: &str = "kaa_hashes_fixture::Hashes";
const HASHES_CONTRACT: &str = "Hashes";

fn hashes_type() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let directory = tempfile::tempdir().unwrap();
        argent::build_file(root().join("tests/contracts/hashes.ag"), directory.path().join("hashes")).unwrap()
    })
}

fn fixture_state() -> BTreeMap<String, ArtifactValue> {
    state! { unused: [0u8; 32] }
}

/// Open the fixture and spend it through `entry` with `args`: whether its
/// script passes.
fn passes(kit: &Kit<'_>, entry: &str, args: &[ArtifactValue]) -> bool {
    let tx = kit.launch(&funding(0x70, 5, RESERVE + FEE), ordinary_unlock(), HASHES, fixture_state(), RESERVE, &[]).unwrap();
    let script = kit.actor_script(HASHES, fixture_state()).unwrap();
    let (id, coin) = verify_singleton_genesis(&tx, &script, "fixture").unwrap();
    let unlock = entry_witness(hashes_type(), HASHES_CONTRACT, fixture_state(), entry, args).unwrap();
    let mut successor = TransactionOutput::new(coin.utxo.amount, coin.utxo.script_public_key.clone());
    successor.covenant = Some(CovenantBinding::new(0, id));
    let (tx, entries) = raw(&[Extra { coin, unlock }], &[successor], &[], 0);
    run(&tx, &entries, 0).is_ok()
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
fn the_rust_and_the_argent_function_of_each_tagged_hash_give_the_same_bytes() {
    let kit = scripts().kit(framework(), &[hashes_type()]).unwrap();
    let chain = Chain::new(0x60, 2);
    let pk = chain.key(0).public_key();
    // A message of the length the script signs, with every byte different.
    let message: Vec<u8> = (0..160).map(|i| i as u8).collect();
    let signature = chain.key(0).sign(&message);
    let digest = spend_digest(&signature.salt, &message);

    // The digest a one-time key signs.
    let digest_is = |expected: Word| passes(&kit, "spend_digest_is", &[bytes(&signature.salt), bytes(&message), bytes(&expected)]);
    assert!(digest_is(digest));
    // A guard, over the guard that follows and over zero, as the script
    // takes each.
    for previous in [chain.after(0), [0; 32]] {
        let link_is = |expected: Word| passes(&kit, "link_is", &[bytes(&previous), bytes(&pk), bytes(&expected)]);
        assert!(link_is(link(previous, pk)));
        assert!(!link_is(flipped(link(previous, pk))));
    }
    // The commitment to the chain ends, recovered from a signature: the
    // public key.
    let key_is = |expected: Word| passes(&kit, "key_is", &[bytes(&digest), bytes(&signature.proof), bytes(&expected)]);
    assert!(key_is(pk));

    // Each entry refuses any other bytes, so a pass above is a comparison.
    assert!(!digest_is(flipped(digest)));
    assert!(!key_is(flipped(pk)));
}
