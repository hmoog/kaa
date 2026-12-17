//! The secret keys of the tests. Every one is public and a key to nothing.

/// The secret of the generator key, which [`crate::ScriptPublicKeyTestExt::ordinary`] pays to: 1.
pub const GENERATOR_SECRET: [u8; 32] = {
    let mut secret = [0; 32];
    secret[31] = 1;
    secret
};

/// The secret of a first token holder.
pub const ALICE: [u8; 32] = [0xa1; 32];

/// The secret of a second token holder.
pub const BOB: [u8; 32] = [0xb2; 32];

/// The secret of a key that holds no token.
pub const THIEF: [u8; 32] = [0x66; 32];
