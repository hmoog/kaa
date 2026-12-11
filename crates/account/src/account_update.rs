//! What updating an account gives.

use crate::Account;

/// An account updated to name another controller ([`Account::update`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountUpdate {
    /// The account naming the next controller, its code unchanged: what
    /// the account's successor holds.
    pub successor: Account,
    /// The signature script that spends the account and leaves that
    /// successor. It holds no signature: the controller right after the
    /// account authorizes the spend.
    pub signature_script: Vec<u8>,
}
