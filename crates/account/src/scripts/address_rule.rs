//! The rule of the address script.

/// The rule of the address script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressRule {
    /// An input carries the account ID.
    AccountIsSpent,
}
