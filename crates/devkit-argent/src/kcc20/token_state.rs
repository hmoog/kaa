//! What a KCC-20 token output holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, state};
use kaa_devkit_wallet::{Result, Word};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::{
    Kit,
    kcc20::{BORROW_DISABLED, OWNER_COVENANT_ID, OWNER_P2SH},
};

/// The KCC-20 state of one token output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenState {
    pub amount: u64,
    pub owner: Word,
    pub owner_scheme: u8,
    pub borrow_scheme: u8,
    pub borrow_guard: Word,
    pub extension_commitment: Word,
}

impl TokenState {
    /// `amount` tokens held by `account` through its account ID, with borrowed receive disabled.
    /// The default form: the token asks for the account itself. A sender needs the account ID for
    /// it.
    pub fn held_by(account: Hash, amount: u64, extension_commitment: Word) -> Self {
        Self {
            amount,
            owner: account.as_bytes(),
            owner_scheme: OWNER_COVENANT_ID,
            borrow_scheme: BORROW_DISABLED,
            borrow_guard: [0; 32],
            extension_commitment,
        }
    }

    /// `amount` tokens held at the account's receive address, with borrowed receive disabled. The
    /// form a sender pays who has only the address. Moving such tokens needs a coin at the
    /// account's address among the inputs.
    pub fn held_at(
        kit: &Kit<'_>,
        account: Hash,
        amount: u64,
        extension_commitment: Word,
    ) -> Result<Self> {
        Ok(Self {
            owner: kit.framework.address_commitment(account)?,
            owner_scheme: OWNER_P2SH,
            ..Self::held_by(account, amount, extension_commitment)
        })
    }

    /// The state as the Argent runtime takes it.
    pub fn artifact(&self) -> Result<BTreeMap<String, ArtifactValue>> {
        let amount = i64::try_from(self.amount)
            .map_err(|_| "a token amount exceeds the script integer range")?;
        Ok(state! {
            amount: amount,
            owner: self.owner,
            owner_scheme: self.owner_scheme,
            borrow_scheme: self.borrow_scheme,
            borrow_guard: self.borrow_guard,
            extension_commitment: self.extension_commitment
        })
    }
}
