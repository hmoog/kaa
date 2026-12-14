//! The account's address: where its coins are paid.
//!
//! A coin at the address is an ordinary output, spent only beside the account. The script holds the
//! account ID and nothing else, so the address depends on the ID alone.

use core::mem::offset_of;

use kaa_core_txscript::{Asm, Assembled, opcodes::OpData32, p2sh};
use kaspa_hashes::Hash;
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

    /// The length of [`Address::pay_to_script_hash`]: `OpBlake2b`, the push of the script's hash,
    /// `OpEqual`.
    pub const PAY_TO_SCRIPT_HASH_LEN: usize = p2sh::SCRIPT_PUBLIC_KEY_LEN;

    /// The length of [`Address::signature_script`]: the push of the script.
    pub const SIGNATURE_SCRIPT_LEN: usize = p2sh::signature_script_len(0, size_of::<Self>());

    /// The standard address of `account_id`.
    pub fn new(account_id: Hash) -> Self {
        Address { account_id, ..Address::default() }
    }

    /// The address's script: its bytes.
    pub fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }

    /// The script public key of a coin at the address, of version 0: the P2SH of
    /// [`Address::redeem_script`].
    pub fn pay_to_script_hash(&self) -> [u8; Self::PAY_TO_SCRIPT_HASH_LEN] {
        p2sh::script_public_key(self.redeem_script())
    }

    /// The signature script that spends a coin at the address: the script alone.
    pub fn signature_script(&self) -> [u8; Self::SIGNATURE_SCRIPT_LEN] {
        p2sh::signature_script(&[], self.redeem_script())
    }
}
