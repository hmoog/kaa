//! Code as it is assembled.

use core::ops::Range;

/// Code assembled from [`crate::Asm`] by [`crate::Asm::assemble`]: its `N` bytes, and where the
/// block of each of its `L` labels stands in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembled<const N: usize, const L: usize> {
    /// The bytes of the code.
    pub bytes: [u8; N],
    /// Where the block of each label stands in `bytes`, by label.
    pub blocks: [Range<usize>; L],
}

impl<const N: usize, const L: usize> Assembled<N, L> {
    /// Where the block of `label` stands in `bytes`.
    pub const fn block(&self, label: usize) -> Range<usize> {
        let block = &self.blocks[label];
        block.start..block.end
    }
}
