//! kaa-script: Kaspa script code written as what it does.
//!
//! A script written by hand is a run of bytes, and a reader has to tell
//! opcodes from pushed data. [`Asm`] writes it as opcodes, pushes, numbers,
//! labeled blocks, branches and three Kaspa idioms built in, and assembles it
//! into bytes at compile time. Each labeled block is noted where it stands,
//! so that a script can name the runs of its code, and a test can put other
//! code in place of one. It knows nothing of what the code is for:
//! `kaa-account` writes the account's script in it.
//!
//! Experimental research code. See `README.md`.

mod asm;
mod assembled;

pub use asm::Asm;
pub use assembled::Assembled;
