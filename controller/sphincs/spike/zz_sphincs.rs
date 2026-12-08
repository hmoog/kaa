//! A feasibility spike, not a verifier: what slices of SLH-DSA-SHA2-128s
//! (FIPS 205) signature verification cost in Rusty Kaspa's script engine
//! when they are written in Argent.
//!
//! `tests/contracts/zz_sphincs.ag` holds three slices: one WOTS+ layer, one
//! authentication path of height 9, and one FORS tree of height 12. Each is
//! checked here against a reference written in this file from FIPS 205,
//! and against known answers from a second reference in Python
//! (`reference.py` beside the notes of this spike). Neither reference was
//! checked against official test vectors.
//!
//! A fourth actor, `Tower`, is not a part of the scheme: seven WOTS+ layers
//! in one script, to see what the compiler and the engine do with a script
//! of the size a whole verifier needs.
//!
//! SHA-256 is implemented below because `sha2` is not a dependency of this
//! crate, only of the crates under it. It is checked against the standard's
//! examples and against the engine's own `OpSHA256`.
//!
//! All of this is execution in Rusty Kaspa's script engine with covenant
//! rules on. It is not acceptance by a node. Nothing here says anything
//! about the security of the scheme or of these scripts.
//!
//! `cargo test --test zz_sphincs -- --nocapture` prints the measurements.

mod common;

use std::{path::Path, sync::OnceLock};

