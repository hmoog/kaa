//! The account's script and the address script, written opcode by opcode.
//!
//! Each is a fixed template with one 32-byte slot: the address holds the
//! account ID there, the account the covenant ID of its controller. A
//! script is the template with the slot filled in, and its output carries
//! the P2SH hash of that script. So an address is a pure function of an
//! account ID: [`Template::script`] fills in the ID and hashes.
//!
//! Each script is a short run of blocks, and each block below has a comment
//! that says what it checks and what it does to the stack. A stack is
//! written bottom first: `[next, i]` has `i` on top. Every rule is a block
//! of its own, so that a test can take one out and show what it stops:
//! `account_without` and `address_without`, built only with the feature
//! `test-hooks`.
//!
//! The account's script, block by block. Its witness pushes `next`, the
//! controller the account names next:
//!
//! ```text
//! OpData32 <controller>     [next]               -> [next, controller]
//! CONTROLLER_RIGHT_AFTER    [next, controller]   -> [next]
//! ZERO_CLOSES               [next]               -> [next]; zero goes to OpElse
//!     NEXT_IS_32_BYTES      [next]               -> [next]
//!     ONE_SUCCESSOR         [next]               -> [next]
//!     FIND_SUCCESSOR        [next]               -> [next, i]
//!     VALUE_IS_KEPT         [next, i]            -> [next, i]
//!     NEXT_AS_PUSH          [next, i]            -> [i, 0x20 || next]
//!     own_code(tail)        [i, 0x20 || next]    -> [i, script]
//!     AS_P2SH               [i, script]          -> [i, P2SH script]
//!     SUCCESSOR_HOLDS_IT    [i, P2SH script]     -> [true or false]
//! OpElse
//!     CLOSED_FOR_GOOD       [next]               -> [true or false]
//! OpEndIf
//! ```
//!
//! The address script:
//!
//! ```text
//! OpData32 <account ID>     []                   -> [account ID]
//! ACCOUNT_IS_SPENT          [account ID]         -> [inputs that carry it]
//! ```

use kaspa_consensus_core::tx::ScriptPublicKey;
use kaspa_txscript::{opcodes::codes::*, pay_to_script_hash_script};

use crate::Word;

/// A script with one 32-byte slot: `before`, the slot, `after`. `before`
/// ends with the opcode that pushes the slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Template {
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

// ---------------------------------------------------------------------------
// The account
// ---------------------------------------------------------------------------

/// The rules of the account's script, in the order the script holds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRule {
    /// The input right after the account carries the covenant ID it names.
    ControllerRightAfter,
    /// A next controller that reads as false, zero, closes the account.
    /// Without this rule, zero is named like any other controller.
    ZeroCloses,
    /// The controller it names next is 32 bytes.
    NextIs32Bytes,
    /// The account authorizes exactly one output.
    OneSuccessor,
    /// That output keeps the account's value.
    ValueIsKept,
    /// That output holds the account's script, naming the next controller.
    SuccessorScript,
    /// Closed, the account authorizes no output: it does not come back.
    ClosedForGood,
}

/// `[next, controller] -> [next]`. The input right after the account
/// carries the covenant ID of the controller the account names. Rule
/// [`AccountRule::ControllerRightAfter`].
const CONTROLLER_RIGHT_AFTER: &[u8] = &[OpTxInputIndex, Op1Add, OpInputCovenantId, OpEqualVerify];

/// `[next] -> [next]`, and the branch to take. A next controller that reads
/// as false, an empty push or 32 zero bytes, takes the branch after
/// `OpElse` and closes the account. Any other goes on below. Rule
/// [`AccountRule::ZeroCloses`].
const ZERO_CLOSES: &[u8] = &[OpDup, OpIf];

/// `[next] -> [next]`. The next controller is 32 bytes: in the successor's
/// script it is a 32-byte push, and a longer one would run into the code
/// after it. Rule [`AccountRule::NextIs32Bytes`].
const NEXT_IS_32_BYTES: &[u8] = &[OpSize, OpData1, 32, OpNumEqualVerify];

/// `[next] -> [next]`. The account's input authorizes exactly one output:
/// its successor. Rule [`AccountRule::OneSuccessor`].
const ONE_SUCCESSOR: &[u8] = &[OpTxInputIndex, OpAuthOutputCount, Op1, OpNumEqualVerify];

/// `[next] -> [next, i]`. The index of that output among the outputs. No
/// rule: the blocks after it read the output it finds.
const FIND_SUCCESSOR: &[u8] = &[OpTxInputIndex, Op0, OpAuthOutputIdx];

/// `[next, i] -> [next, i]`. The successor holds the account's value. Rule
/// [`AccountRule::ValueIsKept`].
const VALUE_IS_KEPT: &[u8] = &[OpDup, OpTxOutputAmount, OpTxInputIndex, OpTxInputAmount, OpNumEqualVerify];

// The next four blocks are rule `AccountRule::SuccessorScript`: the
// successor holds this script with `next` in the slot. They build that
// script, hash it into a P2SH script, and compare.

/// `[next, i] -> [i, 0x20 || next]`. The slot of the successor's script:
/// `OpData32` followed by the next controller.
const NEXT_AS_PUSH: &[u8] = &[OpSwap, OpData1, 32, OpSwap, OpCat];

/// `[i, 0x20 || next] -> [i, successor's script]`. Appends the code after
/// the slot, `tail` bytes, which the script reads back from the end of its
/// own signature script. In P2SH the last push of a signature script is
/// the script it runs, whose hash the input's output holds, so those bytes
/// are this script's own and nobody else's. `0x80 | tail` is `-tail` as a
/// number of the script engine.
fn own_code(tail: u8) -> [u8; 10] {
    [OpTxInputIndex, OpDup, OpTxInputScriptSigLen, OpDup, OpData1, 0x80 | tail, OpAdd, OpSwap, OpTxInputScriptSigSubstr, OpCat]
}

