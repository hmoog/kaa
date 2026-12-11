//! The account's address: where its coins are paid.

use std::ops::Range;

use kaa_script::{Asm, Assembled};
use kaspa_addresses::Prefix;
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    extract_script_pub_key_address, opcodes::codes::OpData32, pay_to_script_hash_script, pay_to_script_hash_signature_script,
};

use crate::AddressRule::{self, *};

/// The address of an account: its script, which pushes the account ID, then
/// runs its one rule ([`AddressRule`]):
///
/// ```text
/// (the account ID's slot)   []                   -> [account ID]
/// AccountIsSpent            [account ID]         -> [inputs that carry it]
/// ```
///
/// A coin at the address is an ordinary unbound output with
/// [`Address::script_public_key`], and is spent only beside the account.
/// So an address is a function of an account ID and nothing else.
///
/// The address is its script and nothing else: its account ID is read
/// from the script's slot ([`Address::ACCOUNT_ID`]) and written there.
/// [`Address::new`] gives the standard address of an account ID, and
/// [`Address::default`] the standard one of zero, the address of no
/// account: zero is the covenant ID every ordinary coin reads as, so a coin
/// paid there is released by no spend. The bytes are open: a test puts
/// other code in place of the rule ([`AddressRule::block`]) to show what it
/// stops. The crate guards nothing: `Kit::address` of kaa-devkit-argent
/// refuses zero.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    /// The address script. A coin at the address holds the P2SH hash of
    /// these bytes, and a spend reveals them.
    pub redeem_script: [u8; Address::LEN],
}

impl Default for Address {
    /// The standard address of zero.
    fn default() -> Self {
        Address { redeem_script: Address::STANDARD.bytes }
    }
}

impl Address {
    /// The length of the address script.
    pub const LEN: usize = 34;

    /// Where the account ID stands in the script: the 32 bytes that its
    /// first push, `OpData32`, pushes.
    pub const ACCOUNT_ID: Range<usize> = 1..33;

    /// The script of every standard address, of zero, and where its rule
    /// stands in it.
    pub const STANDARD: Assembled<{ Address::LEN }, { AddressRule::COUNT }> = Asm::assemble(&[
        // The account ID's slot.
        Asm::Push(&[0; 32]),
        AccountIsSpent.asm(),
    ]);

    /// The standard address of `account_id`.
    pub fn new(account_id: Hash) -> Self {
        Address::default().with_account_id(account_id)
    }

    /// The account ID the address belongs to.
    pub fn account_id(&self) -> Hash {
        Hash::from_slice(&self.redeem_script[Address::ACCOUNT_ID])
    }

    /// The same address for `account_id`: the same code, with `account_id`
    /// in the slot.
    pub fn with_account_id(mut self, account_id: Hash) -> Self {
        self.redeem_script[Address::ACCOUNT_ID].copy_from_slice(&account_id.as_bytes());
        self
    }

    /// What a payment to the account pays to: the P2SH script public key,
    /// the hash of [`Address::redeem_script`].
    pub fn script_public_key(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(&self.redeem_script)
    }

    /// The signature script that spends a coin at the address: the push of
    /// the script, and nothing else. It holds no signature and no secret,
    /// as the script only looks for the account among the inputs.
    pub fn signature_script(&self) -> Vec<u8> {
        pay_to_script_hash_signature_script(self.redeem_script.to_vec(), vec![]).expect("the address script fits one push")
    }

    /// The address in Kaspa's form, on the network of `prefix`. It depends
    /// on the account ID alone, and it is a hash: the ID cannot be read
    /// back from it.
    pub fn p2sh(&self, prefix: Prefix) -> kaspa_addresses::Address {
        extract_script_pub_key_address(&self.script_public_key(), prefix).expect("a P2SH script has an address")
    }
}

const _: () = assert!(Address::STANDARD.bytes[0] == OpData32, "the script opens with the push of the account ID");
