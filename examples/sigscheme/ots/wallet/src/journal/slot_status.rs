//! What the journal holds for one slot.

/// Where a public key sits in the chain and whether its key is already committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotStatus {
    /// The slot of the public key. Slots count from 1, the slot of the head, whose key signs
    /// first.
    pub slot: u32,
    /// Whether a signature for the slot may exist outside the journal.
    pub bound: bool,
    /// Whether the slot holds the last key of the chain.
    pub terminal: bool,
}
