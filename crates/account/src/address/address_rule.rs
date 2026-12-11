//! The rule of the address script.

use std::ops::Range;

use crate::Address;

/// The rule of the address script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressRule {
    /// An input carries the account ID.
    AccountIsSpent,
}

impl AddressRule {
    /// Where the rule's block stands in [`Address::CODE`]: after
    /// [`crate::Address::SLOT`] in [`crate::Address::redeem`].
    pub fn block(self) -> Range<usize> {
        match self {
            AddressRule::AccountIsSpent => 0..Address::CODE.len(),
        }
    }
}
