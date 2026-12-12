//! The account's address: where its coins are paid.
//!
//! A coin at the address is an ordinary output, spent only beside the account. The script holds the
//! account ID and nothing else, so the address depends on the ID alone.

use std::mem::offset_of;

use kaa_asm::{Asm, Assembled};
use kaspa_addresses::Prefix;
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    extract_script_pub_key_address, opcodes::codes::OpData32, pay_to_script_hash_script,
    pay_to_script_hash_signature_script,
};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

use crate::AddressRule::{self, *};

/// An address's script, field by field. It is plain bytes without padding, so any bytes of its size
/// read as an address.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
pub struct Address {
    /// `OpData32`, which pushes the account ID.
    pub push: u8,
    /// The account ID the address belongs to.
    pub account_id: Hash,
    /// The code of the rule: [`Address::CODE`] in a standard address.
    pub code: [u8; 1],
}

impl Default for Address {
    /// The standard address of zero, whose coins no spend releases.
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

    /// The address's script: its bytes.
    pub fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }

    /// The script public key of a coin at the address: the P2SH hash of [`Address::redeem_script`].
    pub fn script_public_key(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(self.redeem_script())
    }

    /// The signature script that spends a coin at the address: the script alone.
    pub fn signature_script(&self) -> Vec<u8> {
        pay_to_script_hash_signature_script(self.redeem_script().to_vec(), vec![])
            .expect("the address script fits one push")
    }

    /// The address in Kaspa's form, on the network of `prefix`.
    pub fn p2sh(&self, prefix: Prefix) -> kaspa_addresses::Address {
        extract_script_pub_key_address(&self.script_public_key(), prefix)
            .expect("a P2SH script has an address")
    }
}
