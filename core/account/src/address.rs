//! The account's address: where its coins are paid.
//!
//! A coin at the address is an ordinary output, spent only beside the account. The script holds the
//! account ID and nothing else, so the address depends on the ID alone.

use kaa_core_txscript::{
    Asm::{self, Ops},
    RedeemScript,
    opcodes::{OpCovInputCount, OpData32},
    pay_to_script_hash_signature_script_len,
};
use kaspa_hashes::Hash;
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

/// An address's script, field by field: the push of the account ID it belongs to, then the code. It
/// is plain bytes without padding, so any bytes of its size read as an address, and only those that
/// equal [`Address::new`] of their account ID are one.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
pub struct Address {
    /// `OpData32`, which pushes the account ID.
    push: u8,
    /// The account ID the address belongs to.
    pub account_id: Hash,
    /// The code: [`Address::CODE`] in every address this crate makes.
    code: [u8; Address::CODE_LEN],
}

impl Address {
    /// The address of `account_id`.
    pub fn new(account_id: Hash) -> Self {
        Address { account_id, ..Address::default() }
    }

    /// The signature script that spends a coin at the address: the script alone.
    pub fn signature_script(&self) -> [u8; Self::SIGNATURE_SCRIPT_LEN] {
        self.pay_to_script_hash_signature_script(&[])
    }

    /// The length of [`Address::signature_script`]: the push of the script.
    pub const SIGNATURE_SCRIPT_LEN: usize =
        pay_to_script_hash_signature_script_len(0, size_of::<Self>());

    /// The code of every address: what follows the push of the account ID in its script.
    pub const CODE: [u8; Address::CODE_LEN] = Asm::assemble(Address::ASM);

    /// The length of [`Address::CODE`].
    pub const CODE_LEN: usize = Asm::len(Address::ASM);

    /// [`Address::CODE`], unassembled.
    const ASM: &[Asm] = &[
        // [account ID] -> [inputs that carry it]: the account is among the inputs.
        Ops(&[OpCovInputCount]),
    ];
}

impl RedeemScript for Address {
    fn redeem_script(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl Default for Address {
    /// The address of zero, whose coins no spend releases.
    fn default() -> Self {
        Address { push: OpData32, account_id: Hash::default(), code: Address::CODE }
    }
}
