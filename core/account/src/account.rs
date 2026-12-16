//! The account: one output that names its controller and is spent only beside it.
//!
//! Its ID is the output's covenant ID, which consensus derives from the opening, so the script does
//! not hold it: the address does ([`crate::Address`]). Each spend's witness pushes the controller
//! the account names next, and an empty push closes the account. The controller it names stands at
//! any input and carries the account's request ([`crate::Request`]).

use core::mem::offset_of;

use kaa_core_txscript::{
    Asm::{self, AuthorizedOutput, If},
    Assembled,
    opcodes::{OpData32, OpFalse},
    p2sh,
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
    pub code: [u8; 68],
}

impl Default for Account {
    /// The standard account naming zero.
    fn default() -> Self {
        Account { push: OpData32, controller: Hash::default(), code: Account::CODE.bytes }
    }
}

impl Account {
    /// The code of every standard account, and where each rule stands in it.
    pub const CODE: Assembled<
        { size_of::<Account>() - offset_of!(Account, code) },
        { AccountRule::COUNT },
    > = Asm::assemble(&[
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
    ]);

    /// The length of [`Account::pay_to_script_hash`]: `OpBlake2b`, the push of the script's hash,
    /// `OpEqual`.
    pub const PAY_TO_SCRIPT_HASH_LEN: usize = p2sh::SCRIPT_PUBLIC_KEY_LEN;

    /// The length of [`Account::recreate`] and [`Account::update_controller`]: the push of the next
    /// controller, then the push of the script.
    pub const NAMING_SIGNATURE_SCRIPT_LEN: usize =
        p2sh::signature_script_len(1 + size_of::<Hash>(), size_of::<Self>());

    /// The length of [`Account::close`]: an empty push, then the push of the script.
    pub const CLOSING_SIGNATURE_SCRIPT_LEN: usize =
        p2sh::signature_script_len(1, size_of::<Self>());

    /// The standard account naming `controller`.
    pub fn new(controller: Hash) -> Self {
        Account { controller, ..Account::default() }
    }

    /// The account's script: its bytes.
    pub fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }

    /// The script public key of the account's output, of version 0: the P2SH of
    /// [`Account::redeem_script`].
    pub fn pay_to_script_hash(&self) -> [u8; Self::PAY_TO_SCRIPT_HASH_LEN] {
        p2sh::script_public_key(self.redeem_script())
    }

    /// The signature script that spends the account and names the same controller next.
    pub fn recreate(&self) -> [u8; Self::NAMING_SIGNATURE_SCRIPT_LEN] {
        self.naming(self.controller)
    }

    /// Sets the controller to `controller` and returns the signature script that names it next.
    pub fn update_controller(
        &mut self,
        controller: Hash,
    ) -> [u8; Self::NAMING_SIGNATURE_SCRIPT_LEN] {
        // The spend reveals the account as it was, so its script is built before the change.
        let signature_script = self.naming(controller);
        self.controller = controller;
        signature_script
    }

    /// The signature script that spends the account for the last time.
    pub fn close(&self) -> [u8; Self::CLOSING_SIGNATURE_SCRIPT_LEN] {
        // The witness: an empty push, the one form the account closes for.
        p2sh::signature_script(&[OpFalse], self.redeem_script())
    }

    /// What the account asks of its controller when it is spent at input `index` and names `next`
    /// afterwards: it is changed when `next` is another controller than it names. An account that
    /// closes is changed too: `next` is then anything but the controller it names, such as zero.
    /// `None` behind [`Request::LAST_CALLER`], where the account cannot be spent.
    pub fn request(&self, index: u16, next: Hash) -> Option<Request> {
        Request::new(index, next != self.controller)
    }

    /// The signature script that spends the account naming `next`.
    fn naming(&self, next: Hash) -> [u8; Self::NAMING_SIGNATURE_SCRIPT_LEN] {
        // The witness: the push of the next controller.
        let mut witness = [OpData32; 1 + size_of::<Hash>()];
        witness[1..].copy_from_slice(&next.as_bytes());
        p2sh::signature_script(&witness, self.redeem_script())
    }
}