use argent_runtime::{Artifact, ArtifactValue, IntoArtifactValue, state};
use common::*;
use kaa_account::{
    framework::{Kit, entry_witness},
    genesis::verify_singleton_genesis,
    vm::{Budget, Measurement, commit_storage_mass, execute_input},
};
use kaa_controller_ots::Coin;
use kaspa_consensus_core::{
    Hash,
    hashing::sighash::SigHashReusedValuesUnsync,
    mass::{ComputeBudget, transaction_estimated_serialized_size},
    tx::{CovenantBinding, PopulatedTransaction, Transaction, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{
    EngineFlags, TxScriptEngine,
    caches::Cache,
    opcodes::codes::{OpEqual, OpSHA256},
    script_builder::ScriptBuilder,
};
use kaspa_txscript_errors::TxScriptError;

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
    0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
    0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
    0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
    0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (word, bytes) in w.iter_mut().zip(block.chunks_exact(4)) {
            *word = u32::from_be_bytes(bytes.try_into().unwrap());
        }
        for t in 16..64 {
            let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
            let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
            w[t] = w[t - 16].wrapping_add(s0).wrapping_add(w[t - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for t in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = h.wrapping_add(s1).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K[t]).wrapping_add(w[t]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (word, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(add);
        }
    }
    let mut out = [0; 32];
    for (bytes, word) in out.chunks_exact_mut(4).zip(state) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Whether the engine's `OpSHA256` gives `sha256(data)`.
fn engine_agrees(data: &[u8]) -> bool {
    let mut builder = ScriptBuilder::with_flags(EngineFlags::default());
    builder.add_data(data).unwrap().add_op(OpSHA256).unwrap().add_data(&sha256(data)).unwrap().add_op(OpEqual).unwrap();
    let script = builder.drain();
    let cache = Cache::new(0);
    let reused = SigHashReusedValuesUnsync::new();
    let mut vm = TxScriptEngine::<PopulatedTransaction, SigHashReusedValuesUnsync>::from_script(
        &script,
        &reused,
        &cache,
        EngineFlags::default(),
    );
    vm.execute().is_ok()
}

#[test]
fn sha256_here_is_the_standards_and_the_engines() {
    let hex = |data: &[u8]| hex::encode(sha256(data));
    assert_eq!(hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(
        hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    // Around the padding boundaries, and the lengths the slices hash:
    // 102 bytes for a chain step, 118 for a tree node, 646 for 35 chain ends.
    for length in [0, 1, 55, 56, 57, 63, 64, 65, 102, 118, 119, 120, 646, 1000] {
        let data: Vec<u8> = (0..length).map(|i| (i * 7 + 3) as u8).collect();
        assert!(engine_agrees(&data), "{length} bytes");
    }
}

// ---------------------------------------------------------------------------
// The reference: FIPS 205 with SHA-2 at security category 1
// (n = 16, w = 16, len = 35, h' = 9, a = 12, k = 14)
// ---------------------------------------------------------------------------

type Node = [u8; 16];

const WOTS_HASH: u8 = 0;
const WOTS_PK: u8 = 1;
const TREE: u8 = 2;
const FORS_TREE: u8 = 3;
const WOTS_PRF: u8 = 5;
const FORS_PRF: u8 = 6;

/// A compressed address: layer, tree, type, then three words whose meaning
/// depends on the type. The first is the key pair where there is one.
#[derive(Clone, Copy)]
struct Address {
    layer: u8,
    tree: u64,
    kind: u8,
    words: [u32; 3],
}

impl Address {
    fn bytes(&self) -> [u8; 22] {
        let mut out = [0; 22];
        out[0] = self.layer;
        out[1..9].copy_from_slice(&self.tree.to_be_bytes());
        out[9] = self.kind;
        for (index, word) in self.words.iter().enumerate() {
            out[10 + 4 * index..14 + 4 * index].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

/// F, H, T_l and PRF alike: Trunc_16(SHA-256(PK.seed || 48 zero bytes || ADRSc || M)).
fn thash(seed: &Node, address: Address, message: &[u8]) -> Node {
    let mut preimage = seed.to_vec();
    preimage.extend_from_slice(&[0; 48]);
    preimage.extend_from_slice(&address.bytes());
    preimage.extend_from_slice(message);
    sha256(&preimage)[..16].try_into().unwrap()
}

/// Where one WOTS+ key pair or one tree sits.
#[derive(Clone, Copy)]
struct Place {
    seed: Node,
    layer: u8,
    tree: u64,
    keypair: u32,
}

impl Place {
    fn address(&self, kind: u8, a: u32, b: u32) -> Address {
        Address { layer: self.layer, tree: self.tree, kind, words: [self.keypair, a, b] }
    }
}

/// The 35 base-16 digits a node is signed as: 32 of the node, the high
/// digit of each byte first, and 3 of the checksum.
fn digits(node: &Node) -> [u8; 35] {
    let mut out = [0; 35];
    for (index, byte) in node.iter().enumerate() {
        out[2 * index] = byte >> 4;
        out[2 * index + 1] = byte & 15;
    }
    let checksum: u16 = out[..32].iter().map(|digit| 15 - u16::from(*digit)).sum();
    // Shifted left by four bits into two bytes, of which three digits are taken.
    let bytes = (checksum << 4).to_be_bytes();
    out[32] = bytes[0] >> 4;
    out[33] = bytes[0] & 15;
    out[34] = bytes[1] >> 4;
    out
}

/// `steps` steps of chain `index` from position `start`.
fn chain(mut x: Node, start: u8, steps: u8, place: &Place, index: u32) -> Node {
    for step in start..start + steps {
        x = thash(&place.seed, place.address(WOTS_HASH, index, u32::from(step)), &x);
    }
    x
}

fn wots_secret(secret_seed: &Node, place: &Place, index: u32) -> Node {
    thash(&place.seed, place.address(WOTS_PRF, index, 0), secret_seed)
}

fn compress(place: &Place, ends: &[u8]) -> Node {
    thash(&place.seed, place.address(WOTS_PK, 0, 0), ends)
}

/// wots_pkGen: every chain run from its secret to the end.
fn wots_public(secret_seed: &Node, place: &Place) -> Node {
    let ends: Vec<u8> = (0..35).flat_map(|index| chain(wots_secret(secret_seed, place, index), 0, 15, place, index)).collect();
    compress(place, &ends)
}

/// wots_sign: every chain run from its secret to its digit.
fn wots_sign(node: &Node, secret_seed: &Node, place: &Place) -> Vec<u8> {
    let digits = digits(node);
    (0..35).flat_map(|index| chain(wots_secret(secret_seed, place, index as u32), 0, digits[index], place, index as u32)).collect()
}

/// wots_pkFromSig: every chain run from its digit to the end.
fn wots_public_from(signature: &[u8], node: &Node, place: &Place) -> Node {
    let digits = digits(node);
    let ends: Vec<u8> = (0..35)
        .flat_map(|index| {
            let value: Node = signature[16 * index..16 * index + 16].try_into().unwrap();
            chain(value, digits[index], 15 - digits[index], place, index as u32)
        })
        .collect();
    compress(place, &ends)
}

/// Every level of a binary tree over `leaves`, the leaves first. `parent`
/// takes the height and the index of the node it makes.
fn levels(leaves: Vec<Node>, parent: impl Fn(u32, u32, &Node, &Node) -> Node) -> Vec<Vec<Node>> {
    let mut rows = vec![leaves];
    while rows.last().unwrap().len() > 1 {
        let below = rows.last().unwrap();
        let height = rows.len() as u32;
        let row = (0..below.len() / 2).map(|index| parent(height, index as u32, &below[2 * index], &below[2 * index + 1])).collect();
        rows.push(row);
    }
    rows
}

/// The siblings on the way from leaf `index` to the root.
fn path(rows: &[Vec<Node>], index: usize) -> Vec<u8> {
    (0..rows.len() - 1).flat_map(|height| rows[height][(index >> height) ^ 1]).collect()
}

/// The root a leaf and its siblings give, as xmss_pkFromSig and
/// fors_pkFromSig compute it.
fn root_from(leaf: &Node, index: u32, siblings: &[u8], parent: impl Fn(u32, u32, &Node, &Node) -> Node) -> Node {
    let mut node = *leaf;
    for (height, sibling) in siblings.chunks_exact(16).enumerate() {
        let sibling: Node = sibling.try_into().unwrap();
        let above = index >> (height + 1);
        node = if (index >> height) & 1 == 0 {
            parent(height as u32 + 1, above, &node, &sibling)
        } else {
            parent(height as u32 + 1, above, &sibling, &node)
        };
    }
    node
}

/// A node of an XMSS tree: type TREE, no key pair.
fn xmss_parent(place: Place) -> impl Fn(u32, u32, &Node, &Node) -> Node {
    move |height, index, left, right| {
        let address = Address { layer: place.layer, tree: place.tree, kind: TREE, words: [0, height, index] };
        thash(&place.seed, address, &[*left, *right].concat())
    }
}

/// A node of FORS tree `number` under the key pair of `place`. The trees
/// share one index space: tree `number` starts at `number << (12 - height)`.
fn fors_parent(place: Place, number: u32) -> impl Fn(u32, u32, &Node, &Node) -> Node {
    move |height, index, left, right| {
        let address = place.address(FORS_TREE, height, ((number << 12) >> height) + index);
        thash(&place.seed, address, &[*left, *right].concat())
    }
}

// ---------------------------------------------------------------------------
// The test values. All public.
// ---------------------------------------------------------------------------

const SECRET_SEED: Node = [0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf];
const PUBLIC_SEED: Node = [0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f];

/// Key pair 301 of a tree at layer 3. The index has bits of both kinds and
/// needs two bytes.
const XMSS: Place = Place { seed: PUBLIC_SEED, layer: 3, tree: 0x05a1_b2c3, keypair: 301 };

/// The key pair under which the FORS trees stand, at layer 0.
const FORS: Place = Place { seed: PUBLIC_SEED, layer: 0, tree: 0x2a_bcde_f012_3456, keypair: 301 };
/// The last of the 14 trees, whose indices need a full two bytes.
const FORS_NUMBER: u32 = 13;
const FORS_INDEX: u32 = 0xabc;

/// The node the WOTS+ slice signs.
fn signed_node() -> Node {
    sha256(b"zz_sphincs node")[..16].try_into().unwrap()
}

/// The XMSS tree of [`XMSS`]: 512 WOTS+ public keys and what is above them.
fn xmss_rows() -> &'static Vec<Vec<Node>> {
    static BUILT: OnceLock<Vec<Vec<Node>>> = OnceLock::new();
    BUILT.get_or_init(|| {
        let leaves = (0..512).map(|keypair| wots_public(&SECRET_SEED, &Place { keypair, ..XMSS })).collect();
        levels(leaves, xmss_parent(XMSS))
    })
}

fn fors_secret(index: u32) -> Node {
    thash(&FORS.seed, FORS.address(FORS_PRF, 0, (FORS_NUMBER << 12) + index), &SECRET_SEED)
}

/// FORS tree [`FORS_NUMBER`] of [`FORS`]: 4,096 leaves and what is above them.
fn fors_rows() -> &'static Vec<Vec<Node>> {
    static BUILT: OnceLock<Vec<Vec<Node>>> = OnceLock::new();
    BUILT.get_or_init(|| {
        let leaf = |index| thash(&FORS.seed, FORS.address(FORS_TREE, 0, (FORS_NUMBER << 12) + index), &fors_secret(index));
        levels((0..4096).map(leaf).collect(), fors_parent(FORS, FORS_NUMBER))
    })
}

/// Seven WOTS+ key pairs at layers 0 to 6 of one place, each signing the
/// public key of the one below it: the node the lowest signs, the seven
/// signatures, the nodes signed, and the public key of the highest.
fn tower() -> (Vec<u8>, Vec<Node>, Node) {
    let mut node = signed_node();
    let mut signatures = Vec::new();
    let mut signed = Vec::new();
    for layer in 0..7 {
        let place = Place { layer, ..XMSS };
        signatures.extend(wots_sign(&node, &SECRET_SEED, &place));
        signed.push(node);
        node = wots_public(&SECRET_SEED, &place);
    }
    (signatures, signed, node)
}

#[test]
fn the_reference_agrees_with_itself_and_with_the_second_reference() {
    // Signing and verifying meet at the public key.
    let node = signed_node();
    assert_eq!(hex::encode(node), "434dcf43c8fccfece7ee8426e25ebe5a");
    let digits = digits(&node);
    assert_eq!(digits.map(|digit| format!("{digit:x}")).concat(), "434dcf43c8fccfece7ee8426e25ebe5a0b2");
    let signature = wots_sign(&node, &SECRET_SEED, &XMSS);
    let public = wots_public(&SECRET_SEED, &XMSS);
    assert_eq!(wots_public_from(&signature, &node, &XMSS), public);

    // The known answers of reference.py, which uses Python's hashlib.
    assert_eq!(hex::encode(sha256(&signature)), "e4a281fcd9731848ef5e413b99fe181fa4568640361ad27e9facfaff92514063");
    assert_eq!(hex::encode(public), "34f184cbb05e52db5698d5e1d872d651");
    let rows = xmss_rows();
    assert_eq!(rows[0][XMSS.keypair as usize], public);
    assert_eq!(hex::encode(rows[9][0]), "1a17e67e63272981fe30cd7df23957cc");
    assert_eq!(root_from(&public, XMSS.keypair, &path(rows, XMSS.keypair as usize), xmss_parent(XMSS)), rows[9][0]);
    let rows = fors_rows();
    assert_eq!(hex::encode(rows[12][0]), "486329087d1fd2538c72fc7e66294d9e");
    let leaf = rows[0][FORS_INDEX as usize];
    assert_eq!(root_from(&leaf, FORS_INDEX, &path(rows, FORS_INDEX as usize), fors_parent(FORS, FORS_NUMBER)), rows[12][0]);
}

// ---------------------------------------------------------------------------
// The scripts
// ---------------------------------------------------------------------------

/// Where this spike keeps its notes, and where the generated Silverscript
/// and the compiled scripts are left for inspection.
const SCRATCH: &str = "/tmp/claude-1000/s/156287429937/scratchpad/sphincs";

fn built() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/zz_sphincs.ag");
        let kept = Path::new(SCRATCH).join("build");
        let directory = tempfile::tempdir().unwrap();
        // Keep the output where the notes are, if that place exists.
        let out = if Path::new(SCRATCH).is_dir() { kept.as_path() } else { directory.path() };
        let _ = std::fs::remove_dir_all(out);
        let started = std::time::Instant::now();
        let artifact = argent::build_file(source, out).unwrap_or_else(|error| panic!("the contract does not compile: {error}"));
        println!("compiled in {:?}", started.elapsed());
        artifact
    })
}

/// The framework's kit with the slices in it.
fn spike_kit() -> &'static Kit<'static> {
    static BUILT: OnceLock<Kit<'static>> = OnceLock::new();
    BUILT.get_or_init(|| framework().kit(&[built()]).unwrap())
}

/// Compiled size of a slice's script with placeholder state.
fn script_bytes(contract: &str) -> usize {
    built().sil_abi.contracts.get(contract).unwrap().compiled.bytecode.len()
}

/// A live output of one slice, holding the value it compares with.
struct Slice {
    contract: &'static str,
    expected: Node,
    id: Hash,
    coin: Coin,
}

impl Slice {
    fn open(contract: &'static str, expected: Node, tag: u8) -> Self {
        let kit = spike_kit();
        let actor = format!("zz_sphincs::{contract}");
        let tx = kit
            .launch(&funding(tag, 0, RESERVE + FEE), ordinary_unlock(), &actor, state! { expected: expected }, RESERVE, &[])
            .unwrap();
        let script = kit.actor_script(&actor, state! { expected: expected }).unwrap();
        let (id, coin) = verify_singleton_genesis(&tx, &script, "slice").unwrap();
        Self { contract, expected, id, coin }
    }

    /// A transaction that spends the slice through `verify` with `arguments`
    /// and returns it unchanged.
    fn spend(&self, arguments: &[ArtifactValue]) -> (Transaction, Vec<UtxoEntry>) {
        let unlock = entry_witness(built(), self.contract, state! { expected: self.expected }, "verify", arguments).unwrap();
        let output = TransactionOutput::with_covenant(
            self.coin.utxo.amount,
            self.coin.utxo.script_public_key.clone(),
            Some(CovenantBinding::new(0, self.id)),
        );
        raw(&[Extra { coin: self.coin.clone(), unlock }], &[output], &[], 0)
    }

    /// Script units of a spend that passes.
    fn units(&self, arguments: &[ArtifactValue]) -> u64 {
        let (tx, entries) = self.spend(arguments);
        run(&tx, &entries, 0).unwrap_or_else(|error| panic!("{} failed: {error}", self.contract))
    }

    /// A spend that a `require` of the script refuses.
    fn refuses(&self, arguments: &[ArtifactValue], why: &str) {
        let (tx, entries) = self.spend(arguments);
        match run(&tx, &entries, 0) {
            Ok(_) => panic!("{} accepted {why}", self.contract),
            Err(TxScriptError::VerifyError) => {}
            Err(error) => panic!("{} refused {why} for another reason: {error}", self.contract),
        }
    }
}

fn value(value: impl IntoArtifactValue) -> ArtifactValue {
    value.into_artifact_value()
}

fn wots_arguments(node: &Node, signature: &[u8], place: &Place) -> Vec<ArtifactValue> {
    vec![
        value(*node),
        value(signature.to_vec()),
        value(place.seed),
        value([place.layer]),
        value(place.tree.to_be_bytes()),
        value(place.keypair.to_be_bytes()),
    ]
}

fn merkle_arguments(leaf: &Node, siblings: &[u8], index: u32, place: &Place) -> Vec<ArtifactValue> {
    vec![
        value(*leaf),
        value(siblings.to_vec()),
        value(index),
        value(place.seed),
        value([place.layer]),
        value(place.tree.to_be_bytes()),
    ]
}

fn fors_arguments(secret: &Node, siblings: &[u8], index: u32, number: u32, place: &Place) -> Vec<ArtifactValue> {
    vec![
        value(*secret),
        value(siblings.to_vec()),
        value(index),
        value(number),
        value(place.seed),
        value(place.tree.to_be_bytes()),
        value(place.keypair.to_be_bytes()),
    ]
}

fn tower_arguments(node: &Node, signatures: &[u8], place: &Place) -> Vec<ArtifactValue> {
    vec![
        value(*node),
        value(signatures.to_vec()),
        value(place.seed),
        value(place.tree.to_be_bytes()),
        value(place.keypair.to_be_bytes()),
    ]
}

#[test]
fn a_wots_layer_accepts_its_signature_and_refuses_others() {
    let node = signed_node();
    let signature = wots_sign(&node, &SECRET_SEED, &XMSS);
    let slice = Slice::open("Wots", wots_public(&SECRET_SEED, &XMSS), 0x31);
    slice.units(&wots_arguments(&node, &signature, &XMSS));

    // Another node: one bit of one digit.
    let mut other = node;
    other[7] ^= 0x10;
    slice.refuses(&wots_arguments(&other, &signature, &XMSS), "another node");
    // Every chain value in turn, each at another of its bits.
    for index in 0..35 {
        let mut forged = signature.clone();
        forged[16 * index + index % 16] ^= 1 << (index % 8);
        slice.refuses(&wots_arguments(&node, &forged, &XMSS), "a changed chain value");
    }
    // A chain value moved along its chain signs a node with a higher digit
    // there, and the checksum chains then start too late. Alone it is refused.
    let digits = digits(&node);
    let moved = (0..32).find(|index| digits[*index] < 15).unwrap();
    let mut forged = signature.clone();
    let start: Node = signature[16 * moved..16 * moved + 16].try_into().unwrap();
    forged[16 * moved..16 * moved + 16].copy_from_slice(&chain(start, digits[moved], 1, &XMSS, moved as u32));
    slice.refuses(&wots_arguments(&node, &forged, &XMSS), "a chain value one step on");
    // Every address field, and the seed.
    for place in [
        Place { layer: XMSS.layer + 1, ..XMSS },
        Place { tree: XMSS.tree + 1, ..XMSS },
        Place { keypair: XMSS.keypair + 1, ..XMSS },
        Place { keypair: XMSS.keypair ^ 0x100, ..XMSS },
        Place { seed: SECRET_SEED, ..XMSS },
    ] {
        slice.refuses(&wots_arguments(&node, &signature, &place), "another address or seed");
    }
    // A signature that is too short or too long.
    slice.refuses(&wots_arguments(&node, &signature[..544], &XMSS), "34 chain values");
    slice.refuses(&wots_arguments(&node, &[signature.as_slice(), &[0; 16]].concat(), &XMSS), "36 chain values");
}

#[test]
fn a_wots_layer_handles_the_extreme_digits() {
    // All digits 0: every message chain runs its 15 steps. All digits 15:
    // none runs, and the checksum chains run all of theirs.
    for (node, tag) in [([0x00; 16], 0x32), ([0xff; 16], 0x33), ([0x80; 16], 0x34), ([0x7f; 16], 0x35)] {
        let place = Place { keypair: u32::from(tag), ..XMSS };
        let signature = wots_sign(&node, &SECRET_SEED, &place);
        let slice = Slice::open("Wots", wots_public(&SECRET_SEED, &place), tag);
        slice.units(&wots_arguments(&node, &signature, &place));
    }
}

#[test]
fn a_merkle_path_accepts_its_leaf_and_refuses_others() {
    let rows = xmss_rows();
    let slice = Slice::open("Merkle", rows[9][0], 0x41);
    // Every bit pattern matters: the first and the last leaf, and others.
    for index in [0u32, 1, 301, 170, 341, 510, 511] {
        slice.units(&merkle_arguments(&rows[0][index as usize], &path(rows, index as usize), index, &XMSS));
    }

    let index = XMSS.keypair;
    let leaf = rows[0][index as usize];
    let siblings = path(rows, index as usize);
    slice.refuses(&merkle_arguments(&rows[0][0], &siblings, index, &XMSS), "another leaf");
    // The leaf at another index: every bit of the index in turn.
    for bit in 0..9 {
        slice.refuses(&merkle_arguments(&leaf, &siblings, index ^ (1 << bit), &XMSS), "another index");
    }
    for level in 0..9 {
        let mut forged = siblings.clone();
        forged[16 * level + 3] ^= 0x40;
        slice.refuses(&merkle_arguments(&leaf, &forged, index, &XMSS), "a changed sibling");
    }
    for place in [Place { layer: XMSS.layer + 1, ..XMSS }, Place { tree: XMSS.tree + 1, ..XMSS }, Place { seed: SECRET_SEED, ..XMSS }]
    {
        slice.refuses(&merkle_arguments(&leaf, &siblings, index, &place), "another address or seed");
    }
    slice.refuses(&merkle_arguments(&leaf, &siblings, index + 512, &XMSS), "an index outside the tree");
    slice.refuses(&merkle_arguments(&leaf, &siblings[..128], index, &XMSS), "a short path");
}

#[test]
fn a_fors_tree_accepts_its_secret_and_refuses_others() {
    let rows = fors_rows();
    let slice = Slice::open("Fors", rows[12][0], 0x51);
    for index in [0u32, 1, FORS_INDEX, 0x555, 0xaaa, 4094, 4095] {
        slice.units(&fors_arguments(&fors_secret(index), &path(rows, index as usize), index, FORS_NUMBER, &FORS));
    }

    let index = FORS_INDEX;
    let secret = fors_secret(index);
    let siblings = path(rows, index as usize);
    slice.refuses(&fors_arguments(&fors_secret(index + 1), &siblings, index, FORS_NUMBER, &FORS), "another secret");
    for bit in 0..12 {
        slice.refuses(&fors_arguments(&secret, &siblings, index ^ (1 << bit), FORS_NUMBER, &FORS), "another index");
    }
    for level in 0..12 {
        let mut forged = siblings.clone();
        forged[16 * level + 9] ^= 0x02;
        slice.refuses(&fors_arguments(&secret, &forged, index, FORS_NUMBER, &FORS), "a changed sibling");
    }
    // The same path under another of the 14 trees.
    slice.refuses(&fors_arguments(&secret, &siblings, index, FORS_NUMBER - 1, &FORS), "another tree");
    for place in
        [Place { tree: FORS.tree + 1, ..FORS }, Place { keypair: FORS.keypair + 1, ..FORS }, Place { seed: SECRET_SEED, ..FORS }]
    {
        slice.refuses(&fors_arguments(&secret, &siblings, index, FORS_NUMBER, &place), "another address or seed");
    }
    slice.refuses(&fors_arguments(&secret, &siblings, index + 4096, FORS_NUMBER, &FORS), "an index outside the tree");
    slice.refuses(&fors_arguments(&secret, &siblings, index, 14, &FORS), "a fifteenth tree");
}

#[test]
fn seven_layers_in_one_script_run() {
    let (signatures, signed, top) = tower();
    let slice = Slice::open("Tower", top, 0x58);
    slice.units(&tower_arguments(&signed[0], &signatures, &XMSS));

    // A changed chain value in each layer in turn.
    for layer in 0..7 {
        let mut forged = signatures.clone();
        forged[560 * layer + 16 * (5 * layer) + 2] ^= 0x08;
        slice.refuses(&tower_arguments(&signed[0], &forged, &XMSS), "a changed chain value");
    }
    // Two layers exchanged.
    let mut forged = signatures.clone();
    forged[..560].copy_from_slice(&signatures[560..1120]);
    forged[560..1120].copy_from_slice(&signatures[..560]);
    slice.refuses(&tower_arguments(&signed[0], &forged, &XMSS), "two layers exchanged");
    slice.refuses(&tower_arguments(&signed[1], &signatures, &XMSS), "another node");
    slice.refuses(&tower_arguments(&signed[0], &signatures, &Place { tree: XMSS.tree + 1, ..XMSS }), "another tree");
}

// ---------------------------------------------------------------------------
// What was tried, and what the compiler refuses
// ---------------------------------------------------------------------------

/// The source of the slices.
fn source() -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contracts/zz_sphincs.ag")).unwrap()
}

/// Compiled size of the WOTS+ slice with its fifteen chain steps replaced
/// by `steps`.
fn wots_bytes_with(steps: &str) -> usize {
    let source = source();
    let first = "            if (d <= 0) {";
    let last = "            if (d <= 14) {";
    let from = source.find(first).unwrap();
    let to = source.find(last).unwrap();
    let to = to + source[to..].find('\n').unwrap();
    let edited = format!("{}{steps}{}", &source[..from], &source[to..]);
    let artifact =
        argent::compile_inline("variant.ag", edited).unwrap_or_else(|error| panic!("the variant does not compile: {error}"));
    artifact.sil_abi.contracts.get("Wots").unwrap().compiled.bytecode.len()
}

#[test]
fn other_ways_to_write_a_chain_step_are_larger() {
    let kept = script_bytes("Wots");
    // As the file has it: the same steps, put back.
    let lines: Vec<String> = (0..15)
        .map(|step| format!("            if (d <= {step}) {{ x = sha256(byte[](cp + byte[1](0x{step:02x}) + x)).slice(0, 16); }}"))
        .collect();
    assert_eq!(wots_bytes_with(&lines.join("\n")), kept);

    // A loop over the steps: the loop variable is a stack value, and the
    // step's byte is made from it at run time.
    let looped = wots_bytes_with(
        "            for (j, 0, 15, 15) {
                if (d <= j) { x = sha256(byte[](cp + (j as byte[1]) + x)).slice(0, 16); }
            }",
    );
    // No prefix kept for the chain: every step assembles the whole address.
    let lines: Vec<String> = (0..15)
        .map(|step| {
            format!(
                "            if (d <= {step}) {{ x = sha256(byte[](base + byte[1](0x00) + keypair + byte[3](0x000000) + (i as byte[4]) \
                 + byte[1](0x{step:02x}) + x)).slice(0, 16); }}"
            )
        })
        .collect();
    let unprefixed = wots_bytes_with(&lines.join("\n"));
    // The step's byte as a number turned into a byte, not as a literal.
    let lines: Vec<String> = (0..15)
        .map(|step| format!("            if (d <= {step}) {{ x = sha256(byte[](cp + ({step} as byte[1]) + x)).slice(0, 16); }}"))
        .collect();
    let converted = wots_bytes_with(&lines.join("\n"));

    let per_step = |bytes: usize| (bytes as f64 - kept as f64) / 525.0 + 17.0;
    println!("\nWots script bytes by how a chain step is written (525 steps in the script)");
    println!("  kept: a prefix per chain, a literal byte per step   {kept:>6}   17.0 bytes a step");
    println!("  the step's byte converted from a number            {converted:>6}   {:.1}", per_step(converted));
    println!("  a loop over the steps                              {looped:>6}   {:.1}", per_step(looped));
    println!("  no prefix per chain                                {unprefixed:>6}   {:.1}", per_step(unprefixed));
    assert!(kept < converted && converted < looped && looped < unprefixed);
}

/// The error of compiling an actor with these parameters and this body.
fn refusal(parameters: &str, body: &str) -> String {
    let source = format!(
        "state S {{ byte[16] expected; }}
actor P owns S {{
    entry verify({parameters}) emits next: P {{
        {body}
        require(next.value == self.value);
        become next <- self;
    }}
}}
app Probe {{ actor P; }}"
    );
    match argent::compile_inline("probe.ag", source) {
        Ok(_) => panic!("`{body}` with ({parameters}) compiles"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn what_the_compiler_refuses() {
    // None of these stopped the spike. Each shaped how the slices are written.
    let cases = [
        // No conditional expression: a tree level cannot choose the order
        // of its two halves in an expression.
        ("int a", "int b = a > 0 ? 1 : 2; require(b > 0);", "unexpected character `?`"),
        // No array of fixed-size values as a parameter: a path is a flat
        // byte string and is sliced by hand.
        ("byte[16][] path", "require(path.length == 9);", "multi-dimensional declaration types are not supported yet"),
        // A number is not a byte string without a conversion opcode.
        ("byte[] a", "byte[] b = byte[](5); require(byte[](a + b).length == 2);", "cannot cast int to byte[]"),
        // A bare hexadecimal literal is a number.
        (
            "byte[16] a",
            "byte[] b = byte[](a + 0x00); require(b.length == 17);",
            "arithmetic requires matching int or temporal operands",
        ),
        ("byte[] a", "int b = unsigned(a.slice(0, 1)); require(b > 0);", "unsigned() argument 'value' expects byte, got byte[]"),
        ("byte[] sig", "require(sig.length == 1);", "variable name 'sig' is reserved for a builtin"),
        ("byte[] a", "byte[] b = 0x; require(byte[](a + b).length == 1);", "invalid hex literal `0x`"),
    ];
    println!();
    for (parameters, body, expected) in cases {
        let error = refusal(parameters, body);
        println!("`{body}` with ({parameters}):\n    {error}");
        assert!(error.contains(expected), "{error}");
    }
}

// ---------------------------------------------------------------------------
// Measurements
// ---------------------------------------------------------------------------

/// Chain steps a WOTS+ verification of `node` runs.
fn steps(node: &Node) -> u64 {
    digits(node).iter().map(|digit| 15 - u64::from(*digit)).sum()
}

#[test]
fn measurements() {
    let base = script_bytes("Base");
    println!("\nscript bytes, of which {base} are an actor that checks nothing");
    for name in ["Base", "Wots", "Merkle", "Fors", "Tower"] {
        let code = &built().sil_abi.contracts.get(name).unwrap().compiled.bytecode;
        println!("  {name:<7} {:>6}   net {:>6}", code.len(), code.len() - base);
        if Path::new(SCRATCH).is_dir() {
            std::fs::write(Path::new(SCRATCH).join(format!("{name}.hex")), hex::encode(code)).unwrap();
        }
    }

    // What the empty actor costs to run.
    let empty = Slice::open("Base", [0; 16], 0x60);
    let (tx, entries) = empty.spend(&[]);
    let idle = run(&tx, &entries, 0).unwrap();
    println!("\nBase: witness {} bytes, transaction {} bytes, {idle} units", tx.inputs[0].signature_script.len(), size(&tx));

    // One WOTS+ layer: the test node, and the fewest and the most steps.
    println!("\nWots (script units by chain steps run)");
    let mut points = Vec::new();
    for (label, node, tag) in
        [("test node", signed_node(), 0x61), ("fewest steps", [0xff; 16], 0x62), ("most steps", [0x00; 16], 0x63)]
    {
        let place = Place { keypair: u32::from(tag), ..XMSS };
        let signature = wots_sign(&node, &SECRET_SEED, &place);
        let slice = Slice::open("Wots", wots_public(&SECRET_SEED, &place), tag);
        let arguments = wots_arguments(&node, &signature, &place);
        let (tx, entries) = slice.spend(&arguments);
        let units = run(&tx, &entries, 0).unwrap();
        println!(
            "  {label:<13} {:>3} steps  {units:>7} units  witness {} bytes  transaction {} bytes",
            steps(&node),
            tx.inputs[0].signature_script.len(),
            size(&tx)
        );
        points.push((steps(&node), units));
    }
    let (few, many) = (points[1], points[2]);
    let per_step = (many.1 - few.1) as f64 / (many.0 - few.0) as f64;
    let fixed = few.1 as f64 - per_step * few.0 as f64;
    println!("  {per_step:.1} units a step, {fixed:.0} units that do not depend on the digits");
    println!("  the test node by that line: {:.0}", fixed + per_step * points[0].0 as f64);

    let rows = xmss_rows();
    let slice = Slice::open("Merkle", rows[9][0], 0x64);
    println!("\nMerkle (height 9)");
    for index in [0u32, 301, 511] {
        let arguments = merkle_arguments(&rows[0][index as usize], &path(rows, index as usize), index, &XMSS);
        let (tx, entries) = slice.spend(&arguments);
        let units = run(&tx, &entries, 0).unwrap();
        println!("  leaf {index:>4}  {units:>6} units  witness {} bytes", tx.inputs[0].signature_script.len());
    }

    let rows = fors_rows();
    let slice = Slice::open("Fors", rows[12][0], 0x65);
    println!("\nFors (one tree of height 12)");
    for index in [0u32, FORS_INDEX, 4095] {
        let arguments = fors_arguments(&fors_secret(index), &path(rows, index as usize), index, FORS_NUMBER, &FORS);
        let (tx, entries) = slice.spend(&arguments);
        let units = run(&tx, &entries, 0).unwrap();
        println!("  leaf {index:>4}  {units:>6} units  witness {} bytes", tx.inputs[0].signature_script.len());
    }

    // Seven WOTS+ layers in one script, against seven times the line above.
    let (signatures, signed, top) = tower();
    let slice = Slice::open("Tower", top, 0x66);
    let (tx, entries) = slice.spend(&tower_arguments(&signed[0], &signatures, &XMSS));
    let units = run(&tx, &entries, 0).unwrap();
    let run_steps: u64 = signed.iter().map(steps).sum();
    println!("\nTower (seven WOTS+ layers in one script)");
    println!(
        "  {run_steps} steps  {units} units  witness {} bytes  transaction {} bytes",
        tx.inputs[0].signature_script.len(),
        size(&tx)
    );
    println!("  script bytes a layer: {:.0}", (script_bytes("Tower") - base) as f64 / 7.0);
    let rest = units as f64 - per_step * run_steps as f64;
    println!("  units less {per_step:.1} a step: {rest:.0}, a layer {:.0}", rest / 7.0);

    // The same transaction as a node would meter it: with the smallest
    // budget that covers the run committed in the input. A budget unit is
    // 10,000 script units, and an input has 9,999 free.
    let budget = units.saturating_sub(9_999).div_ceil(10_000) as u16;
    let mut committed = tx.clone();
    committed.inputs[0].compute_commit = ComputeBudget(budget).into();
    commit_storage_mass(&mut committed, &entries).unwrap();
    assert_eq!(execute_input(&committed, &entries, 0, Budget::Committed), Ok(units));
    let mut short = committed.clone();
    short.inputs[0].compute_commit = ComputeBudget(budget - 1).into();
    assert!(matches!(execute_input(&short, &entries, 0, Budget::Committed), Err(TxScriptError::ExceededCommittedScriptUnits { .. })));
    let measured = Measurement::take(&committed, &entries).unwrap();
    println!(
        "  budget {budget}: {} bytes, compute mass {}, transient mass {}, storage mass {}, relay fee floor {} sompi, {} a block by mass",
        measured.estimated_tx_bytes,
        measured.compute_mass,
        measured.transient_mass,
        measured.storage_mass,
        measured.relay_fee_floor_sompi,
        measured.mass_only_txs_per_block
    );
}

fn size(tx: &Transaction) -> u64 {
    transaction_estimated_serialized_size(tx)
}
