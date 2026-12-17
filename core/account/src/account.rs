//! The account: one output that names its controller and is spent only beside it.
//!
//! Its ID is the output's covenant ID, which consensus derives from the opening, so the script does
//! not hold it: the address does ([`crate::Address`]). Each spend's witness pushes the controller
//! the account names next, and an empty push closes the account ([`AccountOperation`]). The
//! controller it names stands at any input and receives the reference to the account
//! ([`CallerRef`]).

use kaa_core_txscript::{
    Asm::{self, AuthorizedOutput, If},
    Assembled, RedeemScript, SignatureScript,
    opcodes::{OpData32, OpFalse},
    pay_to_script_hash_signature_script_len,
};
use kaspa_hashes::Hash;
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::{
    AccountOperation,
    AccountRule::{self, *},
    CallerRef,
};

/// An account's script, field by field. It is plain bytes without padding, so any bytes of its size
/// read as an account.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
pub struct Account {
    /// `OpData32`, which pushes the controller.
    pub push: u8,
    /// The covenant ID of the controller the account names.
    pub controller: Hash,
    /// The code of the rules: [`Account::CODE`] in a standard account.
    pub code: [u8; Account::CODE_LEN],
}

impl Account {
    /// The standard account naming `controller`.
    pub fn new(controller: Hash) -> Self {
        Account { controller, ..Account::default() }
    }

    /// What the account holds after `operation`, its code unchanged, or `None` if the operation
    /// closes it.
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

    /// The code of every standard account, and where each rule stands in it.
    pub const CODE: Assembled<{ Account::CODE_LEN }, { AccountRule::COUNT }> =
        Asm::assemble(Account::ASM);

    /// The length of [`Account::CODE`].
    pub const CODE_LEN: usize = Asm::len(Account::ASM);

    /// The code of every standard account, unassembled.
    const ASM: &[Asm] = &[
        ControllerReceivesCallerRef.asm(),
        If {
            condition: &[NextControllerIsNonZero.asm()],
            then: &[
                NextControllerIs32Bytes.asm(),
                OneSuccessor.asm(),
                AuthorizedOutput(0),
                SuccessorKeepsValue.asm(),
                SuccessorNamesNextController.asm(),
            ],
            otherwise: &[NoSuccessor.asm()],
        },
    ];
}

impl RedeemScript for Account {
    fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl Default for Account {
    /// The standard account naming zero.
    fn default() -> Self {
        Account { push: OpData32, controller: Hash::default(), code: Account::CODE.bytes }
    }
}
