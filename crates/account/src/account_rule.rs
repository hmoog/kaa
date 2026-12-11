//! The rules of the account's script, each with its code.

use kaspa_txscript::opcodes::codes::*;

use crate::AccountCode;

/// A rule of the account's script. Each is one run of code
/// ([`AccountRule::code`]) in the account's code ([`AccountCode`]), so that
/// a test can put other code in its place and show what the rule stops.
///
/// The account's witness pushes `next`, the controller it names next, and
/// its script pushes the controller it names now. Each rule says what it
/// does to the stack, written bottom first: `[next, i]` has `i` on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRule {
    /// `[next, controller] -> [next]`. The input right after the account
    /// carries the covenant ID of the controller it names.
    ControllerRightAfter,
    /// `[next] -> [next]`, and the branch to take. A next controller that
    /// reads as false, an empty push or 32 zero bytes, takes the branch
    /// after `OpElse` and closes the account. Any other goes on. Without
    /// this rule, zero is named like any other controller.
    ZeroCloses,
    /// `[next] -> [next]`. The next controller is 32 bytes: in the
    /// successor's script it is a 32-byte push, and a longer one would run
    /// into the code after it.
    NextIs32Bytes,
    /// `[next] -> [next]`. The account's input authorizes exactly one
    /// output: its successor.
    OneSuccessor,
    /// `[next, i] -> [next, i]`. The successor, output `i`, keeps the
    /// account's value.
    ValueIsKept,
    /// `[next, i] -> [true or false]`. The successor holds the account's
    /// script naming `next`: the rule builds that script, hashes it into a
    /// P2SH script, and compares.
    SuccessorScript,
    /// `[next] -> [true or false]`, in the branch for zero. Closed, the
    /// account authorizes no output: it does not come back.
    ClosedForGood,
}

impl AccountRule {
    /// The rule's code, as the account's code holds it.
    pub const fn code(self) -> &'static [u8] {
        match self {
            AccountRule::ControllerRightAfter => &[OpTxInputIndex, Op1Add, OpInputCovenantId, OpEqualVerify],
            AccountRule::ZeroCloses => &[OpDup, OpIf],
            AccountRule::NextIs32Bytes => &[OpSize, OpData1, 32, OpNumEqualVerify],
            AccountRule::OneSuccessor => &[OpTxInputIndex, OpAuthOutputCount, Op1, OpNumEqualVerify],
            AccountRule::ValueIsKept => &[OpDup, OpTxOutputAmount, OpTxInputIndex, OpTxInputAmount, OpNumEqualVerify],
            AccountRule::SuccessorScript => &AccountRule::SUCCESSOR_SCRIPT,
            AccountRule::ClosedForGood => &[OpDrop, OpTxInputIndex, OpAuthOutputCount, OpNot],
        }
    }

    /// The code of [`AccountRule::SuccessorScript`]. It holds the length of
    /// the account's code, which it reads back from the end of its own
    /// signature script.
    #[rustfmt::skip]
    const SUCCESSOR_SCRIPT: [u8; 29] = {
        let tail = AccountCode::LEN as u8;
        [
            // [next, i] -> [i, 0x20 || next]: the slot of the successor's
            // script, `OpData32` followed by the next controller.
            OpSwap, OpData1, 32, OpSwap, OpCat,
            // [i, 0x20 || next] -> [i, successor's script]: appends the
            // account's code, `tail` bytes from the end of its own signature
            // script. In P2SH the last push of a signature script is the
            // script it runs, whose hash the input's output holds, so those
            // bytes are this script's own and nobody else's. `0x80 | tail`
            // is `-tail` as a number of the script engine.
            OpTxInputIndex, OpDup, OpTxInputScriptSigLen, OpDup, OpData1, 0x80 | tail, OpAdd, OpSwap,
            OpTxInputScriptSigSubstr, OpCat,
            // [i, script] -> [i, its P2SH script]: the script public key of
            // an output that holds `script`, as `OpTxOutputSpk` gives it:
            // version 0 (`00 00`), `OpBlake2b` (`aa`), a 32-byte push
            // (`20`), the script's hash, `OpEqual` (`87`).
            OpBlake2b, OpData4, 0x00, 0x00, 0xaa, 0x20, OpSwap, OpCat, OpData1, 0x87, OpCat,
            // [i, P2SH script] -> [true or false]: the successor holds it.
            OpSwap, OpTxOutputSpk, OpEqual,
        ]
    };
}
