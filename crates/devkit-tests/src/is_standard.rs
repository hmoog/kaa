//! Whether an account or an address is the standard one, for a test that
//! edits one.

use kaa_account::{Account, Address};

/// Whether an account or an address is the standard one: its script is the
/// standard script with its own covenant ID in the slot. The framework
/// makes no other. Only a test puts other code in place of a rule
/// ([`crate::WithoutRule`]).
pub trait IsStandard {
    /// Whether this is the standard one.
    fn is_standard(&self) -> bool;
}

impl IsStandard for Account {
    fn is_standard(&self) -> bool {
        *self == Account::new(self.controller())
    }
}

impl IsStandard for Address {
    fn is_standard(&self) -> bool {
        *self == Address::new(self.account_id())
    }
}
