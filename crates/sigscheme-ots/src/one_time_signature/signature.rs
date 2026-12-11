//! A one-time signature.
//!
//! Part of the copy of kaspa-ots-chain that `src/one_time_signature.rs`
//! describes, and outside KAA's license with it.

use kaa_account::Word;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub salt: Word,
    pub proof: Vec<u8>,
}
