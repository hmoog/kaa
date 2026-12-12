//! The rule of the address script, with its code.

use std::ops::Range;

use kaa_asm::Asm::{self, Ops};
use kaspa_txscript::opcodes::codes::OpCovInputCount;

use crate::Address;

/// A rule of the address's script: one block of [`Address::CODE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressRule {
    /// The account is among the inputs: one carries its ID.
    AccountIsSpent,
}

impl AddressRule {
    /// The number of rules.
    pub(crate) const COUNT: usize = AddressRule::AccountIsSpent as usize + 1;

    /// The rule's code in [`Address::CODE`].
    pub const fn code(self) -> &'static [u8] {
        let block = self.block();
        const { &Address::CODE.bytes }.split_at(block.end).0.split_at(block.start).1
    }

    /// Where the rule's code stands in the address's code ([`Address::code`]).
    pub const fn block(self) -> Range<usize> {
        Address::CODE.block(self as usize)
    }

    /// The rule's code as a block labeled with the rule.
    pub(crate) const fn asm(self) -> Asm {
        Asm::Block { label: self as usize, body: self.body() }
    }

    /// The rule's code, unassembled. Above each part is its effect on the stack, bottom first.
    const fn body(self) -> &'static [Asm] {
        match self {
            // [account ID] -> [inputs that carry it]
            AddressRule::AccountIsSpent => &[Ops(&[OpCovInputCount])],
        }
    }
}
