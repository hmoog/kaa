//! The account: one output that names its controller.

use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    opcodes::codes::{OpData32, OpFalse},
    pay_to_script_hash_script, pay_to_script_hash_signature_script,
};

use crate::AccountCode;

/// An account: the controller it names, and its code.
///
/// An account is a covenant ID, carried by one output that holds the
/// account's script ([`Account::redeem_script`]): a push of the
/// controller's covenant ID, then the code. The ID is not part of it.
/// Consensus derives the ID from the account's opening, which commits to
/// the script, so the script exists before the ID does. The account's
/// address is what takes the ID ([`crate::Address`]).
///
/// [`Account::new`] gives the standard account naming a controller, and
/// [`Account::default`] the standard one naming zero, which no account
/// comes to hold. The fields are open: a test puts other code in place of
/// a rule, or names zero, to show what the account's script stops.
///
/// The crate writes the scripts and guards nothing: it takes any covenant
/// ID, as the script does. The wallet layer, kaa-devkit-argent, refuses an
/// account that names zero, which follows any ordinary coin as its
/// controller, or names itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Account {
    /// The covenant ID of the controller it names.
    pub controller: Hash,
    /// Its code: the bytes of [`AccountCode::STANDARD`] in a standard
    /// account.
    pub code: AccountCode,
}

impl Account {
    /// The standard account naming `controller`.
    pub fn new(controller: Hash) -> Self {
        Account { controller, code: AccountCode::default() }
    }

    /// The account's script: `OpData32`, the controller, and the code. The
    /// hash in [`Account::script_public_key`] covers these bytes.
    pub fn redeem_script(&self) -> Vec<u8> {
        [&[OpData32][..], &self.controller.as_bytes(), &self.code.0].concat()
    }

    /// What the account's output holds: the P2SH script public key, the
    /// hash of [`Account::redeem_script`].
    pub fn script_public_key(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(&self.redeem_script())
    }

    /// The signature script that spends the account and recreates it as it
    /// is: its successor names the same controller. The account of every
    /// payment that keeps its controller.
    ///
    /// The signature script holds no signature and no secret: the account
    /// only looks for the output it names, right after it among the inputs.
    /// So do those of [`Account::update_controller`] and [`Account::close`].
    pub fn recreate(&self) -> Vec<u8> {
        self.signature_script(Some(self.controller))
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
        self.controller = controller;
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
        pay_to_script_hash_signature_script(self.redeem_script(), witness).expect("the account's script fits one push")
    }
}
