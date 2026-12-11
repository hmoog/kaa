//! The rule of the address script, with its code.

use kaspa_txscript::opcodes::codes::OpCovInputCount;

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
    /// The rule's code, as the address's code holds it.
    pub const fn code(self) -> &'static [u8] {
        match self {
            AddressRule::AccountIsSpent => &[OpCovInputCount],
        }
    }
}
