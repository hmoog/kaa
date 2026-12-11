//! The account: one output that names its controller.
//!
//! An account is a covenant ID, carried by one output that holds the hash of
//! the account's script ([`Account::script_public_key`]). The ID is not part
//! of the script: consensus derives it from the account's opening, which
//! commits to the script, so the script exists before the ID does. The
//! account's address is what takes the ID ([`crate::Address`]).
//!
//! The witness of each spend pushes `next`, the controller the account names
//! next, and the script runs its rules ([`AccountRule`]) with one branch on
//! it:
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
//! A next controller of zero closes the account: it is spent with its
//! controller for the last time and does not come back. So the account never
//! comes to name zero, and whatever the controller approves, the account's
//! value included, leaves.
//!
//! A signature script of the account holds no signature and no secret: the
//! account only looks for its controller, right after it among the inputs.
//! The chain changes only when the transaction confirms, and it may not. So a
//! wallet updates or closes a copy of the account (`Account` is `Copy`) and
//! keeps the one it holds until then.
//!
//! The crate writes the scripts and guards nothing: it takes any covenant ID,
//! as the script does. The wallet layer, kaa-devkit-argent, refuses an
//! account that names zero, which follows any ordinary coin as its
//! controller, or names itself.

use std::mem::offset_of;

use kaa_script::{Asm, Assembled};
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    opcodes::codes::{Op0, OpAuthOutputIdx, OpData32, OpFalse, OpTxInputIndex},
    pay_to_script_hash_script, pay_to_script_hash_signature_script,
};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::AccountRule::{self, *};

/// An account, which is its script and nothing else, field by field: the
/// push of the controller, the controller, and the code of the rules, which
/// is all that is assembled ([`Account::CODE`]).
///
/// It is plain bytes, of the script's size, with an alignment of one and no
/// padding on every target, as zerocopy's derives check. So bytes are read
/// as an account in place, at any offset: `FromBytes::ref_from_suffix` reads
/// the account at the end of its signature script. [`Account::redeem_script`]
/// is the account's own bytes.
///
/// [`Account::new`] gives the standard account naming a controller, and
/// [`Account::default`] the standard one naming zero, which no account comes
/// to hold. Every field is public, so an account need not be standard: it
/// may name zero, or hold other code in a rule's block ([`AccountRule::block`]).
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
                // [next] -> [next, i]: the index among the outputs of the one
                // the account's input authorizes, which the two rules after
                // it read.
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

    /// The account's script: its bytes. Its output holds the P2SH hash of them, and a spend reveals
    /// them.
    pub fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }

    /// What the account's output holds: the P2SH script public key, the hash of
    /// [`Account::redeem_script`].
    pub fn script_public_key(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(self.redeem_script())
    }

    /// The signature script that spends the account and recreates it naming the same controller.
    pub fn recreate(&self) -> Vec<u8> {
        self.signature_script(Some(self.controller))
    }

    /// Names `controller` from now on, its code unchanged, and returns the signature script that
    /// spends the account as it was and recreates it naming `controller`, or closes it for zero, as
    /// [`Account::close`] does. Naming the account's own ID freezes it for good.
    pub fn update_controller(&mut self, controller: Hash) -> Vec<u8> {
        let signature_script = self.signature_script(Some(controller));
        self.controller = controller;
        signature_script
    }

    /// The signature script that spends the account for the last time: it
    /// names no controller next, so the account does not come back, and its
    /// value goes wherever its controller approves.
    pub fn close(&self) -> Vec<u8> {
        self.signature_script(None)
    }

    /// The signature script that spends the account naming `next` as its next controller, or
    /// closing it for `None`.
    fn signature_script(&self, next: Option<Hash>) -> Vec<u8> {
        // The witness, the one push the script reads: the next controller's
        // 32 bytes, or an empty push, which reads as false and closes.
        let witness = match next {
            Some(controller) => [&[OpData32][..], &controller.as_bytes()].concat(),
            None => vec![OpFalse],
        };

        // Then the script itself, as P2SH asks.
        pay_to_script_hash_signature_script(self.redeem_script().to_vec(), witness)
            .expect("the account's script fits one push")
    }
}
