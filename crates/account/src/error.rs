//! What the account and the address refuse.

use std::fmt;

/// What [`crate::Account`] and [`crate::Address`] refuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// An account that names zero, the covenant ID of every ordinary coin.
    /// Zero closes an account instead ([`crate::Account::close`]).
    ZeroController,
    /// The address of account ID zero. No account has that ID, and a coin
    /// paid there is released by nothing.
    ZeroAccountId,
    /// Code longer than the block of the rule it would stand in.
    CodeTooLong,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::ZeroController => "an account names a nonzero controller: zero closes it",
            Error::ZeroAccountId => "an address needs a nonzero account ID",
            Error::CodeTooLong => "the code is longer than the block of the rule it stands in",
        })
    }
}

impl std::error::Error for Error {}
