//! A one-time signature.

use kaa_devkit_argent::Word;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub salt: Word,
    pub proof: Vec<u8>,
}
