//! The account: one output that names its controller and is spent only beside it.
//!
//! Its ID is the output's covenant ID, which consensus derives from the opening, so the script does
//! not hold it: the address does ([`crate::Address`]). Each spend's witness pushes the controller
//! the account names next, and zero closes the account.

use std::mem::offset_of;

use kaa_asm::{
    Asm::{self, If, Ops},
    Assembled,
};
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    opcodes::codes::{Op0, OpAuthOutputIdx, OpData32, OpFalse, OpTxInputIndex},
    pay_to_script_hash_script, pay_to_script_hash_signature_script,
};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::AccountRule::{self, *};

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
    ///
    /// Beside each part is its effect on the stack, bottom first. `i` is the index of the output
    /// the account's input authorizes.
    #[rustfmt::skip]
    pub const CODE: Assembled<
        { size_of::<Account>() - offset_of!(Account, code) },
        { AccountRule::COUNT },
    > = Asm::assemble(&[
        ControllerFollowsAccount.asm(),                       // [next, controller] -> [next]
        If {
            condition: &[NextIsNonzero.asm()],                // [next] -> [next], or [] for zero
            then: &[
                NextIs32Bytes.asm(),                          // [next] -> [next]
                OneSuccessor.asm(),                           // [next] -> [next]
                Ops(&[OpTxInputIndex, Op0, OpAuthOutputIdx]), // [next] -> [next, i]
                ValueIsKept.asm(),                            // [next, i] -> [next, i]
                SuccessorNamesNext.asm(),                     // [next, i] -> [true or false]
            ],
            otherwise: &[NoSuccessor.asm()],                  // [] -> [true or false]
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

    /// Sets the controller to `controller` and returns the signature script that names it next.
    pub fn update_controller(&mut self, controller: Hash) -> Vec<u8> {
        // The spend reveals the account as it was, so its script is built before the change.
        let signature_script = self.signature_script(Some(controller));
        self.controller = controller;
        signature_script
    }

    /// The signature script that spends the account for the last time.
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
