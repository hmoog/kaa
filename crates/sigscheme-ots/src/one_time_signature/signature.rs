//! A one-time signature.

use kaa_account::Word;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub salt: Word,
    pub proof: Vec<u8>,
}
