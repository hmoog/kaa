//! The rule of the address script, with its code.

use kaa_script::Asm::{self, Ops};
use kaspa_txscript::opcodes::codes::OpCovInputCount;

use crate::AddressCode;

/// The rule of the address script. It is the address's whole code
/// ([`crate::AddressCode`]), so that a test can put other code in its place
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
    /// The number of rules.
    pub(crate) const COUNT: usize = 1;

    /// The rule's code, as the address's code holds it
    /// ([`AddressCode::block`]).
    pub const fn code(self) -> &'static [u8] {
        let block = AddressCode::block(self);
        const { &AddressCode::STANDARD.0 }.split_at(block.end).0.split_at(block.start).1
    }

    /// The rule's code as a block of the address's code, labeled with the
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
