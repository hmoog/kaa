//! The exact bytes a one-time key signs for this controller.
//!
//! `contracts/effects.ag` and `contracts/ots_controller.ag` rebuild these bytes
//! from transaction introspection. The encodings here must match
//! them exactly. `docs/protocol.md` specifies each field.

use kaa_account::{Output, Word};
use kaspa_consensus_core::{
    constants::{MAX_SOMPI, TX_VERSION_TOCCATA},
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{ScriptPublicKey, Transaction, TransactionOutpoint, UtxoEntry},
};
use serde::{Deserialize, Serialize};

pub const INPUTS_TAG: &[u8] = b"KOA1/in";
pub const OUTPUTS_TAG: &[u8] = b"KOA1/out";
pub const EFFECTS_TAG: &[u8] = b"KOA1/fx";
pub const SPEND_TAG: &[u8] = b"KOA1/spend";
/// The tag and five 32-byte words.
pub const MESSAGE_BYTES: usize = SPEND_TAG.len() + 5 * 32;
/// One signed message.
pub type MessageBytes = [u8; MESSAGE_BYTES];

/// Script numbers are signed. Every integer the script widens to eight bytes
/// must stay within this range for the widened bytes to equal `to_le_bytes`.
const MAX_SCRIPT_INT: u64 = i64::MAX as u64;

/// How many inputs and outputs one signature can cover. The script's
/// loops are unrolled, so these numbers are part of the script: a
/// controller compiled with other bounds is of another type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    /// Inputs, the account, the controller and whatever stands between
    /// them included.
    pub inputs: usize,
    /// Outputs, their successors included.
    pub outputs: usize,
}

impl Bounds {
    /// The bounds in `contracts/effects.ag`.
    pub const SHIPPED: Bounds = Bounds { inputs: 16, outputs: 8 };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageError {
    /// The account and the controller that signs are two inputs at least,
    /// and their successors two outputs.
    Empty,
    TooManyInputs(usize, usize),
    TooManyOutputs(usize, usize),
    DuplicateInput(TransactionOutpoint),
    AmountOutOfRange,
    /// Inputs do not cover outputs, so no valid transaction has these effects.
    Overspend,
    LockTimeOutOfRange,
    /// The transaction uses a field the controller pins to a fixed value.
    UnsupportedTransaction(&'static str),
    EntryCountMismatch,
    ZeroWord(&'static str),
    /// The guard would stay in place. A one-time key signs once.
    GuardUnchanged,
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "a spend needs the account, the controller that signs and their two successors"),
            Self::TooManyInputs(n, bound) => write!(f, "{n} inputs exceed the script bound of {bound}"),
            Self::TooManyOutputs(n, bound) => write!(f, "{n} outputs exceed the script bound of {bound}"),
            Self::DuplicateInput(point) => write!(f, "outpoint {point} appears twice"),
            Self::AmountOutOfRange => write!(f, "an amount is zero or exceeds the Kaspa supply"),
            Self::Overspend => write!(f, "outputs exceed inputs"),
            Self::LockTimeOutOfRange => write!(f, "lock time exceeds the script integer range"),
            Self::UnsupportedTransaction(what) => write!(f, "unsupported transaction: {what}"),
            Self::EntryCountMismatch => write!(f, "one spent UTXO entry is required per input"),
            Self::ZeroWord(name) => write!(f, "{name} must be nonzero"),
            Self::GuardUnchanged => write!(f, "a one-time guard cannot stay in place"),
        }
    }
}

impl std::error::Error for MessageError {}

/// One spent input as the controller commits to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpentInput {
    pub outpoint: TransactionOutpoint,
    /// Sompi held by the spent UTXO.
    pub value: u64,
    pub sequence: u64,
}

/// The node's script serialization: two big-endian version bytes, then the program.
pub fn versioned_script(script: &ScriptPublicKey) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 + script.script().len());
    bytes.extend_from_slice(&script.version().to_be_bytes());
    bytes.extend_from_slice(script.script());
    bytes
}

/// Everything the owner signs about a transaction, in transaction order:
/// the whole transaction. Input 0 is the account and output 0 its
/// successor. The controller that signs follows, behind whatever
/// controllers stand between the account and it, and each of them comes
/// back at the output with the index of its input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effects {
    pub lock_time: u64,
    pub inputs: Vec<SpentInput>,
    /// Each with the covenant ID it carries. Which input of that covenant
    /// admits the output is that covenant's own rule: the script language
    /// exposes no way to read it, so it is not signed.
    pub outputs: Vec<Output>,
}

impl Effects {
    /// Sompi the inputs hold beyond the outputs: the miner's fee.
    pub fn fee(&self) -> Result<u64, MessageError> {
        fn total(values: impl Iterator<Item = u64>) -> Result<u64, MessageError> {
            let mut sum = 0u64;
            for value in values {
                if value == 0 || value > MAX_SOMPI {
                    return Err(MessageError::AmountOutOfRange);
                }
                sum = sum.checked_add(value).filter(|sum| *sum <= MAX_SOMPI).ok_or(MessageError::AmountOutOfRange)?;
            }
            Ok(sum)
        }
        let spent = total(self.inputs.iter().map(|input| input.value))?;
        let created = total(self.outputs.iter().map(|output| output.value))?;
        spent.checked_sub(created).ok_or(MessageError::Overspend)
    }

