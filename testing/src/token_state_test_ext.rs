//! The token states of the tests.

use kaa_devkit_argent::kcc20::{Token, TokenState};
use kaa_devkit_wallet::Word;

use crate::TokenTestExt;

/// The x-only public key of a test secret.
pub(crate) fn x_only(secret: &[u8; 32]) -> Word {
    secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret)
        .unwrap()
        .x_only_public_key()
        .0
        .serialize()
}

/// The token states of the tests.
pub trait TokenStateTestExt {
    /// `amount` tokens owned by the key of `secret`, closed to borrowed receive.
    fn key_held(secret: &[u8; 32], amount: u64) -> Self;
}

impl TokenStateTestExt for TokenState {
    fn key_held(secret: &[u8; 32], amount: u64) -> Self {
        TokenState {
            amount,
            owner: x_only(secret),
            owner_scheme: TokenState::OWNER_P2PK_SCHNORR,
            borrow_scheme: TokenState::BORROW_DISABLED,
            borrow_guard: [0; 32],
            extension_commitment: Token::EXTENSION,
        }
    }
}
