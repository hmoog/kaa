//! What a spend does to the account it spends: keep it, point it at another controller, or close
//! it.

use kaspa_hashes::Hash;

/// What a spend does to the account it spends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountOperation {
    /// The account comes back as it is, naming the controller it names.
    Keep,
    /// The account comes back naming this controller.
    ChangeController(Hash),
    /// The account is spent for the last time and has no successor.
    Close,
}
