//! The KCC-20 reference token, and what a test does with it. The token
//! program is the reference implementation's: its source, read from its
//! checkout under `upstream/` and compiled here.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use argent_runtime::{ArtifactValue, EntryCall, TxContext, args, state};
use kaa_account::{Coin, Result, Word};
use kaa_devkit_argent::{
    Kit,
    engine::commit_storage_mass,
    kcc20::{self, Token, TokenCoin, TokenOutput, TokenState},
};
use kaspa_consensus_core::{
    Hash,
    hashing::sighash_type::SIG_HASH_ALL,
    sign::sign_input,
    tx::{CovenantBinding, MutableTransaction, Transaction, UtxoEntry},
};

use crate::{FEE, KAS, assert_accepted, ordinary_coin, ordinary_unlock};

/// The checkout of the KCC-20 reference implementation.
pub fn reference() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/kcc20-reference")
}

/// The reference token's KCC-20 configuration file.
pub fn token_configuration() -> PathBuf {
    reference().join("fixtures/public-mint/kcc20.json")
}

/// The token of `configuration`, its program compiled from `source` into
/// `out` and accepted only if the result is the program it publishes
/// ([`Token::with_artifact`]).
pub fn compile_token(configuration: &Path, source: &Path, out: &Path) -> Result<Token> {
    let published = Token::load(configuration)?;
    published.with_artifact(argent::build_file(source, out)?)
}

/// The reference token, recompiled from its source into `out` and accepted
/// only if the result is the program it publishes.
pub fn rebuild_token(out: &Path) -> Token {
    compile_token(&token_configuration(), &reference().join("contracts/public_mint.ag"), out).unwrap()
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
    secp256k1::Keypair::from_seckey_slice(secp256k1::SECP256K1, secret).unwrap().x_only_public_key().0.serialize()
}

/// `amount` tokens owned by the key of `secret`, closed to borrowed receive.
pub fn key_held(secret: &[u8; 32], amount: u64) -> TokenState {
    TokenState {
        amount,
        owner: x_only(secret),
        owner_scheme: kcc20::OWNER_P2PK_SCHNORR,
        borrow_scheme: kcc20::BORROW_DISABLED,
        borrow_guard: [0; 32],
        extension_commitment: EXTENSION,
    }
}

/// A token output holding `state` and the fixture's sompi.
pub fn to(state: TokenState) -> TokenOutput {
    TokenOutput { state, value: TOKEN_SOMPI }
}

/// What a KCC-20 key owner's witness carries: a signature by `secret` over
/// the whole transaction, then the signature-hash type.
pub fn transaction_signature(tx: &MutableTransaction<Transaction>, index: usize, secret: &[u8; 32]) -> Vec<u8> {
    let script = sign_input(&tx.as_verifiable(), index, secret, SIG_HASH_ALL);
    assert_eq!((script.len(), script[0]), (66, 65), "expected one push of a signature and its type");
    script[1..].to_vec()
}

/// The token output `index` of `tx`, holding `state`.
pub fn token_coin(tx: &Transaction, index: u32, state: TokenState) -> TokenCoin {
    TokenCoin { coin: Coin::from_output(tx, index).unwrap(), state }
}

/// A token of the reference program: its public minter and what is left of
/// the supply.
pub struct Minter {
    pub token_id: Hash,
    coin: Coin,
    remaining: u64,
}

impl Minter {
    fn app() -> &'static str {
        token().actor().split("::").next().unwrap()
    }

    fn actor() -> String {
        format!("{}::PublicMint", Self::app())
    }

    fn state(remaining: u64) -> BTreeMap<String, ArtifactValue> {
        state! {
            remaining: remaining as i64,
            mint_amount: MINT_LIMIT as i64,
            owner: x_only(&[0x4d; 32]),
            extension_commitment: EXTENSION
        }
    }

    /// Launch a token as the reference describes: a minter holding the
    /// whole supply as its allowance and a seed, in one genesis group.
    pub fn launch(kit: &Kit<'_>, tag: u8) -> Self {
        let supply = 21 * MINT_LIMIT;
        let funding = ordinary_coin(tag, 2 * KAS + FEE);
        let seed = format!("{}::TokenSeed", Self::app());
        let context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
            .actor_genesis_output(0, "launch::token", Self::actor().as_str(), Self::state(supply), KAS)
            .actor_genesis_output(
                0,
                "launch::token",
                seed.as_str(),
                state! { owner: x_only(&[0x4d; 32]), extension_commitment: EXTENSION },
                KAS,
            );
        let mut tx = kit.build(&context).unwrap();
        commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo)).unwrap();
        let coin = Coin::from_output(&tx, 0).unwrap();
        Self { token_id: coin.utxo.covenant_id.unwrap(), coin, remaining: supply }
    }

    /// Mint `state.amount` tokens into a new output holding `state`. Anyone
    /// can: the minter is public and asks nobody.
    pub fn mint(&mut self, kit: &Kit<'_>, tag: u8, state: TokenState) -> TokenCoin {
        let (tx, _) = self.mint_tx(kit, tag, state);
        token_coin(&tx, 1, state)
    }

    /// The minting transaction and its spent entries. The new token output
    /// is output 1.
    pub fn mint_tx(&mut self, kit: &Kit<'_>, tag: u8, state: TokenState) -> (Transaction, Vec<UtxoEntry>) {
        let funding = ordinary_coin(tag, TOKEN_SOMPI + FEE);
        let left = self.remaining - state.amount;
        let binding = CovenantBinding::new(0, self.token_id);
        let context = TxContext::new()
            .actor_input(
                Self::actor().as_str(),
                Self::state(self.remaining),
                EntryCall::new("mint").args(args![state.artifact().unwrap()]),
                self.coin.outpoint,
                self.coin.utxo.clone(),
                0,
            )
            .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
            .actor_output(Self::actor().as_str(), Self::state(left), binding, self.coin.utxo.amount)
            .actor_output(token().actor(), state.artifact().unwrap(), binding, TOKEN_SOMPI);
        let mut tx = kit.build(&context).unwrap();
        let entries = vec![self.coin.utxo.clone(), funding.utxo];
        commit_storage_mass(&mut tx, &entries).unwrap();
        assert_accepted(&tx, &entries);
        self.coin = Coin::from_output(&tx, 0).unwrap();
        self.remaining = left;
        (tx, entries)
    }
}
