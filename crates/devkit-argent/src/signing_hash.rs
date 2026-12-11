//! The signing hash of a spend that passed every check.

use std::fmt::Debug;

use kaa_account::Word;

/// The engine's signing hash of the sigscheme's input in a spend that
/// passed every check of [`crate::Spend`]. Only a spend makes one, so a library
/// that signs nothing but this signs nothing the builder has not checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SigningHash(Word);

impl SigningHash {
    /// The hash of a spend that passed every check. Only
    /// [`crate::Spend`] makes one.
    pub(crate) fn new(m: Word) -> Self {
        Self(m)
    }

    /// The 32 bytes a signature is made over.
    pub fn bytes(&self) -> Word {
        self.0
    }
}
