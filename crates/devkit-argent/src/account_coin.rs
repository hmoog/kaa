//! An opened account: its ID, its coin and its script, and the checks of a
//! transaction that spends it.

use kaa_account::Account;
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, UtxoEntry},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

use crate::{Coin, Result, genesis::verify_singleton_genesis};

mod stored_account_coin;

use stored_account_coin::StoredAccountCoin;

/// An opened account as it stands: its ID, the coin of its live output, and
/// the account's script that output holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountCoin {
    /// Its covenant ID: the account ID.
    pub id: Hash,
    pub coin: Coin,
    /// The account's script, naming its controller.
    pub account: Account,
}

impl AccountCoin {
    /// Verify the singleton account in an accepted funding transaction and
    /// return it with its account ID.
    ///
    /// The output must hold `account`. Verify the controller it names
    /// first, with its own crate's check: an account is exactly as sound as
    /// the output it names.
    ///
    /// The caller must separately establish that the transaction was
    /// accepted on the intended network, and must pin the returned account
    /// ID. Anyone can fund another genuine account that names the same
    /// controller.
    pub fn verify_genesis(tx: &Transaction, account: &Account) -> Result<Self> {
        check_names_a_controller(account)?;
        let (id, coin) = verify_singleton_genesis(tx, &account.script_public_key(), "account")?;
        Ok(AccountCoin { id, coin, account: *account })
    }

    /// Whether this is the live account output it claims to be.
    pub fn check(&self) -> Result<()> {
        let utxo = &self.coin.utxo;
        if utxo.covenant_id != Some(self.id) || self.id == Hash::default() {
            return Err("account UTXO does not carry the account ID".into());
        }
        if utxo.script_public_key != self.account.script_public_key() {
            return Err("account UTXO does not hold the stated controller".into());
        }
        check_names_a_controller(&self.account)
    }

    /// Whether the account stands at input `index` of `tx`. A controller
    /// whose witness says where its account stands, as the
    /// one-time-signature sigscheme's does, needs this to hold.
    pub fn check_input(&self, tx: &Transaction, index: usize) -> Result<()> {
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(format!(
                "the witness points at input {index}, and the account it acts for is not there"
            )
            .into());
        }
        Ok(())
    }

    /// Where each of `accounts` stands in `tx`, which spends `entries` in
    /// input order, checked against the account's script before anything is
    /// signed: each account is one input, the input right after it carries
    /// the covenant ID it names, and exactly one output carries its ID,
    /// bound to its input, at any index. The script refuses the rest
    /// anyway. Checking here gives a reason instead of a failed execution.
    ///
    /// Refused as well: two of `accounts` that name one controller. A
    /// controller is one input, and it stands right after one account only,
    /// so the scripts refuse that transaction in every order of its inputs.
    pub fn check_paired(
        tx: &Transaction,
        entries: &[UtxoEntry],
        accounts: &[&AccountCoin],
    ) -> Result<Vec<usize>> {
        check_entries(tx, entries)?;
        for (at, account) in accounts.iter().enumerate() {
            if accounts[..at]
                .iter()
                .any(|other| other.account.controller == account.account.controller)
            {
                return Err("two accounts in one transaction name one controller".into());
            }
        }
        let mut indexes = Vec::with_capacity(accounts.len());
        for account in accounts {
            let mut spent = tx
                .inputs
                .iter()
                .enumerate()
                .filter(|(_, input)| input.previous_outpoint == account.coin.outpoint);
            let index = match (spent.next(), spent.next()) {
                (Some((index, _)), None) => index,
                (None, _) => return Err("the account is not an input of this transaction".into()),
                (Some(_), Some(_)) => return Err("the account is spent twice".into()),
            };
            if entries.get(index + 1).and_then(|entry| entry.covenant_id)
                != Some(account.account.controller)
            {
                return Err(format!("the input right after the account at input {index} is not the controller it names").into());
            }
            Coin::continued_at(&tx.outputs, index, account.id, "account")?;
            indexes.push(index);
        }
        Ok(indexes)
    }

    /// Whether `tx`, which spends `entries` in input order, closes the
    /// account spent at input `index`, as its script asks: the input right
    /// after it carries the covenant ID it names, and no output carries the
    /// account ID. Checking here gives a reason instead of a failed
    /// execution.
    pub fn check_closed(
        &self,
        tx: &Transaction,
        entries: &[UtxoEntry],
        index: usize,
    ) -> Result<()> {
        check_entries(tx, entries)?;
        self.check_input(tx, index)?;
        if entries.get(index + 1).and_then(|entry| entry.covenant_id)
            != Some(self.account.controller)
        {
            return Err(format!(
                "the input right after the account at input {index} is not the controller it names"
            )
            .into());
        }
        if tx
            .outputs
            .iter()
            .any(|output| output.covenant.is_some_and(|binding| binding.covenant_id == self.id))
        {
            return Err("a closed account does not come back, and an output carries its ID".into());
        }
        Ok(())
    }

    /// The account it holds next when it names `controller` from then on
    /// ([`Account::update_controller`]), its code unchanged: what its successor holds.
    ///
    /// The script takes any covenant ID, and this refuses two: the
    /// account's own ID, as an account that names itself can never be spent
    /// again, and zero, which closes the account ([`Account::close`] does
    /// that on purpose).
    pub fn next_account(&self, controller: Hash) -> Result<Account> {
        if controller == self.id {
            return Err("an account does not name itself".into());
        }
        let next = Account { controller, ..self.account };
        check_names_a_controller(&next)?;
        Ok(next)
    }

    /// The account after a transaction that spent it at input `index` and
    /// leaves it holding `next`: its successor is the output bound to that
    /// input, wherever it stands.
    pub fn successor(&self, next: &Account, tx: &Transaction, index: usize) -> Result<AccountCoin> {
        Ok(AccountCoin {
            id: self.id,
            coin: Coin::continued(tx, index, self.id, "account")?,
            account: *next,
        })
    }
}

/// Stored by the controller it names. An account with edited code is not
/// stored: it exists only in a test.
/// Whether `account` names a controller. Its bytes are open, and zero in
/// the slot, as [`Account::default`] holds, is an account that follows any
/// ordinary coin.
pub(crate) fn check_names_a_controller(account: &Account) -> Result<()> {
    if account.controller == Hash::default() {
        return Err("an account names a nonzero controller: zero closes it".into());
    }
    Ok(())
}

impl Serialize for AccountCoin {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let controller = self.account.controller;
        if self.account != Account::new(controller) {
            return Err(ser::Error::custom("an account with edited code is not stored"));
        }
        StoredAccountCoin { id: self.id, coin: self.coin.clone(), controller }.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AccountCoin {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let stored = StoredAccountCoin::deserialize(deserializer)?;
        let account = Account::new(stored.controller);
        check_names_a_controller(&account).map_err(de::Error::custom)?;
        Ok(AccountCoin { id: stored.id, coin: stored.coin, account })
    }
}

/// Whether `entries` are the UTXO entries of `tx`, one per input.
fn check_entries(tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
    if entries.len() != tx.inputs.len() {
        return Err("every input needs its UTXO entry, in input order".into());
    }
    Ok(())
}
