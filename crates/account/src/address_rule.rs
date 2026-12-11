//! The rule of the address script, with its code.

use std::ops::Range;

use kaa_script::Asm::{self, Ops};
use kaspa_txscript::opcodes::codes::OpCovInputCount;

use crate::Address;

/// The rule of the address script. It is the address's whole code after
/// its slot ([`Address`]), so that a test can put other code in its place
/// and show what the rule stops.
///
/// The script pushes the account ID and runs on nothing else: a coin's
/// witness is the script alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressRule {
    /// `[account ID] -> [inputs that carry it]`. True when there is one,
    /// and only the account carries its ID.
    AccountIsSpent,
}

impl AddressRule {
    /// The number of rules: the last one's label, plus one. The assembler
    /// refuses a count that does not match the labels in the code.
    pub(crate) const COUNT: usize = AddressRule::AccountIsSpent as usize + 1;

    /// The rule's code, as the standard code holds it.
    pub const fn code(self) -> &'static [u8] {
        let block = self.block();
        const { &Address::CODE.bytes }.split_at(block.end).0.split_at(block.start).1
    }

    /// Where the rule's code stands in the address's code ([`Address::code`]).
    pub const fn block(self) -> Range<usize> {
        Address::CODE.block(self as usize)
    }

    /// The rule's code as a block of the address script, labeled with the
    /// rule's place among the rules.
    pub(crate) const fn asm(self) -> Asm {
        Asm::Block { label: self as usize, body: self.body() }
    }

    /// The rule's code, written as what it does.
    const fn body(self) -> &'static [Asm] {
        match self {
            AddressRule::AccountIsSpent => &[Ops(&[OpCovInputCount])],
        }
    }
}
