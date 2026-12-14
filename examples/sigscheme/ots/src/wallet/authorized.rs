//! A signature the journal released.

use kaspa_consensus_core::tx::Transaction;

use crate::one_time_signature::Signature;

/// A released signature and the transaction it was proven against.
#[derive(Clone, Debug)]
pub struct Authorized {
    /// The released signature.
    pub signature: Signature,
    /// The transaction it was proven against.
    pub transaction: Transaction,
}
