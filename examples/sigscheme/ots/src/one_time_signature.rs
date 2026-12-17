//! The one-time signature: WOTS+C over BLAKE3, in the format the opcode `OpWotsC` verifies.
//!
//! WOTS+C is the one-time signature of SPHINCS+C (<https://eprint.iacr.org/2022/778>, section 5).
//! A signer searches for a counter that puts the digits of the signed challenge on a fixed sum, so
//! a signature needs no checksum chains. The format is the one of `kaspa-txscript` in Rusty Kaspa's
//! branch `pq`, its `src/opcodes/wots_c.rs`:
//!
//! - **Chains.** 52 chains of 31 steps over 32-byte words. A step is keyed BLAKE3 of the public
//!   seed and the word, under a key BLAKE3 derives from [`CHAIN_CONTEXT`] and two bytes: the index
//!   of the chain and the index of the step.
//! - **The public key.** Keyed BLAKE3 of the public seed and the 52 chain ends, under the key
//!   BLAKE3 derives from [`COMPRESSION_CONTEXT`].
//! - **The challenge.** Keyed BLAKE3 of the public seed, the 32-byte message hash and a 32-byte
//!   counter, under the key BLAKE3 derives from [`MESSAGE_CONTEXT`]. Its 52 digits of five bits
//!   each say how far each chain is opened, and they sum to 806 in every signature.
//! - **The signature.** The public seed, the value of each chain at its digit and the counter:
//!   1,728 bytes.
//!
//! What is this crate's own:
//!
//! - **The message hash.** `OpWotsC` takes 32 bytes. Here they are `BLAKE3(SPEND || message)`
//!   ([`Signature::spend_digest`]).
//! - **The seed.** A key is 32 secret bytes. The chain starts and the public seed are keyed BLAKE3
//!   under them.
//! - **The guard.** `BLAKE3(LINK || previous || pk)` ([`SigningKey::link`]), which chains the keys
//!   as kaspa-ots-chain (`github.com/michaelsutton/kaspa-ots-chain`) chains its own.

mod signature;
mod signing_key;

pub use signature::Signature;
pub use signing_key::SigningKey;

/// The context BLAKE3 derives the key of a chain step from. The index of the chain and the index of
/// the step follow as the two bytes of key material.
const CHAIN_CONTEXT: &str = "Kaspa WOTS+C BLAKE3 chain key v1";
/// The context BLAKE3 derives the key of the challenge from, with no key material.
const MESSAGE_CONTEXT: &str = "Kaspa WOTS+C BLAKE3 message key v1";
/// The context BLAKE3 derives the key of the public key from, with no key material.
const COMPRESSION_CONTEXT: &str = "Kaspa WOTS+C BLAKE3 compression key v1";

// The tags of this crate. Each is one byte, no two are the same, and each is spelled in one
// function only. A format that changes gets a new byte, and a byte that is retired is never used
// again: 0x01 and 0x03 to 0x06 are retired.
//
// A script computes these two too, with the same bytes: contracts/sigscheme.ag, this crate's own
// script, writes them out.
/// The message hash a one-time key signs: [`Signature::spend_digest`].
const SPEND: u8 = 0x07;
/// A guard: [`SigningKey::link`].
const LINK: u8 = 0x02;
// Only the signer computes these, in keyed BLAKE3.
/// A chain start, under the key's seed: `SigningKey::start`.
const START: u8 = 0x08;
/// The public seed, under the key's seed: `SigningKey::public_seed`.
const SEED: u8 = 0x09;
