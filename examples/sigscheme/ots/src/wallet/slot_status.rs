//! What the journal holds for one slot.

/// Where a guard sits in the chain and whether its key is already committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotStatus {
    /// Slots count down from the head. Slot 1 holds the last key.
    pub slot: u32,
    /// A signature for this slot may exist outside the wallet.
    pub bound: bool,
    /// The last key of the chain. It can only install a replacement.
    pub terminal: bool,
}