/// `[i, script] -> [i, its P2SH script]`. The script public key of an
/// output that holds `script`, as `OpTxOutputSpk` gives it: version 0
/// (`00 00`), `OpBlake2b` (`aa`), a 32-byte push (`20`), the script's hash,
/// `OpEqual` (`87`).
const AS_P2SH: &[u8] = &[OpBlake2b, OpData4, 0x00, 0x00, 0xaa, 0x20, OpSwap, OpCat, OpData1, 0x87, OpCat];

/// `[i, P2SH script] -> [true or false]`. The successor holds it.
const SUCCESSOR_HOLDS_IT: &[u8] = &[OpSwap, OpTxOutputSpk, OpEqual];

/// `[next] -> [true or false]`, in the branch for zero. The account's input
/// authorizes no output: a closed account does not come back. Rule
/// [`AccountRule::ClosedForGood`].
const CLOSED_FOR_GOOD: &[u8] = &[OpDrop, OpTxInputIndex, OpAuthOutputCount, OpNot];

/// The account's script.
///
/// A next controller that reads as false, zero, closes the account: it is
/// spent with its controller for the last time and does not come back. So
/// the account never comes to name zero, and whatever the controller
/// approves, the account's value included, leaves.
pub fn account() -> Template {
    assemble(|_, block| block)
}

/// The account's script without `rule`, for a test that shows what the
/// rule stops. In its place stands what keeps the rest working. Only with
/// the feature `test-hooks`.
#[cfg(feature = "test-hooks")]
pub fn account_without(rule: Option<AccountRule>) -> Template {
    assemble(|which, block| if Some(which) == rule { weakened(which) } else { block })
}

/// What stands in place of `rule` in [`account_without`].
#[cfg(feature = "test-hooks")]
fn weakened(rule: AccountRule) -> Vec<u8> {
    match rule {
        // The controller is left on the stack, and dropped.
        AccountRule::ControllerRightAfter => vec![OpDrop],
        // Every next controller takes the branch that names it.
        AccountRule::ZeroCloses => vec![Op1, OpIf],
        // `[next, i]` is left, and the script must end true.
        AccountRule::SuccessorScript => vec![OpDrop, OpDrop, Op1],
        // `[zero]` is left, and the script must end true.
        AccountRule::ClosedForGood => vec![OpDrop, Op1],
        // The block changes nothing on the stack.
        AccountRule::NextIs32Bytes | AccountRule::OneSuccessor | AccountRule::ValueIsKept => vec![],
    }
}

/// The account's script with each rule's block passed through `edit`, for
/// a test that puts another rule in its place. Only with the feature
/// `test-hooks`.
#[cfg(feature = "test-hooks")]
pub fn account_edited(edit: impl Fn(AccountRule, Vec<u8>) -> Vec<u8>) -> Template {
    assemble(edit)
}

/// The account's blocks in order, each rule's passed through `edit`.
fn assemble(edit: impl Fn(AccountRule, Vec<u8>) -> Vec<u8>) -> Template {
    use AccountRule::*;
    let rule = |which: AccountRule, block: &[u8]| edit(which, block.to_vec());
    let after = |tail: u8| -> Vec<u8> {
        let successor_script = [NEXT_AS_PUSH, &own_code(tail), AS_P2SH, SUCCESSOR_HOLDS_IT].concat();
        [
            rule(ControllerRightAfter, CONTROLLER_RIGHT_AFTER),
            rule(ZeroCloses, ZERO_CLOSES),
            rule(NextIs32Bytes, NEXT_IS_32_BYTES),
            rule(OneSuccessor, ONE_SUCCESSOR),
            FIND_SUCCESSOR.to_vec(),
            rule(ValueIsKept, VALUE_IS_KEPT),
            rule(SuccessorScript, &successor_script),
            vec![OpElse],
            rule(ClosedForGood, CLOSED_FOR_GOOD),
            vec![OpEndIf],
        ]
        .concat()
    };
    // The code after the slot holds its own length, in `own_code`, so the
    // length is found by trying until it stays the same.
    let mut tail = 0u8;
    loop {
        let after = after(tail);
        if after.len() == tail as usize {
            return Template { before: vec![OpData32], after };
        }
        assert!(after.len() < 0x80, "the account's code after its slot fits a one-byte length");
        tail = after.len() as u8;
    }
}

// ---------------------------------------------------------------------------
// The address
// ---------------------------------------------------------------------------

/// The rule of the address script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressRule {
    /// An input carries the account ID.
    AccountIsSpent,
}

/// `[account ID] -> [inputs that carry it]`. True when there is one, and
/// only the account carries its ID. Rule [`AddressRule::AccountIsSpent`].
const ACCOUNT_IS_SPENT: &[u8] = &[OpCovInputCount];

/// The address script. It runs on an empty stack: its witness is the
/// script alone.
pub fn address() -> Template {
    Template { before: vec![OpData32], after: ACCOUNT_IS_SPENT.to_vec() }
}

/// The address script without `rule`, for a test that shows what the rule
/// stops. Only with the feature `test-hooks`.
#[cfg(feature = "test-hooks")]
pub fn address_without(rule: Option<AddressRule>) -> Template {
    let after = match rule {
        // `[account ID]` is left, and the script must end true.
        Some(AddressRule::AccountIsSpent) => vec![OpDrop, Op1],
        None => ACCOUNT_IS_SPENT.to_vec(),
    };
    Template { before: vec![OpData32], after }
}
