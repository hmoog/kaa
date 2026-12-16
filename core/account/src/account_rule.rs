//! The rules of the account's script, each with its code.

use core::{mem::offset_of, ops::Range};

use kaa_core_txscript::{
    Asm::{self, AsPush, Num, Ops, PayToScriptHash, SignatureScriptTail},
    opcodes::*,
};

use crate::Account;

/// A rule of the account's script: one block of [`Account::CODE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRule {
    /// An input carries the covenant ID of the controller the account names, and its signature
    /// script starts with the account's request ([`crate::Request`]): the account's input index,
    /// and whether the account names the same controller next.
    ControllerCarriesRequest,
    /// A next controller that reads as true is named. Anything else goes to the branch that closes.
    NextIsNonzero,
    /// The next controller is 32 bytes, the size of a covenant ID.
    NextIs32Bytes,
    /// The account's input authorizes exactly one output: its successor.
    OneSuccessor,
    /// The successor keeps the account's value.
    ValueIsKept,
    /// The successor holds the account's script naming `next`.
    SuccessorNamesNext,
    /// In the branch that closes, the witness pushed nothing for the next controller, and the
    /// account's input authorizes no output.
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

    /// The rule's code, unassembled. Above each part is its effect on the stack, bottom first,
    /// where `i` is the index of the output the account's input authorizes.
    #[rustfmt::skip]
    const fn body(self) -> &'static [Asm] {
        match self {
            // [next, controller] -> [next]
            AccountRule::ControllerCarriesRequest => &[
                // [next, controller] -> [next, controller, spent]: `next` is `controller`.
                Ops(&[Op2Dup, OpEqual]),
                // [next, controller, spent] -> [next, controller, 2 * index + spent]
                Ops(&[OpTxInputIndex, OpDup, OpAdd, OpAdd]),
                // [next, controller, number] -> [next, controller, request]: the opcode that pushes
                // two bytes, which is the byte 2, then the number in two bytes.
                Ops(&[Op2, OpTuck, OpNum2Bin, OpCat]),
                // [next, controller, request] -> [next, request, j]: the first input of the
                // controller's covenant ID. Without one the script fails here.
                Ops(&[OpSwap, Op0, OpCovInputIdx]),
                // [next, request, j] -> [next]: the signature script of input `j` starts with it.
                Ops(&[Op0, Op3, OpTxInputScriptSigSubstr, OpEqualVerify]),
            ],
            // [next] -> [next, next]: the copy picks the branch.
            AccountRule::NextIsNonzero => &[Ops(&[OpDup])],
            // [next] -> [next]
            AccountRule::NextIs32Bytes => &[Ops(&[OpSize]), Num(32), Ops(&[OpNumEqualVerify])],
            // [next] -> [next]
            AccountRule::OneSuccessor => &[Ops(&[OpTxInputIndex, OpAuthOutputCount, Op1, OpNumEqualVerify])],
            // [next, i] -> [next, i]
            AccountRule::ValueIsKept => &[Ops(&[OpDup, OpTxOutputAmount, OpTxInputIndex, OpTxInputAmount, OpNumEqualVerify])],
            // [next, i] -> [true or false]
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
            // [next] -> [true or false]: the count of authorized outputs is zero, which the engine
            // writes as no bytes, and `next` is those same no bytes. A zero of any other length
            // fails here, so no witness that spends an account starts with a push of two bytes.
            AccountRule::NoSuccessor => &[Ops(&[OpTxInputIndex, OpAuthOutputCount, OpEqual])],
        }
    }
}
