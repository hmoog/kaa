//! The minter of the reference token in tests.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, EntryCall, InputSigScript, TxContext, args, state};
use kaa_devkit_argent::{
    Kit,
    kcc20::{Token, TokenCoin, TokenOutput, TokenState},
};
use kaa_devkit_wallet::{Coin, TransactionExt};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, Transaction, UtxoEntry},
};

use crate::{
    CoinTestExt, FEE, InputSigScriptTestExt, KAS, TokenCoinTestExt, TokenOutputTestExt,
    TokenTestExt, TransactionTestExt, token_state_test_ext::x_only,
};

/// A token of the reference program: its public minter and what is left of the supply.
pub struct Minter {
    /// The covenant ID of the token.
    pub token_id: Hash,
    /// The minter's live output.
    coin: Coin,
    /// The supply left to mint.
    remaining: u64,
}

impl Minter {
    /// Launch a token as the reference describes: a minter holding the whole supply as its
    /// allowance and a seed, in one genesis group.
    pub fn launch(kit: &Kit<'_>, tag: u8) -> Self {
        let supply = 21 * Self::LIMIT;
        let funding = Coin::ordinary(tag, 2 * KAS + FEE);
        let seed = format!("{}::TokenSeed", Self::app());
        let context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), InputSigScript::ordinary(), 0)
            .actor_genesis_output(
                0,
                "launch::token",
                Self::actor().as_str(),
                Self::state(supply),
                KAS,
            )
            .actor_genesis_output(
                0,
                "launch::token",
                seed.as_str(),
                state! { owner: x_only(&[0x4d; 32]), extension_commitment: Token::EXTENSION },
                KAS,
            );
        let mut tx = kit.build(&context).unwrap();
        tx.commit_storage_mass(std::slice::from_ref(&funding.utxo)).unwrap();
        let coin = Coin::from_output(&tx, 0).unwrap();
        Self { token_id: coin.utxo.covenant_id.unwrap(), coin, remaining: supply }
    }

    /// Mint `state.amount` tokens into a new output holding `state`. Anyone can: the minter is
    /// public and asks nobody.
    pub fn mint(&mut self, kit: &Kit<'_>, tag: u8, state: TokenState) -> TokenCoin {
        let (tx, _) = self.mint_tx(kit, tag, state);
        TokenCoin::from_output(&tx, 1, state)
    }

    /// The minting transaction and its spent entries. The new token output is output 1.
    pub fn mint_tx(
        &mut self,
        kit: &Kit<'_>,
        tag: u8,
        state: TokenState,
    ) -> (Transaction, Vec<UtxoEntry>) {
        let funding = Coin::ordinary(tag, TokenOutput::SOMPI + FEE);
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
            .input(funding.outpoint, funding.utxo.clone(), InputSigScript::ordinary(), 0)
            .actor_output(Self::actor().as_str(), Self::state(left), binding, self.coin.utxo.amount)
            .actor_output(
                Token::reference().actor(),
                state.artifact().unwrap(),
                binding,
                TokenOutput::SOMPI,
            );
        let mut tx = kit.build(&context).unwrap();
        let entries = vec![self.coin.utxo.clone(), funding.utxo];
        tx.commit_storage_mass(&entries).unwrap();
        tx.assert_accepted(&entries);
        self.coin = Coin::from_output(&tx, 0).unwrap();
        self.remaining = left;
        (tx, entries)
    }

    /// The reference token's app.
    fn app() -> &'static str {
        Token::reference().actor().split("::").next().unwrap()
    }

    /// The minter's actor.
    fn actor() -> String {
        format!("{}::PublicMint", Self::app())
    }

    /// The minter's state with `remaining` tokens left.
    fn state(remaining: u64) -> BTreeMap<String, ArtifactValue> {
        state! {
            remaining: remaining as i64,
            mint_amount: Self::LIMIT as i64,
            owner: x_only(&[0x4d; 32]),
            extension_commitment: Token::EXTENSION
        }
    }

    /// The most tokens the minter issues at once.
    pub const LIMIT: u64 = 1_000_000;
}
