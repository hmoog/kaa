//! An ordinary payment.

use kaspa_consensus_core::tx::{ScriptPublicKey, TransactionOutput};

use crate::ScriptPublicKeyTestExt;

/// An output of `value` under [`ScriptPublicKeyTestExt::ordinary`]: an ordinary payment to whoever
/// builds the transaction.
pub fn pay(value: u64) -> TransactionOutput {
    TransactionOutput::new(value, ScriptPublicKey::ordinary())
}
