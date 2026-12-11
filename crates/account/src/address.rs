//! The account's address: where its coins are paid, written opcode by
//! opcode.
//!
//! The address script is `OpData32`, a 32-byte slot that holds the account
//! ID, and the code after it, the same for every address
//! ([`Address::CODE`]). Its output carries the P2SH hash of the script, so
//! an address is a pure function of an account ID. The code is one block,
//! its one rule ([`AddressRule::block`](crate::AddressRule::block)), so that a test can put other code
//! in its place, in the bytes [`Address::redeem`], and show what the rule
//! stops.
//!
//! The address script:
//!
//! ```text
//! OpData32 <account ID>     []                   -> [account ID]
//! ACCOUNT_IS_SPENT          [account ID]         -> [inputs that carry it]
//! ```

use std::ops::Range;

use kaspa_addresses::Prefix;
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    extract_script_pub_key_address,
    opcodes::codes::{OpCovInputCount, OpData32},
    pay_to_script_hash_script, pay_to_script_hash_signature_script,
};

use crate::Error;

/// The address script of an account: its bytes, with the account ID in the
/// slot. A coin at the address is an ordinary unbound output with
/// [`Address::script`], and is spent only beside the account.
///
/// [`Address::new`] gives the standard script of an account ID, and
/// [`Address::default`] the one with zero in the slot, the address of no
/// account. The bytes are open: a test puts other code in place of the
/// rule to show what it stops, and [`Address::is_standard`] tells whether
/// the code is the standard code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    /// The script: `OpData32`, the slot ([`Address::SLOT`]), and the code
    /// ([`Address::CODE`] in a standard address).
    pub redeem: [u8; Address::LEN],
}

impl Default for Address {
    /// The address script with zero in its slot: the address of no account.
    /// Zero is the covenant ID every ordinary coin reads as, so a coin paid
    /// there is released by no spend.
    fn default() -> Self {
        Self { redeem: Address::EMPTY }
    }
}

impl Address {
    /// Where the slot stands in the script: right after the `OpData32` that
    /// pushes it.
    pub const SLOT: Range<usize> = 1..33;

    /// The code after the slot: the same for every standard address. It
    /// runs on an empty stack: its witness is the script alone.
    pub const CODE: [u8; 1] = Address::ACCOUNT_IS_SPENT;

    /// The length of the script.
    pub const LEN: usize = Address::SLOT.end + Address::CODE.len();

    /// The standard address of `account_id`. Refused for zero: no account
    /// has that ID, and a coin paid there is released by nothing.
    pub fn new(account_id: Hash) -> Result<Self, Error> {
        if account_id == Hash::default() {
            return Err(Error::ZeroAccountId);
        }
        let mut address = Self::default();
        address.redeem[Self::SLOT].copy_from_slice(&account_id.as_bytes());
        Ok(address)
    }

    /// The account ID in its slot.
    pub fn account_id(&self) -> Hash {
        Hash::from_slice(&self.redeem[Self::SLOT])
    }

    /// The P2SH script a payment to the account pays to.
    pub fn script(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(&self.redeem)
    }

    /// The signature script that spends a coin at the address: the push of
    /// the script, and nothing else. It holds no secret, as the script only
    /// looks for the account among the inputs.
    pub fn unlock(&self) -> Vec<u8> {
        pay_to_script_hash_signature_script(self.redeem.to_vec(), vec![]).expect("the address script fits one push")
    }

    /// The address in Kaspa's form, on the network of `prefix`. It depends
    /// on the account ID alone, and it is a hash: the ID cannot be read
    /// back from it.
    pub fn p2sh(&self, prefix: Prefix) -> kaspa_addresses::Address {
        extract_script_pub_key_address(&self.script(), prefix).expect("a P2SH script has an address")
    }

    /// Whether its code after the slot is the standard code,
    /// [`Address::CODE`].
    pub fn is_standard(&self) -> bool {
        self.redeem[Self::SLOT.end..] == Address::CODE
    }
}

/// The code.
impl Address {
    /// `[account ID] -> [inputs that carry it]`. True when there is one, and
    /// only the account carries its ID. Rule [`AddressRule::AccountIsSpent`](crate::AddressRule::AccountIsSpent).
    const ACCOUNT_IS_SPENT: [u8; 1] = [OpCovInputCount];

    /// The standard script with zero in its slot.
    const EMPTY: [u8; Address::LEN] = {
        let mut script = [0; Address::LEN];
        script[0] = OpData32;
        script[Address::SLOT.end] = Address::CODE[0];
        script
    };
}
