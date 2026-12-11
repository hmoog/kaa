//! The account's address: where its coins are paid.

use kaspa_addresses::Prefix;
use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{
    extract_script_pub_key_address, opcodes::codes::OpData32, pay_to_script_hash_script, pay_to_script_hash_signature_script,
};

use crate::{AddressCode, Error};

/// The address of an account: the account ID, and the address's code.
///
/// The address script ([`Address::redeem_script`]) is a push of the account
/// ID, then the code. A coin at the address is an ordinary unbound output
/// with [`Address::script_public_key`], and is spent only beside the account. So an
/// address is a function of an account ID and nothing else.
///
/// [`Address::new`] gives the standard address of an account ID, and
/// [`Address::default`] the standard one of zero, the address of no
/// account: zero is the covenant ID every ordinary coin reads as, so a coin
/// paid there is released by no spend. The fields are open: a test puts
/// other code in place of the rule to show what it stops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Address {
    /// The account ID.
    pub account_id: Hash,
    /// Its code: [`AddressCode::STANDARD`] in a standard address.
    pub code: AddressCode,
}

impl Address {
    /// The standard address of `account_id`. Refused for zero: no account
    /// has that ID, and a coin paid there is released by nothing.
    pub fn new(account_id: Hash) -> Result<Self, Error> {
        if account_id == Hash::default() {
            return Err(Error::ZeroAccountId);
        }
        Ok(Address { account_id, ..Address::default() })
    }

    /// The address script: `OpData32`, the account ID, and the code. The
    /// hash in [`Address::script_public_key`] covers these bytes.
    pub fn redeem_script(&self) -> Vec<u8> {
        [&[OpData32][..], &self.account_id.as_bytes(), &self.code.0].concat()
    }

    /// What a payment to the account pays to: the P2SH script public key,
    /// the hash of [`Address::redeem_script`].
    pub fn script_public_key(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(&self.redeem_script())
    }

    /// The signature script that spends a coin at the address: the push of
    /// the script, and nothing else. It holds no signature and no secret,
    /// as the script only looks for the account among the inputs.
    pub fn signature_script(&self) -> Vec<u8> {
        pay_to_script_hash_signature_script(self.redeem_script(), vec![]).expect("the address script fits one push")
    }

    /// The address in Kaspa's form, on the network of `prefix`. It depends
    /// on the account ID alone, and it is a hash: the ID cannot be read
    /// back from it.
    pub fn p2sh(&self, prefix: Prefix) -> kaspa_addresses::Address {
        extract_script_pub_key_address(&self.script_public_key(), prefix).expect("a P2SH script has an address")
    }
}
