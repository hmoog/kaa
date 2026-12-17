//! kaa-core-txscript: Kaspa's transaction scripts, written without `std`.
//!
//! It holds Kaspa's opcodes ([`opcodes`]), an assembler for script code ([`Asm`]), and pay to
//! script hash ([`RedeemScript`]): the script public key that holds a script's hash, and the
//! signature script that reveals the script. A signature script whose length is known only when it
//! is written is held in place ([`SignatureScript`]). The script engine is kaspa-txscript's.
//!
//! A script written by hand is a run of bytes, and a reader has to tell opcodes from pushed data.
//! [`Asm`] writes it as opcodes, pushes, numbers, labeled blocks, branches and four Kaspa idioms
//! built in, and assembles it into bytes at compile time. Each labeled block is noted where it
//! stands, so that a script can name the runs of its code.
//!
//! It runs without `std` and allocates nothing, so it builds for a zkVM too. kaspa-txscript, which
//! needs `std`, has the same opcodes and P2SH.
//!
//! Experimental research code. See `README.md`.

#![no_std]

mod asm;
mod assembled;
pub mod opcodes;
mod redeem_script;
mod signature_script;

pub use asm::Asm;
pub use assembled::Assembled;
pub use redeem_script::{RedeemScript, pay_to_script_hash_signature_script_len};
pub use signature_script::SignatureScript;
