//! The KCC-20 reference token, and what a test does with it. The token program is the reference
//! implementation's: its source, read from its checkout under `upstream/` and compiled here.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use kaa_devkit_argent::kcc20::{Token, TokenCoin, TokenOutput, TokenState};
use kaa_devkit_wallet::{Coin, Result, Word};
use kaspa_consensus_core::{
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    tx::{MutableTransaction, Transaction},
};

use crate::KAS;

/// The checkout of the KCC-20 reference implementation.
pub fn reference() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../upstream/kcc20-reference")
}

/// The reference token's KCC-20 configuration file.
pub fn token_configuration() -> PathBuf {
    reference().join("fixtures/public-mint/kcc20.json")
}

/// The token of `configuration`, its program compiled from `source` into `out` and accepted only if
/// the result is the program it publishes ([`Token::with_artifact`]).
pub fn compile_token(configuration: &Path, source: &Path, out: &Path) -> Result<Token> {
    let published = Token::load(configuration)?;
    published.with_artifact(argent::build_file(source, out)?)
}

/// The reference token, recompiled from its source into `out` and accepted only if the result is
/// the program it publishes.
pub fn rebuild_token(out: &Path) -> Token {
    compile_token(&token_configuration(), &reference().join("contracts/public_mint.ag"), out)
        .unwrap()
}

/// The reference token, compiled once. The artifact is held in memory.
pub fn token() -> &'static Token {
    static BUILT: OnceLock<Token> = OnceLock::new();
    BUILT.get_or_init(|| rebuild_token(tempfile::tempdir().unwrap().path()))
}

/// Sompi a fixture token output carries.
pub const TOKEN_SOMPI: u64 = KAS;
/// The extension commitment of the fixture token.
pub const EXTENSION: Word = [0; 32];
/// The most tokens the fixture minter issues at once.
pub const MINT_LIMIT: u64 = 1_000_000;

/// The x-only public key of a test secret.
pub fn x_only(secret: &[u8; 32]) -> Word {
    secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret)
        .unwrap()
        .x_only_public_key()
        .0
        .serialize()
}

/// `amount` tokens owned by the key of `secret`, closed to borrowed receive.
pub fn key_held(secret: &[u8; 32], amount: u64) -> TokenState {
    TokenState {
        amount,
        owner: x_only(secret),
        owner_scheme: TokenState::OWNER_P2PK_SCHNORR,
        borrow_scheme: TokenState::BORROW_DISABLED,
        borrow_guard: [0; 32],
        extension_commitment: EXTENSION,
    }
}

/// A token output holding `state` and the fixture's sompi.
pub fn to(state: TokenState) -> TokenOutput {
    TokenOutput { state, value: TOKEN_SOMPI }
}

/// What a KCC-20 key owner's witness carries: a signature by `secret` over the whole transaction,
/// then the signature-hash type.
pub fn transaction_signature(
    tx: &MutableTransaction<Transaction>,
    index: usize,
    secret: &[u8; 32],
) -> Vec<u8> {
    let script = sign_input(&tx.as_verifiable(), index, secret, SIG_HASH_ALL);
    assert_eq!(
        (script.len(), script[0]),
        (66, 65),
        "expected one push of a signature and its type"
    );
    script[1..].to_vec()
}

/// The token output `index` of `tx`, holding `state`.
pub fn token_coin(tx: &Transaction, index: u32, state: TokenState) -> TokenCoin {
    TokenCoin { coin: Coin::from_output(tx, index).unwrap(), state }
}
