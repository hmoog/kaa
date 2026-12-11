//! The account: one output that names its controller.

use std::ops::Range;

use kaa_script::{Asm, Assembled};
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    opcodes::codes::{Op0, OpAuthOutputIdx, OpData32, OpFalse, OpTxInputIndex},
    pay_to_script_hash_script, pay_to_script_hash_signature_script,
};

use crate::AccountRule::{self, *};

/// An account: its script, which pushes the covenant ID of the controller
/// it names, then runs its rules ([`AccountRule`]), laid out with one branch
/// on the next controller:
///
/// ```text
/// (the controller's slot)     [next]               -> [next, controller]
/// ControllerRightAfter        [next, controller]   -> [next]
/// if NextIsNonzero            [next]               -> [next], or [] for zero, to `else`
///     NextIs32Bytes           [next]               -> [next]
///     OneSuccessor            [next]               -> [next]
///     (find the successor)    [next]               -> [next, i]
///     ValueIsKept             [next, i]            -> [next, i]
///     SuccessorNamesNext      [next, i]            -> [true or false]
/// else
///     NoSuccessor             []                   -> [true or false]
/// ```
///
/// The witness pushes `next`, the controller the account names next. A next
/// controller of zero closes the account: it is spent with its controller
/// for the last time and does not come back. So the account never comes to
/// name zero, and whatever the controller approves, the account's value
/// included, leaves.
///
/// An account is a covenant ID, carried by one output that holds the hash
/// of this script ([`Account::script_public_key`]). The ID is not part of
/// it. Consensus derives the ID from the account's opening, which commits
/// to the script, so the script exists before the ID does. The account's
/// address is what takes the ID ([`crate::Address`]).
///
/// The account is its script and nothing else: its controller is read from
/// the script's slot ([`Account::CONTROLLER`]) and written there.
/// [`Account::new`] gives the standard account naming a controller, and
/// [`Account::default`] the standard one naming zero, which no account
/// comes to hold. The bytes are open: a test puts other code in place of a
/// rule ([`AccountRule::block`]), or names zero, to show what the script
/// stops.
///
/// The crate writes the scripts and guards nothing: it takes any covenant
/// ID, as the script does. The wallet layer, kaa-devkit-argent, refuses an
/// account that names zero, which follows any ordinary coin as its
/// controller, or names itself.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Account {
    /// The account's script. Its output holds the P2SH hash of these bytes,
    /// and a spend reveals them.
    pub redeem_script: [u8; Account::LEN],
}

impl Default for Account {
    /// The standard account naming zero.
    fn default() -> Self {
        Account { redeem_script: Account::STANDARD.bytes }
    }
}

impl Account {
    /// The length of the account's script.
    pub const LEN: usize = 88;

    /// Where the controller stands in the script: the 32 bytes that its
    /// first push, `OpData32`, pushes.
    pub const CONTROLLER: Range<usize> = 1..33;

    /// The script of every standard account, naming zero, and where each
    /// rule stands in it.
    pub const STANDARD: Assembled<{ Account::LEN }, { AccountRule::COUNT }> = Asm::assemble(&[
        // The controller's slot.
        Asm::Push(&[0; 32]),
        ControllerRightAfter.asm(),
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
        Account::default().with_controller(controller)
    }

    /// The covenant ID of the controller the account names.
    pub fn controller(&self) -> Hash {
        Hash::from_slice(&self.redeem_script[Account::CONTROLLER])
    }

    /// The same account naming `controller`: the same code, with
    /// `controller` in the slot.
    pub fn with_controller(mut self, controller: Hash) -> Self {
        self.redeem_script[Account::CONTROLLER].copy_from_slice(&controller.as_bytes());
        self
    }

    /// What the account's output holds: the P2SH script public key, the
    /// hash of [`Account::redeem_script`].
    pub fn script_public_key(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(&self.redeem_script)
    }

    /// The signature script that spends the account and recreates it as it
    /// is: its successor names the same controller. The account of every
    /// payment that keeps its controller.
    ///
    /// The signature script holds no signature and no secret: the account
    /// only looks for the output it names, right after it among the inputs.
    /// So do those of [`Account::update_controller`] and [`Account::close`].
    pub fn recreate(&self) -> Vec<u8> {
        self.signature_script(Some(self.controller()))
    }

    /// Names `controller` from now on, its code unchanged, and gives the
    /// signature script that spends the account as it was and recreates it
    /// as it is now: its successor.
    ///
    /// The chain changes only when the transaction confirms, and it may
    /// not. So a wallet updates a copy (`Account` is `Copy`) and keeps the
    /// account it holds until then.
    ///
    /// The script takes any covenant ID, and so does this. Zero closes the
    /// account: the script reads 32 zero bytes as false, as it reads the
    /// empty push of [`Account::close`], which is 32 bytes shorter. The
    /// account's own ID freezes it for good. `AccountCoin::next_account` of
    /// kaa-devkit-argent refuses both.
    pub fn update_controller(&mut self, controller: Hash) -> Vec<u8> {
        let signature_script = self.signature_script(Some(controller));
        *self = self.with_controller(controller);
        signature_script
    }

    /// The signature script that spends the account for the last time: it
    /// names no controller next, and the account closes. It does not come
    /// back, and its value goes wherever its controller approves.
    ///
    /// It takes the account, as nothing comes after it. `Account` is
    /// `Copy`, so a wallet keeps its own copy until the transaction
    /// confirms.
    pub fn close(self) -> Vec<u8> {
        self.signature_script(None)
    }

    /// The signature script that spends the account naming `next` as its
    /// next controller, `None` to close it. The witness is the one push the
    /// script reads: the 32 bytes of the controller, or an empty push, which
    /// reads as false and takes the branch that closes. Then the script
    /// itself, as P2SH asks.
    fn signature_script(&self, next: Option<Hash>) -> Vec<u8> {
        let witness = match next {
            Some(controller) => [&[OpData32][..], &controller.as_bytes()].concat(),
            None => vec![OpFalse],
        };
        pay_to_script_hash_signature_script(self.redeem_script.to_vec(), witness).expect("the account's script fits one push")
    }
}

const _: () = {
    assert!(Account::STANDARD.bytes[0] == OpData32, "the script opens with the push of the controller");
    let code = Account::LEN - Account::CONTROLLER.end;
    assert!(code < 0x80, "the code after the slot fits the one byte that SuccessorNamesNext holds its length in");
};
