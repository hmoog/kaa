//! What a KCC-20 token output holds.

use std::collections::BTreeMap;

use argent_runtime::{ArtifactValue, state};
use kaa_devkit_wallet::{Result, Word};
use kaspa_consensus_core::Hash;
use serde::{Deserialize, Serialize};

use crate::{Kit, kcc20::Hold};

/// The KCC-20 state of one token output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenState {
    /// The tokens the output holds.
    pub amount: u64,
    /// The owner, in the form `owner_scheme` names: a key, a hash or a covenant ID.
    pub owner: Word,
    /// How `owner` names the owner: one of the `OWNER_` constants.
    pub owner_scheme: u8,
    /// How the output receives borrowed tokens: one of the `BORROW_` constants.
    pub borrow_scheme: u8,
    /// What `borrow_scheme` checks a borrowed receive against. Unused when borrowed receive is
    /// off.
    pub borrow_guard: Word,
    /// The KCC-20 extension commitment of the output.
    pub extension_commitment: Word,
}

impl TokenState {
    /// `owner_scheme` of a KCC-2 authority scheme: a Schnorr public key.
    pub const OWNER_P2PK_SCHNORR: u8 = 0x00;
    /// `owner_scheme` of a KCC-2 authority scheme: the hash of a Schnorr public key.
    pub const OWNER_P2PKH_SCHNORR: u8 = 0x01;
    /// `owner_scheme` of a KCC-2 authority scheme: the hash of an ECDSA public key.
    pub const OWNER_P2PKH_ECDSA: u8 = 0x02;
    /// `owner_scheme` of a KCC-2 authority scheme: a script hash, as in an account's address.
    pub const OWNER_P2SH: u8 = 0x03;
    /// `owner_scheme` of a KCC-2 authority scheme: a covenant ID, as an account ID.
    pub const OWNER_COVENANT_ID: u8 = 0x04;

    /// `borrow_scheme` of KCC-20: borrowed receive is off.
    pub const BORROW_DISABLED: u8 = 0x00;
    /// `borrow_scheme` of KCC-20: a receive borrows up to an amount threshold.
    pub const BORROW_AMOUNT_THRESHOLD: u8 = 0x01;
    /// `borrow_scheme` of KCC-20: a receive borrows with a Schnorr signature.
    pub const BORROW_SCHNORR_SIGNATURE: u8 = 0x02;
    /// `borrow_scheme` of KCC-20: a receive borrows with a hash chain.
    pub const BORROW_HASH_CHAIN: u8 = 0x03;

    /// `amount` tokens held by `account` through its account ID, with borrowed receive disabled.
    /// The default form: the token asks for the account itself. A sender needs the account ID for
    /// it.
    pub fn held_by(account: Hash, amount: u64, extension_commitment: Word) -> Self {
        Self {
            amount,
            owner: account.as_bytes(),
            owner_scheme: Self::OWNER_COVENANT_ID,
            borrow_scheme: Self::BORROW_DISABLED,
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
            owner_scheme: Self::OWNER_P2SH,
            ..Self::held_by(account, amount, extension_commitment)
        })
    }

    /// How `account` holds a token output with this state, or `None` if it does not.
    pub(super) fn hold(&self, kit: &Kit<'_>, account: Hash) -> Result<Option<Hold>> {
        Ok(match self.owner_scheme {
            Self::OWNER_COVENANT_ID if self.owner == account.as_bytes() => Some(Hold::Account),
            Self::OWNER_P2SH if self.owner == kit.framework.address_commitment(account)? => {
                Some(Hold::Address)
            }
            _ => None,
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
