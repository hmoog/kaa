//! The one-time signature: fixed-sum, base-16 hash chains over BLAKE3.
//!
//! This is the signature of kaspa-ots-chain (`github.com/michaelsutton/kaspa-ots-chain`), its
//! `src/ots.rs` at commit `1ceab42`. Its `docs/cryptography.md` describes the structure: BLAKE3
//! with 32-byte outputs, 64 chains that end after 15 steps, a digit sum of 480, a 32-byte salt, a
//! proof of 2,048 bytes, the keyed derivation of the chain starts, the nonce and the salt, the
//! commitment to the chain ends, and the link that chains guards. All of that is kept here.
//!
//! What differs:
//!
//! - **The tags.** kaspa-ots-chain tags each of its hashes with a string, such as `"KOC1/link"`.
//!   Here each is tagged with one byte of this crate's own: a private constant below, spelled in
//!   one function and nowhere else in Rust. The three a script computes have a function of the same
//!   name in `contracts/ots.ag`, with the same byte, and this crate's script,
//!   `contracts/sigscheme.ag`, writes the three out with the same bytes.
//! - **One tag for what a key signs.** In kaspa-ots-chain the digest is `BLAKE3("KOC2/msg" || salt
//!   || message)`. Here it is `BLAKE3(SPEND || salt || message)` ([`Signature::spend_digest`]), and
//!   the message holds no tag.
//! - **One profile.** Only the profile this crate signs in is copied, the one kaspa-ots-chain calls
//!   KOC2. Its `sign_v2` and `verify_v2` are [`SigningKey::sign`] and [`Signature::verify`] here.
//! - **Names.** Each hash is a function of the type it belongs to. The hasher of the key commitment
//!   is `key_hasher`, and the nonce key and a salt trial have a function each (`nonce_key`,
//!   `salt`), where kaspa-ots-chain computes them in place.
//!
//! So the same seed gives another public key here than in kaspa-ots-chain, and no signature of the
//! one verifies under the other.

mod signature;
mod signing_key;

pub use signature::Signature;
pub use signing_key::SigningKey;

/// The steps of a chain: a chain start hashed this often is its end.
const CHAIN_END: u8 = 15;

// The tags of this crate. Each is one byte, no two are the same, and each is spelled in one
// function only. A format that changes gets a new byte, and a byte that is retired is never used
// again.
//
// A script computes these three too, with the same bytes: in the function of the same name in
// contracts/ots.ag (the key commitment in `recover_key`), for other crates, and written out in
// contracts/sigscheme.ag, this crate's own script.
/// The digest a one-time key signs: [`Signature::spend_digest`].
const SPEND: u8 = 0x01;
/// A guard: [`SigningKey::link`].
const LINK: u8 = 0x02;
/// The commitment to the 64 chain ends, which is the public key: `SigningKey::key_hasher`.
const KEY: u8 = 0x03;
// Only the signer computes these, in keyed BLAKE3.
/// A chain start, under the key's seed: `SigningKey::start`.
const START: u8 = 0x04;
/// The nonce key, under the key's seed: `SigningKey::nonce_key`.
const NONCE: u8 = 0x05;
/// One salt trial, under the nonce key: `SigningKey::salt`.
const SALT: u8 = 0x06;
