//! A signature script held in place, for a script whose length is known only when it is written.

use core::ops::Deref;

/// A signature script of at most `N` bytes, held in place. It derefs to its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignatureScript<const N: usize> {
    /// The script's bytes, then zeros.
    bytes: [u8; N],
    /// The script's length.
    len: usize,
}

impl<const N: usize> SignatureScript<N> {
    /// The signature script of the bytes `script`. Panics if they are more than `N`.
    pub fn new(script: &[u8]) -> Self {
        assert!(script.len() <= N, "a signature script fits the bytes it is held in");
        let mut bytes = [0; N];
        bytes[..script.len()].copy_from_slice(script);
        Self { bytes, len: script.len() }
    }
}

impl<const N: usize> Deref for SignatureScript<N> {
    fn deref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    type Target = [u8];
}
