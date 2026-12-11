//! A script with one 32-byte slot.

use kaspa_consensus_core::tx::ScriptPublicKey;
use kaspa_txscript::pay_to_script_hash_script;

use crate::Word;

/// A script with one 32-byte slot: `before`, the slot, `after`. `before`
/// ends with the opcode that pushes the slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Template {
    /// The template `before`, slot, `after`. Only the scripts' own module
    /// makes one.
    pub(super) fn new(before: Vec<u8>, after: Vec<u8>) -> Self {
        Self { before, after }
    }

    /// The script with `slot` filled in.
    pub fn redeem(&self, slot: &Word) -> Vec<u8> {
        [&self.before[..], &slot[..], &self.after[..]].concat()
    }

    /// The P2SH script of an output that holds the script with `slot`.
    pub fn script(&self, slot: &Word) -> ScriptPublicKey {
        pay_to_script_hash_script(&self.redeem(slot))
    }

    /// The script's size in bytes.
    pub fn len(&self) -> usize {
        self.before.len() + 32 + self.after.len()
    }

    /// Never: a template holds at least its slot.
    pub fn is_empty(&self) -> bool {
        false
    }
}
