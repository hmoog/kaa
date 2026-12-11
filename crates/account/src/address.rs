//! The account's address: where its coins are paid, written opcode by
//! opcode.
//!
//! The address script is `OpData32`, a 32-byte slot that holds the account
//! ID, and the code after it, the same for every address
//! ([`Address::CODE`]). Its output carries the P2SH hash of the script, so
//! an address is a pure function of an account ID. The code is one block,
//! its one rule ([`AddressRule::block`]), so that a test can put other code
//! in its place and show what the rule stops ([`Address::replacing`]).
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
    opcodes::codes::{OpCovInputCount, OpData32, OpNop},
    pay_to_script_hash_script, pay_to_script_hash_signature_script,
};

use crate::Error;

mod address_rule;

pub use address_rule::AddressRule;

/// The address script of an account: its bytes, with the account ID in the
/// slot. A coin at the address is an ordinary unbound output with
/// [`Address::script`], and is spent only beside the account.
///
/// [`Address::new`] gives the standard script. [`Address::replacing`] puts
/// other code in place of its rule, for a test that shows what the rule
/// stops, and [`Address::is_standard`] tells the two apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    redeem: [u8; Address::LEN],
}

impl Address {
    /// Where the slot stands in the script: right after the `OpData32` that
    /// pushes it.
    pub const SLOT: Range<usize> = 1..33;

    /// The code after the slot: the same for every standard address. It
    /// runs on an empty stack: its witness is the script alone.
    pub const CODE: [u8; 1] = Address::ACCOUNT_IS_SPENT;

    /// The standard address of `account_id`. Refused for zero: no account
    /// has that ID, and a coin paid there is released by nothing.
    pub fn new(account_id: Hash) -> Result<Self, Error> {
        if account_id == Hash::default() {
            return Err(Error::ZeroAccountId);
        }
        let mut redeem = Address::EMPTY;
        redeem[Self::SLOT].copy_from_slice(&account_id.as_bytes());
        Ok(Self { redeem })
    }

    /// The account ID in its slot.
    pub fn account_id(&self) -> Hash {
        Hash::from_slice(&self.redeem[Self::SLOT])
    }

    /// The script: the bytes the hash of [`Address::script`] covers.
    pub fn redeem_script(&self) -> &[u8] {
        &self.redeem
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

    /// The address script with zero in its slot: the address of no account.
    /// Zero is the covenant ID every ordinary coin reads as, so a coin paid
    /// there is one that no spend can release, for a test that shows it.
    pub fn with_empty_slot(mut self) -> Self {
        self.redeem[Self::SLOT].fill(0);
        self
    }

    /// Whether its code after the slot is the standard code,
    /// [`Address::CODE`].
    pub fn is_standard(&self) -> bool {
        self.redeem[Self::SLOT.end..] == Address::CODE
    }

    /// The address with `code` in place of the block of `rule`
    /// ([`AddressRule::block`]), padded with `OpNop` to the block's length.
    /// For a test that shows what the rule stops. Refused for code longer
    /// than the block.
    pub fn replacing(mut self, rule: AddressRule, code: &[u8]) -> Result<Self, Error> {
        let block = rule.block();
        if code.len() > block.len() {
            return Err(Error::CodeTooLong);
        }
        let at = Self::SLOT.end + block.start;
        self.redeem[at..at + block.len()].fill(OpNop);
        self.redeem[at..at + code.len()].copy_from_slice(code);
        Ok(self)
    }
}

/// The code.
impl Address {
    /// `[account ID] -> [inputs that carry it]`. True when there is one, and
    /// only the account carries its ID. Rule [`AddressRule::AccountIsSpent`].
    const ACCOUNT_IS_SPENT: [u8; 1] = [OpCovInputCount];

    /// The length of the script.
    const LEN: usize = Address::SLOT.end + Address::CODE.len();

    /// The standard script with zero in its slot.
    const EMPTY: [u8; Address::LEN] = {
        let mut script = [0; Address::LEN];
        script[0] = OpData32;
        script[Address::SLOT.end] = Address::CODE[0];
        script
    };
}
