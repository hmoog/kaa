//! The account: one output that names its controller and is spent only beside it.
//!
//! Its ID is the output's covenant ID, which consensus derives from the opening, so the script does
//! not hold it: the address does ([`crate::Address`]). Each spend's witness pushes the controller
//! the account names next, and an empty push closes the account ([`AccountOperation`]). The
//! controller it names stands at any input and receives the reference to the account
//! ([`CallerRef`]).

use kaa_core_txscript::{
    Asm::{self, If, Num, Ops, OwnCode, PayToScriptHash},
    RedeemScript, SignatureScript,
    opcodes::*,
    pay_to_script_hash_signature_script_len,
};
use kaspa_hashes::Hash;
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::{AccountOperation, CallerRef};

/// An account's script, field by field: the push of the controller it names, then the code. It is
/// plain bytes without padding, so any bytes of its size read as an account, and only those that
/// equal [`Account::new`] of their controller are one.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
pub struct Account {
    /// `OpData32`, which pushes the controller.
    push: u8,
    /// The covenant ID of the controller the account names.
    pub controller: Hash,
    /// The code: [`Account::CODE`] in every account this crate makes.
    code: [u8; Account::CODE_LEN],
}

impl Account {
    /// The account naming `controller`.
    pub fn new(controller: Hash) -> Self {
        Account { controller, ..Account::default() }
    }

    /// What the account holds after `operation`, or `None` if the operation closes it.
    pub fn next_account(&self, operation: AccountOperation) -> Option<Account> {
        match operation {
            AccountOperation::Keep => Some(*self),
            AccountOperation::ChangeController(controller) => Some(Account { controller, ..*self }),
            AccountOperation::Close => None,
        }
    }

    /// The signature script that spends the account for `operation`.
    pub fn signature_script(
        &self,
        operation: AccountOperation,
    ) -> SignatureScript<{ Self::SIGNATURE_SCRIPT_LEN }> {
        match self.next_account(operation) {
            // The witness: the push of the next controller.
            Some(next) => {
                let mut witness = [OpData32; 1 + size_of::<Hash>()];
                witness[1..].copy_from_slice(&next.controller.as_bytes());
                let script: [u8; Self::SIGNATURE_SCRIPT_LEN] =
                    self.pay_to_script_hash_signature_script(&witness);
                SignatureScript::new(&script)
            }
            // The witness: an empty push, the one form the account closes for.
            None => {
                let script: [u8; Self::CLOSING_SIGNATURE_SCRIPT_LEN] =
                    self.pay_to_script_hash_signature_script(&[OpFalse]);
                SignatureScript::new(&script)
            }
        }
    }

    /// The reference to the account as the caller spent at input `index` for `operation`, or `None`
    /// behind [`CallerRef::LAST_INDEX`]. The account is changed unless it holds afterwards what it
    /// holds.
    pub fn caller_ref(&self, index: u16, operation: AccountOperation) -> Option<CallerRef> {
        CallerRef::new(index, self.next_account(operation) != Some(*self))
    }

    /// The length of [`Account::signature_script`] for an operation that does not close the
    /// account: the push of the next controller, then the push of the script.
    pub const SIGNATURE_SCRIPT_LEN: usize =
        pay_to_script_hash_signature_script_len(1 + size_of::<Hash>(), size_of::<Self>());

    /// The length of [`Account::signature_script`] for [`AccountOperation::Close`]: an empty push,
    /// then the push of the script.
    pub const CLOSING_SIGNATURE_SCRIPT_LEN: usize =
        pay_to_script_hash_signature_script_len(1, size_of::<Self>());

    /// The code of every account: what follows the push of the controller in its script.
    pub const CODE: [u8; Account::CODE_LEN] = Asm::assemble(Account::ASM);

    /// The length of [`Account::CODE`].
    pub const CODE_LEN: usize = Asm::len(Account::ASM);

    /// [`Account::CODE`], unassembled. Above each part is its effect on the stack, bottom first:
    /// `next` is the controller the witness names next, `controller` the one the account names, and
    /// `i` the index of the output the account's input authorizes.
    #[rustfmt::skip]
    const ASM: &[Asm] = &[
        // An input carries the covenant ID of the controller the account names, and its signature
        // script starts with the reference to the account.
        //
        // [next, controller] -> [next, controller, spent]: `next` is `controller`.
        Ops(&[Op2Dup, OpEqual]),
        // [next, controller, spent] -> [next, controller, 2 * index + spent]
        Ops(&[OpTxInputIndex, OpDup, OpAdd, OpAdd]),
        // [next, controller, number] -> [next, controller, caller_ref]: the opcode that pushes two
        // bytes, which is the byte 2, then the number in two bytes.
        Ops(&[Op2, OpTuck, OpNum2Bin, OpCat]),
        // [next, controller, caller_ref] -> [next, caller_ref, j]: the first input of the
        // controller's covenant ID. Without one the script fails here.
        Ops(&[OpSwap, Op0, OpCovInputIdx]),
        // [next, caller_ref, j] -> [next]: input `j`'s signature script starts with it.
        Ops(&[Op0, Op3, OpTxInputScriptSigSubstr, OpEqualVerify]),

        // [next] -> [next, count]: how many outputs the account's input authorizes.
        Ops(&[OpTxInputIndex, OpAuthOutputCount]),

        // A next controller that reads as true is named. Anything else closes the account.
        If {
            // [next, count] -> [next, count, next]: the copy `OpIf` takes.
            condition: &[Ops(&[OpOver])],
            then: &[
                // [next, count] -> [next]: the account's input authorizes exactly one output, its
                // successor.
                Ops(&[Op1, OpNumEqualVerify]),
                // [next] -> [size, next]: the next controller is 32 bytes, the size of a covenant
                // ID.
                Ops(&[OpSize, OpTuck]), Num(32), Ops(&[OpNumEqualVerify]),

                // The successor holds the account's script naming `next`.
                //
                // [size, next] -> [slot]: the push of `next`. The size, one byte, is the opcode
                // that pushes 32 bytes.
                Ops(&[OpCat]),
                // [slot] -> [script]: the slot, then this input's own code.
                OwnCode, Ops(&[OpCat]),
                // [script] -> [P2SH script]
                PayToScriptHash,
                // [P2SH script] -> [P2SH script, i]: the first output the account's input
                // authorizes, which is the only one.
                Ops(&[OpTxInputIndex, Op0, OpAuthOutputIdx]),
                // [P2SH script, i] -> [P2SH script, successor's script]
                Ops(&[OpTxOutputSpk]),
            ],
        },
        // Named, [P2SH script, successor's script] -> [true or false]: the successor holds the
        // script.
        //
        // Closed, [next, count] -> [true or false]: `next` is the count byte for byte, and both are
        // empty. The witness pushed nothing, and the account's input authorizes no output.
        Ops(&[OpEqual]),
    ];
}

impl RedeemScript for Account {
    fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl Default for Account {
    /// The account naming zero.
    fn default() -> Self {
        Account { push: OpData32, controller: Hash::default(), code: Account::CODE }
    }
}