    fn check(&self, bounds: &Bounds) -> Result<(), MessageError> {
        if self.inputs.len() < 2 || self.outputs.len() < 2 {
            return Err(MessageError::Empty);
        }
        if self.inputs.len() > bounds.inputs {
            return Err(MessageError::TooManyInputs(self.inputs.len(), bounds.inputs));
        }
        if self.outputs.len() > bounds.outputs {
            return Err(MessageError::TooManyOutputs(self.outputs.len(), bounds.outputs));
        }
        if self.lock_time > MAX_SCRIPT_INT {
            return Err(MessageError::LockTimeOutOfRange);
        }
        for (index, input) in self.inputs.iter().enumerate() {
            if self.inputs[..index].iter().any(|earlier| earlier.outpoint == input.outpoint) {
                return Err(MessageError::DuplicateInput(input.outpoint));
            }
        }
        self.fee().map(|_| ())
    }

    /// `"KOA1/in" || (txid || index LE8 || value LE8 || sequence LE8)*`
    pub fn inputs_preimage(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(INPUTS_TAG.len() + 56 * self.inputs.len());
        bytes.extend_from_slice(INPUTS_TAG);
        for input in &self.inputs {
            bytes.extend_from_slice(&input.outpoint.transaction_id.as_bytes());
            bytes.extend_from_slice(&u64::from(input.outpoint.index).to_le_bytes());
            bytes.extend_from_slice(&input.value.to_le_bytes());
            bytes.extend_from_slice(&input.sequence.to_le_bytes());
        }
        bytes
    }

    /// `"KOA1/out" || (value LE8 || covenant ID || script length LE8 || versioned script)*`
    pub fn outputs_preimage(&self) -> Vec<u8> {
        let mut bytes = Vec::from(OUTPUTS_TAG);
        for output in &self.outputs {
            let script = versioned_script(&output.script);
            bytes.extend_from_slice(&output.value.to_le_bytes());
            bytes.extend_from_slice(&output.covenant_id().as_bytes());
            bytes.extend_from_slice(&(script.len() as u64).to_le_bytes());
            bytes.extend_from_slice(&script);
        }
        bytes
    }

    /// `BLAKE3("KOA1/fx" || lock time LE8 || BLAKE3(inputs) || BLAKE3(outputs))`
    ///
    /// Refused for effects the script compiled with `bounds` could not
    /// rebuild, so that no key is spent on them.
    pub fn commitment(&self, bounds: &Bounds) -> Result<Word, MessageError> {
        self.check(bounds)?;
        let mut hasher = blake3::Hasher::new();
        hasher.update(EFFECTS_TAG);
        hasher.update(&self.lock_time.to_le_bytes());
        hasher.update(blake3::hash(&self.inputs_preimage()).as_bytes());
        hasher.update(blake3::hash(&self.outputs_preimage()).as_bytes());
        Ok(*hasher.finalize().as_bytes())
    }

    /// Read the effects of an assembled transaction. `entries` are the spent
    /// UTXOs in input order. Fields the controller pins must hold
    /// their pinned values. An output is read with whatever covenant
    /// binding it has.
    pub fn of_transaction(tx: &Transaction, entries: &[UtxoEntry], bounds: &Bounds) -> Result<Self, MessageError> {
        if tx.inputs.len() != entries.len() {
            return Err(MessageError::EntryCountMismatch);
        }
        if tx.version != TX_VERSION_TOCCATA {
            return Err(MessageError::UnsupportedTransaction("version"));
        }
        if tx.subnetwork_id != SUBNETWORK_ID_NATIVE || tx.gas != 0 {
            return Err(MessageError::UnsupportedTransaction("subnetwork or gas"));
        }
        if !tx.payload.is_empty() {
            return Err(MessageError::UnsupportedTransaction("payload"));
        }
        let effects = Self {
            lock_time: tx.lock_time,
            inputs: tx
                .inputs
                .iter()
                .zip(entries)
                .map(|(input, entry)| SpentInput { outpoint: input.previous_outpoint, value: entry.amount, sequence: input.sequence })
                .collect(),
            outputs: tx
                .outputs
                .iter()
                .map(|output| Output { value: output.value, script: output.script_public_key.clone(), covenant: output.covenant })
                .collect(),
        };
        effects.check(bounds)?;
        Ok(effects)
    }
}

/// The message one signature covers. Fixed length, so it needs no framing.
///
/// It names the controller that signs, the account it acts for, the guard
/// the key opens, the guard the controller holds afterwards and the exact
/// transaction effects. The effects cover the account and every
/// controller between the account and this one too: their outpoints as
/// inputs and their successors, scripts included, as outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpendMessage {
    /// The covenant ID of the controller that signs.
    pub controller_id: Word,
    /// The account's covenant ID.
    pub account_id: Word,
    pub guard: Word,
    /// The guard the controller's successor will hold.
    pub previous: Word,
    pub effects: Word,
}

impl SpendMessage {
    /// `"KOA1/spend" || controller || account || guard || previous || effects`
    ///
    /// The signature is upstream's: over `BLAKE3("KOC2/msg" || salt ||
    /// these bytes)`, which is what [`kaspa_ots_chain::ots::SigningKey::sign_v2`]
    /// computes.
    pub fn bytes(&self) -> Result<[u8; MESSAGE_BYTES], MessageError> {
        for (word, name) in [
            (&self.controller_id, "controller ID"),
            (&self.account_id, "account ID"),
            (&self.guard, "guard"),
            (&self.previous, "successor guard"),
        ] {
            if *word == [0; 32] {
                return Err(MessageError::ZeroWord(name));
            }
        }
        if self.previous == self.guard {
            return Err(MessageError::GuardUnchanged);
        }
        let mut bytes = [0; MESSAGE_BYTES];
        let mut at = 0;
        for part in [SPEND_TAG, &self.controller_id, &self.account_id, &self.guard, &self.previous, &self.effects] {
            bytes[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
        debug_assert_eq!(at, MESSAGE_BYTES);
        Ok(bytes)
    }
}
