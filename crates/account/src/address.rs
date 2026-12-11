//! The account's address: where its coins are paid.

use std::mem::offset_of;

use kaa_script::{Asm, Assembled};
use kaspa_addresses::Prefix;
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    extract_script_pub_key_address, opcodes::codes::OpData32, pay_to_script_hash_script,
    pay_to_script_hash_signature_script,
};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::AddressRule::{self, *};

/// The address of an account: its script, which pushes the account ID, then
/// runs its one rule ([`AddressRule`]):
///
/// ```text
/// (push the account ID)     []                   -> [account ID]
/// AccountIsSpent            [account ID]         -> [inputs that carry it]
/// ```
///
/// A coin at the address is an ordinary unbound output with
/// [`Address::script_public_key`], and is spent only beside the account.
/// So an address is a function of an account ID and nothing else.
///
/// As an account is, the address is its script field by field, plain bytes
/// without padding, read in place with zerocopy's traits.
/// [`Address::new`] gives the standard address of an account ID, and
/// [`Address::default`] the standard one of zero, the address of no
/// account: zero is the covenant ID every ordinary coin reads as, so a coin
/// paid there is released by no spend. The bytes are open: a test puts
/// other code in place of the rule ([`AddressRule::block`]) to show what it
/// stops. The crate guards nothing: `Kit::address` of kaa-devkit-argent
/// refuses zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
pub struct Address {
    /// `OpData32`, which pushes the account ID.
    pub push: u8,
    /// The account ID the address belongs to.
    pub account_id: Hash,
    /// The code of the rule ([`Address::CODE`] in a standard address).
    pub code: [u8; 1],
}

impl Default for Address {
    /// The standard address of zero.
    fn default() -> Self {
        Address { push: OpData32, account_id: Hash::default(), code: Address::CODE.bytes }
    }
}

impl Address {
    /// The code of every standard address, and where its rule stands in it.
    pub const CODE: Assembled<
        { size_of::<Address>() - offset_of!(Address, code) },
        { AddressRule::COUNT },
    > = Asm::assemble(&[AccountIsSpent.asm()]);

    /// The standard address of `account_id`.
    pub fn new(account_id: Hash) -> Self {
        Address { account_id, ..Address::default() }
    }

    /// The address script: its bytes. A coin at the address holds the P2SH
    /// hash of them, and a spend reveals them.
    pub fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }

    /// What a payment to the account pays to: the P2SH script public key,
    /// the hash of [`Address::redeem_script`].
    pub fn script_public_key(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(self.redeem_script())
    }

    /// The signature script that spends a coin at the address: the push of
    /// the script, and nothing else. It holds no signature and no secret,
    /// as the script only looks for the account among the inputs.
    pub fn signature_script(&self) -> Vec<u8> {
        pay_to_script_hash_signature_script(self.redeem_script().to_vec(), vec![])
            .expect("the address script fits one push")
    }

    /// The address in Kaspa's form, on the network of `prefix`. It depends
    /// on the account ID alone, and it is a hash: the ID cannot be read
    /// back from it.
    pub fn p2sh(&self, prefix: Prefix) -> kaspa_addresses::Address {
        extract_script_pub_key_address(&self.script_public_key(), prefix)
            .expect("a P2SH script has an address")
    }
}
