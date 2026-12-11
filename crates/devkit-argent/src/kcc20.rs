//! KCC-20 tokens held by an account.
//!
//! A KCC-20 token output names its owner by a KCC-2 authority scheme. Two of the five schemes let
//! an account own tokens without the token knowing anything about accounts:
//!
//! - `covenant-id/v1`: the owner is the account ID, which is the account's covenant ID. The token
//!   asks for an input of that lineage, which is the account output. This is the default: the token
//!   names the account itself, and nothing stands between them.
//! - `p2sh/v1`: the owner is the script hash in the account's receive address. The token asks for
//!   an input locked to that script, which is a coin at the account's address, and such a coin asks
//!   for the account. This is the form a sender uses who has only the address.
//!
//! Either way the token verifies no signature. The account asks for its controller, and what the
//! controller then requires is its own business. A controller that authenticates every output of a
//! transaction, as `docs/controllers.md` asks, thereby fixes where every token goes. Deposits are
//! ordinary KCC-20 transfers and never touch the account.
//!
//! The token program is not ours. [`Token::load`] reads the program artifact a token publishes, and
//! [`Token::with_artifact`] takes one compiled from its source only if it is the published program
//! byte for byte. The token's own script enforces its own rules: amounts, schemes, limits. This
//! module lays a transfer out inside a transaction of the account and tells a signer early what the
//! scripts would refuse.

use kaa_devkit_wallet::Result;
use kaspa_consensus_core::Hash;

use crate::Kit;

mod hold;
mod layout;
mod token;
mod token_coin;
mod token_output;
mod token_state;
mod transfer;

use hold::Hold;
pub use layout::Layout;
pub use token::Token;
pub use token_coin::TokenCoin;
pub use token_output::TokenOutput;
pub use token_state::TokenState;
pub use transfer::Transfer;

/// KCC-2 authority schemes, as KCC-20 numbers a token's owner.
pub const OWNER_P2PK_SCHNORR: u8 = 0x00;
pub const OWNER_P2PKH_SCHNORR: u8 = 0x01;
pub const OWNER_P2PKH_ECDSA: u8 = 0x02;
pub const OWNER_P2SH: u8 = 0x03;
pub const OWNER_COVENANT_ID: u8 = 0x04;

/// KCC-20 borrow schemes.
pub const BORROW_DISABLED: u8 = 0x00;
pub const BORROW_AMOUNT_THRESHOLD: u8 = 0x01;
pub const BORROW_SCHNORR_SIGNATURE: u8 = 0x02;
pub const BORROW_HASH_CHAIN: u8 = 0x03;

/// First byte of a leader's witness: an owner-authorized transfer.
pub const PATH_NORMAL: u8 = 0x00;
/// First byte of a leader's witness: a borrowed receive.
pub const PATH_BORROW: u8 = 0x01;

fn hold(kit: &Kit<'_>, account: Hash, state: &TokenState) -> Result<Option<Hold>> {
    Ok(match state.owner_scheme {
        OWNER_COVENANT_ID if state.owner == account.as_bytes() => Some(Hold::Account),
        OWNER_P2SH if state.owner == kit.framework.address_commitment(account)? => {
            Some(Hold::Address)
        }
        _ => None,
    })
}
