//! The address's code: what its script holds after the account ID.

use kaa_script::{Asm, Assembled};

use crate::AddressRule::{self, *};

/// The address's code: its one rule. The same for every standard address
/// ([`AddressCode::STANDARD`]).
///
/// ```text
/// AccountIsSpent            [account ID]         -> [inputs that carry it]
/// ```
///
/// The bytes are open: a test puts other code in place of the rule
/// ([`AddressRule::block`]) to show what it stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddressCode(pub [u8; AddressCode::LEN]);

impl Default for AddressCode {
    /// The standard code.
    fn default() -> Self {
        AddressCode(AddressCode::STANDARD.bytes)
    }
}

impl AddressCode {
    /// The length of the code.
    pub const LEN: usize = 1;

    /// The code of every standard address, and where its rule stands in
    /// it.
    pub const STANDARD: Assembled<{ AddressCode::LEN }, { AddressRule::COUNT }> = Asm::assemble(&[AccountIsSpent.asm()]);

    /// Whether this is the standard code.
    pub fn is_standard(&self) -> bool {
        self.0 == AddressCode::STANDARD.bytes
    }
}
