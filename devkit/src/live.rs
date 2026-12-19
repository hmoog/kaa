//! One live output of a covenant, and the checks of an opened account.

use kaa_core_account::{Account, AccountOperation};
use kaspa_consensus_core::{
    Hash,
    tx::{Transaction, TransactionOutput, UtxoEntry},
};

use crate::{
    AccountExt, Coin, Controller, Error, P2sh, Policy, PolicyCall, Result, TransactionExt,
};

/// One live output of a covenant: its covenant ID, its coin and what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Live<T> {
    /// Its covenant ID. An account's is the account ID.
    pub id: Hash,
    /// The coin of its live output.
    pub coin: Coin,
    /// What the output holds. An account's is its script, naming its controller.
    pub state: T,
}

/// An opened account as it stands.
impl Live<Account> {
    /// Whether this is the live account output it claims to be.
    pub fn check(&self) -> Result<()> {
        self.coin.check_live(self.id, &self.state.script_public_key())?;
        self.state.check_names_a_controller()
    }

    /// Whether the account stands at input `index` of `tx`.
    pub fn check_input(&self, tx: &Transaction, index: usize) -> Result<()> {
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(Error::NotSpentAt { outpoint: self.coin.outpoint, input: index });
        }
        Ok(())
    }

    /// Where each of `accounts` stands in `tx`, which spends `entries` in input order, checked as
    /// the account's script asks: each account is one input, an input carries the covenant ID it
    /// names, and exactly one output carries its ID, bound to its input, at any index. Refused as
    /// well: two of `accounts` that name one controller.
    ///
    /// Not checked: that the controller's witness starts with the reference to the account, which
    /// no unsigned transaction shows.
    pub fn check_continued(
        tx: &Transaction,
        entries: &[UtxoEntry],
        accounts: &[&Live<Account>],
    ) -> Result<Vec<usize>> {
        tx.check_entries(entries)?;
        for (at, account) in accounts.iter().enumerate() {
            if accounts[..at].iter().any(|other| other.state.controller == account.state.controller)
            {
                return Err(Error::SharedController(account.state.controller));
            }
        }
        let mut indexes = Vec::with_capacity(accounts.len());
        for account in accounts {
            let index = tx.input_index(&account.coin.outpoint)?;
            account.check_controller_spent(entries, index)?;
            Coin::continued_at(&tx.outputs, index, account.id)?;
            indexes.push(index);
        }
        Ok(indexes)
    }

    /// Whether `tx`, which spends `entries` in input order, closes the account spent at input
    /// `index`, as its script asks: an input carries the covenant ID it names, and no output
    /// carries the account ID.
    pub fn check_closed(
        &self,
        tx: &Transaction,
        entries: &[UtxoEntry],
        index: usize,
    ) -> Result<()> {
        tx.check_entries(entries)?;
        self.check_input(tx, index)?;
        self.check_controller_spent(entries, index)?;
        if tx
            .outputs
            .iter()
            .any(|output| output.covenant.is_some_and(|binding| binding.covenant_id == self.id))
        {
            return Err(Error::ClosedAccountContinues(self.id));
        }
        Ok(())
    }

    /// What the account holds after `operation` ([`Account::next_account`]), or `None` if the
    /// operation closes it. Refused if the account would name its own ID or zero.
    pub fn next_account(&self, operation: AccountOperation) -> Result<Option<Account>> {
        let next = self.state.next_account(operation);
        if let Some(next) = next {
            if next.controller == self.id {
                return Err(Error::NamesItself);
            }
            next.check_names_a_controller()?;
        }
        Ok(next)
    }

    /// The account after the transaction `tx` that spent it and leaves it holding `next`: its
    /// successor is the output bound to its input, wherever it stands.
    pub fn successor(&self, next: &Account, tx: &Transaction) -> Result<Self> {
        let coin = self.coin.successor(tx, self.id)?;
        Ok(Live { id: self.id, coin, state: *next })
    }

    /// The output of the account's successor holding `next`, for an account spent at input `index`:
    /// bound to that input.
    pub fn successor_output(&self, next: &Account, index: usize) -> Result<TransactionOutput> {
        self.coin.successor_output(next.script_public_key(), self.id, index)
    }

    /// Whether an input of a transaction that spends `entries` carries the covenant ID the account
    /// names, for the account spent at input `index`.
    fn check_controller_spent(&self, entries: &[UtxoEntry], index: usize) -> Result<()> {
        if !entries.iter().any(|entry| entry.covenant_id == Some(self.state.controller)) {
            return Err(Error::ControllerNotSpent {
                controller: self.state.controller,
                input: index,
            });
        }
        Ok(())
    }
}

/// One live output of a controller.
impl<C: Controller> Live<C> {
    /// Whether this is the live output it claims to be: it carries its covenant ID and holds its
    /// script with its state.
    pub fn check(&self) -> Result<()> {
        self.coin.check_live(self.id, &self.state.script_public_key()?)
    }

    /// The controller after the transaction `tx` that spent it and leaves it holding `next`: its
    /// successor is the one output bound to its input under its covenant ID, wherever it stands.
    pub fn successor(&self, next: &C, tx: &Transaction) -> Result<Self> {
        let coin = self.coin.successor(tx, self.id)?;
        Ok(Live { id: self.id, coin, state: next.clone() })
    }
}

/// One live output of a policy.
impl<P: Policy> Live<P> {
    /// This policy on a spend's path, taken through `call`. Refused if [`Live::check`] refuses the
    /// output, if [`Controller::check`] refuses what the policy holds afterwards, and for a call
    /// that its crate refuses.
    pub fn call(&self, call: P::Call) -> Result<PolicyCall> {
        self.check()?;
        let next = self.state.next_state(&call);
        next.check(self.id)?;
        PolicyCall::new(self, &call, &next)
    }
}
