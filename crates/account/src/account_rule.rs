//! The rules of the account's script, each with its code.

use std::{mem::offset_of, ops::Range};

use kaa_asm::Asm::{self, AsPush, Num, Ops, PayToScriptHash, SignatureScriptTail};
use kaspa_txscript::opcodes::codes::*;

use crate::Account;

/// A rule of the account's script: one block of [`Account::CODE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRule {
    /// The input right after the account carries the covenant ID of the controller it names.
    ControllerFollowsAccount,
    /// A next controller that reads as false, such as zero, goes to the branch that closes.
    NextIsNonzero,
    /// The next controller is 32 bytes, the size of a covenant ID.
    NextIs32Bytes,
    /// The account's input authorizes exactly one output: its successor.
    OneSuccessor,
    /// The successor keeps the account's value.
    ValueIsKept,
    /// The successor holds the account's script naming `next`.
    SuccessorNamesNext,
    /// In the branch for zero, the account's input authorizes no output.
    NoSuccessor,
}

impl AccountRule {
    /// The number of rules.
    pub(crate) const COUNT: usize = AccountRule::NoSuccessor as usize + 1;

    /// The rule's code in [`Account::CODE`].
    pub const fn code(self) -> &'static [u8] {
        let block = self.block();
        const { &Account::CODE.bytes }.split_at(block.end).0.split_at(block.start).1
    }

    /// Where the rule's code stands in the account's code ([`Account::code`]).
    pub const fn block(self) -> Range<usize> {
        Account::CODE.block(self as usize)
    }

    /// The rule's code as a block labeled with the rule.
    pub(crate) const fn asm(self) -> Asm {
        Asm::Block { label: self as usize, body: self.body() }
    }

    /// The rule's code, unassembled.
    #[rustfmt::skip]
    const fn body(self) -> &'static [Asm] {
        match self {
            AccountRule::ControllerFollowsAccount => &[Ops(&[OpTxInputIndex, Op1Add, OpInputCovenantId, OpEqualVerify])],
            // Copies `next` when it reads as true, so the branch keeps it.
            AccountRule::NextIsNonzero => &[Ops(&[OpIfDup])],
            AccountRule::NextIs32Bytes => &[Ops(&[OpSize]), Num(32), Ops(&[OpNumEqualVerify])],
            AccountRule::OneSuccessor => &[Ops(&[OpTxInputIndex, OpAuthOutputCount, Op1, OpNumEqualVerify])],
            AccountRule::ValueIsKept => &[Ops(&[OpDup, OpTxOutputAmount, OpTxInputIndex, OpTxInputAmount, OpNumEqualVerify])],
            AccountRule::SuccessorNamesNext => const {
                let code = size_of::<Account>() - offset_of!(Account, code);
                &[
                    // [next, i] -> [i, slot]: the push of `next`, 32 bytes by NextIs32Bytes.
                    Ops(&[OpSwap]), AsPush,
                    // [i, slot] -> [i, script]: the slot, then this input's own code.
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
