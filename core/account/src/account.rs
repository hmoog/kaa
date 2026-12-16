//! The account: one output that names its controller and is spent only beside it.
//!
//! Its ID is the output's covenant ID, which consensus derives from the opening, so the script does
//! not hold it: the address does ([`crate::Address`]). Each spend's witness pushes the controller
//! the account names next, and an empty push closes the account. The controller it names stands at
//! any input and carries the account's request ([`Request`]).

use kaa_core_txscript::{
    Asm::{self, AuthorizedOutput, If},
    Assembled, RedeemScript,
    opcodes::{OpData32, OpFalse},
    pay_to_script_hash_signature_script_len,
};
use kaspa_hashes::Hash;
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::{
    AccountRule::{self, *},
    Request,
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

    /// The signature script that spends the account naming `next` afterwards.
    pub fn signature_script(&self, next: Hash) -> [u8; Self::SIGNATURE_SCRIPT_LEN] {
        // The witness: the push of the next controller.
        let mut witness = [OpData32; 1 + size_of::<Hash>()];
        witness[1..].copy_from_slice(&next.as_bytes());
        self.pay_to_script_hash_signature_script(&witness)
    }

    /// The signature script that spends the account for the last time.
    pub fn closing_signature_script(&self) -> [u8; Self::CLOSING_SIGNATURE_SCRIPT_LEN] {
        // The witness: an empty push, the one form the account closes for.
        self.pay_to_script_hash_signature_script(&[OpFalse])
    }

    /// The request of the account spent at input `index` naming `next` afterwards, or `None` behind
    /// [`Request::LAST_CALLER`]. The account is changed if `next` is not the controller it names.
    pub fn request(&self, index: u16, next: Hash) -> Option<Request> {
        Request::new(index, next != self.controller)
    }

    /// The length of [`Account::signature_script`]: the push of the next controller, then the push
    /// of the script.
    pub const SIGNATURE_SCRIPT_LEN: usize =
        pay_to_script_hash_signature_script_len(1 + size_of::<Hash>(), size_of::<Self>());

    /// The length of [`Account::closing_signature_script`]: an empty push, then the push of the
    /// script.
    pub const CLOSING_SIGNATURE_SCRIPT_LEN: usize =
        pay_to_script_hash_signature_script_len(1, size_of::<Self>());

    /// The code of every standard account, and where each rule stands in it.
    pub const CODE: Assembled<{ Account::CODE_LEN }, { AccountRule::COUNT }> =
        Asm::assemble(Account::ASM);

    /// The length of [`Account::CODE`].
    pub const CODE_LEN: usize = Asm::len(Account::ASM);

    /// The code of every standard account, unassembled.
    const ASM: &[Asm] = &[
        ControllerCarriesRequest.asm(),
        If {
            condition: &[NextIsNonzero.asm()],
            then: &[
                NextIs32Bytes.asm(),
                OneSuccessor.asm(),
                AuthorizedOutput(0),
                ValueIsKept.asm(),
                SuccessorNamesNext.asm(),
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
