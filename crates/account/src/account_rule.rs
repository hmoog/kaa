//! The rules of the account's script, each with its code.

use std::{mem::offset_of, ops::Range};

use kaa_asm::Asm::{self, AsPush, Num, Ops, PayToScriptHash, SignatureScriptTail};
use kaspa_txscript::opcodes::codes::*;

use crate::Account;

/// A rule of the account's script. Each is one run of code ([`AccountRule::code`]) in the account's
/// script ([`Account`]), so that a test can put other code in its place and show what the rule
/// stops.
///
/// [`Account::CODE`] lays the rules out and shows what each does to the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRule {
    /// The input right after the account carries the covenant ID of the controller it names.
    ControllerFollowsAccount,
    /// `next` is copied when it reads as true, so the account's one branch, which takes the top
    /// item, keeps it to be named. One that reads as false goes to `else` and closes the account:
    /// an empty push, bytes that are all zero, or all zero but a last `0x80` (negative zero).
    /// Without this rule, every next controller goes on, zero too.
    NextIsNonzero,
    /// The next controller is 32 bytes. The successor's script pushes it with the opcode its length
    /// makes ([`AccountRule::SuccessorNamesNext`]), `OpData32` for 32 bytes. Another length names
    /// no controller and freezes the account, and some make an opcode that is no push: 97 bytes
    /// make `OpNop`, and the bytes run as code.
    NextIs32Bytes,
    /// The account's input authorizes exactly one output: its successor.
    OneSuccessor,
    /// The successor, output `i`, keeps the account's value.
    ValueIsKept,
    /// The successor holds the account's script naming `next`: the same code, with `next` in the
    /// slot. The rule builds that script, hashes it into a P2SH script, and compares.
    SuccessorNamesNext,
    /// In the branch for zero, the account's input authorizes no output: closed, the account does
    /// not come back.
    NoSuccessor,
}

impl AccountRule {
    /// The number of rules: the last one's label, plus one. The assembler refuses a count that does
    /// not match the labels in the code.
    pub(crate) const COUNT: usize = AccountRule::NoSuccessor as usize + 1;

    /// The rule's code, as the standard code holds it.
    pub const fn code(self) -> &'static [u8] {
        let block = self.block();
        const { &Account::CODE.bytes }.split_at(block.end).0.split_at(block.start).1
    }

    /// Where the rule's code stands in the account's code ([`Account::code`]).
    pub const fn block(self) -> Range<usize> {
        Account::CODE.block(self as usize)
    }

    /// The rule's code as a block of the account's script, labeled with the rule's place among the
    /// rules.
    pub(crate) const fn asm(self) -> Asm {
        Asm::Block { label: self as usize, body: self.body() }
    }

    /// The rule's code, written as what it does.
    #[rustfmt::skip]
    const fn body(self) -> &'static [Asm] {
        match self {
            AccountRule::ControllerFollowsAccount => &[Ops(&[OpTxInputIndex, Op1Add, OpInputCovenantId, OpEqualVerify])],
            AccountRule::NextIsNonzero => &[Ops(&[OpIfDup])],
            AccountRule::NextIs32Bytes => &[Ops(&[OpSize]), Num(32), Ops(&[OpNumEqualVerify])],
            AccountRule::OneSuccessor => &[Ops(&[OpTxInputIndex, OpAuthOutputCount, Op1, OpNumEqualVerify])],
            AccountRule::ValueIsKept => &[Ops(&[OpDup, OpTxOutputAmount, OpTxInputIndex, OpTxInputAmount, OpNumEqualVerify])],
            AccountRule::SuccessorNamesNext => const {
                let code = size_of::<Account>() - offset_of!(Account, code);
                &[
                    // [next, i] -> [i, slot]: the slot of the successor's script, the push of the
                    // next controller. NextIs32Bytes made sure of its size, 32 bytes, which
                    // `AsPush` takes.
                    Ops(&[OpSwap]), AsPush,
                    // [i, slot] -> [i, successor's script]: the slot, then the account's code, the
                    // end of its own signature script. That is the script the input runs, whose
                    // hash its output holds, so the code is the account's own.
                    SignatureScriptTail(code), Ops(&[OpCat]),
                    // [i, script] -> [i, P2SH script]
                    PayToScriptHash,
                    // [i, P2SH script] -> [true or false]: the successor holds it.
                    Ops(&[OpSwap, OpTxOutputSpk, OpEqual]),
                ]
            },
            AccountRule::NoSuccessor => &[Ops(&[OpTxInputIndex, OpAuthOutputCount, OpNot])],
        }
    }
}
