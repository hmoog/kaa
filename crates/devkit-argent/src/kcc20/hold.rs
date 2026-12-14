//! How an account holds a token output.

/// How an account holds a token output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hold {
    /// By covenant ID. The account output is the authority.
    Account,
    /// At the receive address. A coin at that address is the authority.
    Address,
}
