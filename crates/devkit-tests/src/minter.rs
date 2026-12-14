//! The minter of the reference token in tests.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, EntryCall, TxContext, args, state};
use kaa_devkit_argent::{
    Kit,
    kcc20::{TokenCoin, TokenState},
};
use kaa_devkit_wallet::{Coin, engine::commit_storage_mass};
use kaspa_consensus_core::{
    Hash,
    tx::{CovenantBinding, Transaction, UtxoEntry},
};

use crate::{
    EXTENSION, FEE, KAS, MINT_LIMIT, TOKEN_SOMPI, assert_accepted, ordinary_coin, ordinary_unlock,
    token, token_coin, x_only,
};

/// A token of the reference program: its public minter and what is left of the supply.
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

    /// Launch a token as the reference describes: a minter holding the whole supply as its
    /// allowance and a seed, in one genesis group.
    pub fn launch(kit: &Kit<'_>, tag: u8) -> Self {
        let supply = 21 * MINT_LIMIT;
        let funding = ordinary_coin(tag, 2 * KAS + FEE);
        let seed = format!("{}::TokenSeed", Self::app());
        let context = TxContext::new()
            .input(funding.outpoint, funding.utxo.clone(), ordinary_unlock(), 0)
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
                state! { owner: x_only(&[0x4d; 32]), extension_commitment: EXTENSION },
                KAS,
            );
        let mut tx = kit.build(&context).unwrap();
        commit_storage_mass(&mut tx, std::slice::from_ref(&funding.utxo)).unwrap();
        let coin = Coin::from_output(&tx, 0).unwrap();
        Self { token_id: coin.utxo.covenant_id.unwrap(), coin, remaining: supply }
    }

    /// Mint `state.amount` tokens into a new output holding `state`. Anyone can: the minter is
    /// public and asks nobody.
    pub fn mint(&mut self, kit: &Kit<'_>, tag: u8, state: TokenState) -> TokenCoin {
        let (tx, _) = self.mint_tx(kit, tag, state);
        token_coin(&tx, 1, state)
    }

    /// The minting transaction and its spent entries. The new token output is output 1.
    pub fn mint_tx(
        &mut self,
        kit: &Kit<'_>,
        tag: u8,
        state: TokenState,
    ) -> (Transaction, Vec<UtxoEntry>) {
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
