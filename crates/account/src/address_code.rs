//! The address's code: what its script holds after the account ID.

use std::ops::Range;

use kaa_script::Asm;

use crate::AddressRule::{self, *};

/// The address's code: its one rule. The same for every standard address
/// ([`AddressCode::STANDARD`]).
///
/// ```text
/// AccountIsSpent            [account ID]         -> [inputs that carry it]
/// ```
///
/// The bytes are open: a test puts other code in place of the rule
/// ([`AddressCode::block`]) to show what it stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddressCode(pub [u8; AddressCode::LEN]);

impl Default for AddressCode {
    /// The standard code.
    fn default() -> Self {
        AddressCode::STANDARD
    }
}

impl AddressCode {
    /// The length of the code.
    pub const LEN: usize = 1;

    /// The code of every standard address.
    pub const STANDARD: AddressCode = AddressCode(AddressCode::WRITTEN.0);

    /// Whether this is the standard code.
    pub fn is_standard(&self) -> bool {
        *self == AddressCode::STANDARD
    }

    /// Where the code of `rule` stands.
    pub const fn block(rule: AddressRule) -> Range<usize> {
        let (start, end) = AddressCode::WRITTEN.1[rule as usize];
        start..end
    }

    /// The code as the script runs it.
    const LAYOUT: &'static [Asm] = &[AccountIsSpent.asm()];

    /// The layout written out, and where each rule's code stands in it:
    /// every rule stands once.
    const WRITTEN: ([u8; AddressCode::LEN], [(usize, usize); AddressRule::COUNT]) = Asm::assemble(AddressCode::LAYOUT);
}
