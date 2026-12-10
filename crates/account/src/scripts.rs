//! The account's script and the address script, written opcode by opcode.
//!
//! Each is a fixed template with one 32-byte slot: the address holds the
//! account ID there, the account the covenant ID of its controller. A
//! script is the template with the slot filled in, and its output carries
//! the P2SH hash of that script. So an address is a pure function of an
//! account ID: [`Template::script`] fills in the ID and hashes.
//!
//! Every rule is one segment of a template, so that a test can take one
//! out ([`account_without`], [`address_without`]) and show what it stops.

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

/// The rules of the account's script, in the order it checks them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRule {
    /// The input right after the account carries the covenant ID it names.
    ControllerRightAfter,
    /// A next controller that reads as false, zero, closes the account.
    /// Without this rule, zero is named like any other controller.
    ZeroCloses,
    /// The controller it names next is 32 bytes.
    NextIs32Bytes,
    /// Closed, the account authorizes no output: it does not come back.
    ClosedForGood,
    /// The account authorizes exactly one output.
    OneSuccessor,
    /// That output keeps the account's value.
    ValueIsKept,
    /// That output holds the account's script, naming the next controller.
    SuccessorScript,
}

/// The rules of the address script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressRule {
    /// A coin at the address authorizes no output.
    AuthorizesNothing,
    /// An input carries the account ID.
    AccountIsSpent,
}

/// The account's script: [`account_without`] with nothing taken out.
pub fn account() -> Template {
    account_without(None)
}

/// The address script: [`address_without`] with nothing taken out.
pub fn address() -> Template {
    address_without(None)
}

/// The account's script without `rule`, for a test that shows what the
/// rule stops. In its place stands what keeps the rest working.
pub fn account_without(rule: Option<AccountRule>) -> Template {
    account_edited(|which, segment| if Some(which) == rule { weakened(which) } else { segment })
}

/// What stands in place of `rule` in [`account_without`].
fn weakened(rule: AccountRule) -> Vec<u8> {
    match rule {
        // The controller is left on the stack, and dropped.
        AccountRule::ControllerRightAfter => vec![OpDrop],
        // `[next, index]` is left, and the script must end true.
        AccountRule::SuccessorScript => vec![OpDrop, OpDrop, Op1],
        // Every next controller takes the branch that names it.
        AccountRule::ZeroCloses => vec![Op1, OpIf],
        // `[zero]` is left, and the script must end true.
        AccountRule::ClosedForGood => vec![OpDrop, Op1],
        _ => vec![],
    }
}

/// The account's script with each rule's segment passed through `edit`,
/// for a test that puts another rule in its place. The witness pushes the
/// controller the account names next, and the script pushes the one it
/// names now, so it runs on `[next, controller]`.
///
/// A next controller that reads as false, zero, closes the account: it is
/// spent with its controller for the last time and does not come back. So
/// the account never comes to name zero, and whatever the controller
/// approves, the account's value included, leaves.
pub fn account_edited(edit: impl Fn(AccountRule, Vec<u8>) -> Vec<u8>) -> Template {
    use AccountRule::*;
    let rule = |which: AccountRule, segment: &[u8]| edit(which, segment.to_vec());
    let mut head = Vec::new();
    // [next, controller] -> [next]
    head.extend(rule(ControllerRightAfter, &[OpTxInputIndex, Op1Add, OpInputCovenantId, OpEqualVerify]));
    // Zero closes; anything else is the controller named next.
    head.extend(rule(ZeroCloses, &[OpDup, OpIf]));
    head.extend(rule(NextIs32Bytes, &[OpSize, OpData1, 32, OpNumEqualVerify]));
    head.extend(rule(OneSuccessor, &[OpTxInputIndex, OpAuthOutputCount, Op1, OpNumEqualVerify]));
    // [next] -> [next, successor index]
    head.extend([OpTxInputIndex, Op0, OpAuthOutputIdx]);
    head.extend(rule(ValueIsKept, &[OpDup, OpTxOutputAmount, OpTxInputIndex, OpTxInputAmount, OpNumEqualVerify]));
    // The successor's script is the push of `next` followed by this
    // script's own tail, which ends the signature script that spends it.
    // The tail's length is part of the tail, so it is found by trying.
    let successor = |tail: u8| -> Vec<u8> {
        rule(
            SuccessorScript,
            &[
                // [next, index] -> [index, 0x20 || next]
                OpSwap,
                OpData1,
                32,
                OpSwap,
                OpCat,
                // the last `tail` bytes of this input's signature script
                OpTxInputIndex,
                OpDup,
                OpTxInputScriptSigLen,
                OpDup,
                OpData1,
                0x80 | tail,
                OpAdd,
                OpSwap,
                OpTxInputScriptSigSubstr,
                // [index, script] -> [index, its P2SH script]: version 0
                // (00 00), then OpBlake2b (aa), a 32-byte push (20), the
                // hash, OpEqual (87)
                OpCat,
                OpBlake2b,
                OpData4,
                0x00,
                0x00,
                0xaa,
                0x20,
                OpSwap,
                OpCat,
                OpData1,
                0x87,
                OpCat,
                // the successor holds it
                OpSwap,
                OpTxOutputSpk,
                OpEqual,
            ],
        )
    };
    // [zero] -> [whether the account authorizes no output]
    let mut closed = vec![OpElse];
    closed.extend(rule(ClosedForGood, &[OpDrop, OpTxInputIndex, OpAuthOutputCount, OpNot]));
    closed.push(OpEndIf);
    let mut tail = 0u8;
    loop {
        let after = [&head[..], &successor(tail)[..], &closed[..]].concat();
        if after.len() == tail as usize {
            return Template { before: vec![OpData32], after };
        }
        assert!(after.len() < 0x80, "the account's tail fits a one-byte offset");
        tail = after.len() as u8;
    }
}

/// The address script without `rule`, for a test that shows what the rule
/// stops. It runs on an empty stack: its witness is the script alone.
pub fn address_without(rule: Option<AddressRule>) -> Template {
    use AddressRule::*;
    let mut before = Vec::new();
    if rule != Some(AuthorizesNothing) {
        before.extend([OpTxInputIndex, OpAuthOutputCount, OpNot, OpVerify]);
    }
    before.push(OpData32);
    // [account ID] -> [inputs carrying it], true when there is one
    let after = if rule == Some(AccountIsSpent) { vec![OpDrop, Op1] } else { vec![OpCovInputCount] };
    Template { before, after }
}
