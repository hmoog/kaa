//! The account: one output that names its controller and is spent only beside it.
//!
//! An account is a covenant ID, carried by one output that holds the hash of the account's script.
//! The ID is not in the script: consensus derives it from the account's opening, which commits to
//! the script. The address is what takes the ID ([`crate::Address`]).
//!
//! The witness of each spend pushes `next`, the controller the account names next, and the script
//! runs its rules ([`AccountRule`]) with one branch on it:
//!
//! ```text
//! (push the controller)       [next]               -> [next, controller]
//! ControllerFollowsAccount    [next, controller]   -> [next]
//! if NextIsNonzero            [next]               -> [next], or [] for zero, to `else`
//!     NextIs32Bytes           [next]               -> [next]
//!     OneSuccessor            [next]               -> [next]
//!     (find the successor)    [next]               -> [next, i]
//!     ValueIsKept             [next, i]            -> [next, i]
//!     SuccessorNamesNext      [next, i]            -> [true or false]
//! else
//!     NoSuccessor             []                   -> [true or false]
//! ```
//!
//! A `next` of zero closes the account: it is spent for the last time and does not come back.

use std::mem::offset_of;

use kaa_asm::{Asm, Assembled};
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    opcodes::codes::{Op0, OpAuthOutputIdx, OpData32, OpFalse, OpTxInputIndex},
    pay_to_script_hash_script, pay_to_script_hash_signature_script,
};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::AccountRule::{self, *};

/// An account's script, field by field: the push of the controller, the controller, and the code of
/// the rules.
///
/// It is plain bytes with an alignment of one and no padding, so any bytes of its size read as an
/// account in place. Its fields are open: an account may name zero or hold other code than
/// [`Account::CODE`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
pub struct Account {
    /// `OpData32`, which pushes the controller.
    pub push: u8,
    /// The covenant ID of the controller the account names.
    pub controller: Hash,
    /// The code of the rules: [`Account::CODE`] in a standard account.
    pub code: [u8; 55],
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
        ControllerFollowsAccount.asm(),
        Asm::If {
            condition: &[NextIsNonzero.asm()],
            then: &[
                NextIs32Bytes.asm(),
                OneSuccessor.asm(),
                // [next] -> [next, i]: the index of the output the account's input authorizes.
                Asm::Ops(&[OpTxInputIndex, Op0, OpAuthOutputIdx]),
                ValueIsKept.asm(),
                SuccessorNamesNext.asm(),
            ],
            otherwise: &[NoSuccessor.asm()],
        },
    ]);

    /// The standard account naming `controller`.
    pub fn new(controller: Hash) -> Self {
        Account { controller, ..Account::default() }
    }

    /// The account's script: its bytes.
    pub fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }

    /// The script public key of the account's output: the P2SH hash of [`Account::redeem_script`].
    pub fn script_public_key(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(self.redeem_script())
    }

    /// The signature script that spends the account and names the same controller next.
    pub fn recreate(&self) -> Vec<u8> {
        self.signature_script(Some(self.controller))
    }

    /// Names `controller` and returns the signature script that spends the account as it was and
    /// names `controller` next. Zero closes the account, and the account's own ID freezes it.
    pub fn update_controller(&mut self, controller: Hash) -> Vec<u8> {
        let signature_script = self.signature_script(Some(controller));
        self.controller = controller;
        signature_script
    }

    /// The signature script that spends the account for the last time: it names no controller next.
    pub fn close(&self) -> Vec<u8> {
        self.signature_script(None)
    }

    /// The signature script that spends the account naming `next`, or closing it for `None`.
    fn signature_script(&self, next: Option<Hash>) -> Vec<u8> {
        // The witness: the next controller, or an empty push, which reads as false.
        let witness = match next {
            Some(controller) => [&[OpData32][..], &controller.as_bytes()].concat(),
            None => vec![OpFalse],
        };

        // Then the script, as P2SH asks.
        pay_to_script_hash_signature_script(self.redeem_script().to_vec(), witness)
            .expect("the account's script fits one push")
    }
}
