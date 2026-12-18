//! A signature the journal released.

use kaa_examples_sigscheme_ots_contract::Signature;
use kaspa_consensus_core::tx::Transaction;

/// A released signature and the transaction that was assembled with it.
#[derive(Clone, Debug)]
pub struct Authorized {
    /// The released signature.
    pub signature: Signature,
    /// The transaction that was assembled with it.
    pub transaction: Transaction,
}
