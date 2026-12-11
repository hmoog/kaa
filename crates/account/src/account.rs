//! The account: what it holds, its script and witnesses, the check of its
//! opening, and the checks of a transaction that spends it.

use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, UtxoEntry},
};
use kaspa_txscript::{
    EngineFlags,
    opcodes::codes::{OpData32, OpFalse},
    pay_to_script_hash_signature_script_with_flags,
};
use serde::{Deserialize, Serialize};

use crate::{Coin, Framework, Result, Word, genesis::verify_singleton_genesis};

/// What an account output holds: the covenant ID of its controller, and
/// nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountState {
    /// The controller. Whatever it approves, the account follows.
    pub controller: Word,
}

impl AccountState {
    pub fn naming(controller: Hash) -> Self {
        Self { controller: controller.as_bytes() }
    }

    /// Whether the state names an output. A script holds whatever 32 bytes
    /// it is given, and zero is the covenant ID of every ordinary coin. The
    /// account's script never lets an account come to name zero: naming
    /// zero next closes it.
    pub fn check(&self) -> Result<()> {
        if self.controller == [0; 32] {
            return Err("an account names a controller".into());
        }
        Ok(())
    }
}

/// The live output of one account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Account {
    /// Its covenant ID: the account ID.
    pub id: Hash,
    pub coin: Coin,
    pub state: AccountState,
}

impl Account {
    /// The P2SH script of an account holding `state`.
    pub fn script(framework: &Framework, state: &AccountState) -> Result<ScriptPublicKey> {
        Ok(framework.account().script(&state.controller))
    }

    /// The signature script that spends an account holding `state` and
    /// leaves it naming `next_controller`. It holds no secret: the account
    /// only looks for the output it names.
    pub fn unlock(framework: &Framework, state: &AccountState, next_controller: Word) -> Result<Vec<u8>> {
        let redeem = framework.account().redeem(&state.controller);
        let args = [&[OpData32][..], &next_controller[..]].concat();
        Ok(pay_to_script_hash_signature_script_with_flags(redeem, args, EngineFlags::default())?)
    }

    /// The signature script that spends an account holding `state` for the
    /// last time: it names zero next, and the account closes. It does not
    /// come back, and its value goes wherever its controller approves.
    pub fn unlock_closing(framework: &Framework, state: &AccountState) -> Result<Vec<u8>> {
        let redeem = framework.account().redeem(&state.controller);
        Ok(pay_to_script_hash_signature_script_with_flags(redeem, vec![OpFalse], EngineFlags::default())?)
    }

    /// Verify the singleton account in an accepted funding transaction and
    /// return it with its account ID.
    ///
    /// The output must hold the account script with `state`. Verify the
    /// controller it names first, with its own crate's check: an account is
    /// exactly as sound as the output it names.
    ///
    /// The caller must separately establish that the transaction was
    /// accepted on the intended network, and must pin the returned account
    /// ID. Anyone can fund another genuine account that names the same
    /// controller.
    pub fn verify_genesis(tx: &Transaction, framework: &Framework, state: &AccountState) -> Result<Account> {
        state.check()?;
        let (id, coin) = verify_singleton_genesis(tx, &Self::script(framework, state)?, "account")?;
        Ok(Account { id, coin, state: *state })
    }

    /// Whether this is the live account output it claims to be.
    pub fn check(&self, framework: &Framework) -> Result<()> {
        let utxo = &self.coin.utxo;
        if utxo.covenant_id != Some(self.id) || self.id == Hash::default() {
            return Err("account UTXO does not carry the account ID".into());
        }
        if utxo.script_public_key != Self::script(framework, &self.state)? {
            return Err("account UTXO does not hold the stated controller".into());
        }
        Ok(())
    }

    /// Whether the account stands at input `index` of `tx`. A controller
    /// whose witness says where its account stands, as the
    /// one-time-signature sigscheme's does, needs this to hold.
    pub fn check_input(&self, tx: &Transaction, index: usize) -> Result<()> {
        if tx.inputs.get(index).map(|input| input.previous_outpoint) != Some(self.coin.outpoint) {
            return Err(format!("the witness points at input {index}, and the account it acts for is not there").into());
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
    pub fn check_paired(tx: &Transaction, entries: &[UtxoEntry], accounts: &[&Account]) -> Result<Vec<usize>> {
        check_entries(tx, entries)?;
        for (at, account) in accounts.iter().enumerate() {
            if accounts[..at].iter().any(|other| other.state.controller == account.state.controller) {
                return Err("two accounts in one transaction name one controller".into());
            }
        }
        let mut indexes = Vec::with_capacity(accounts.len());
        for account in accounts {
            let mut spent = tx.inputs.iter().enumerate().filter(|(_, input)| input.previous_outpoint == account.coin.outpoint);
            let index = match (spent.next(), spent.next()) {
                (Some((index, _)), None) => index,
                (None, _) => return Err("the account is not an input of this transaction".into()),
                (Some(_), Some(_)) => return Err("the account is spent twice".into()),
            };
            let named = Hash::from_bytes(account.state.controller);
            if entries.get(index + 1).and_then(|entry| entry.covenant_id) != Some(named) {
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
    pub fn check_closed(&self, tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<()> {
        check_entries(tx, entries)?;
        self.check_input(tx, index)?;
        let named = Hash::from_bytes(self.state.controller);
        if entries.get(index + 1).and_then(|entry| entry.covenant_id) != Some(named) {
            return Err(format!("the input right after the account at input {index} is not the controller it names").into());
        }
        if tx.outputs.iter().any(|output| output.covenant.is_some_and(|binding| binding.covenant_id == self.id)) {
            return Err("a closed account does not come back, and an output carries its ID".into());
        }
        Ok(())
    }

    /// The state the account holds after a transaction that points it at
    /// `next_controller`, or leaves it as it is.
    ///
    /// The script would accept the account's own ID. An account that names
    /// itself can never be spent again, so this refuses it, and zero.
    pub fn next(&self, next_controller: Option<Hash>) -> Result<AccountState> {
        let Some(next) = next_controller else {
            return Ok(self.state);
        };
        if next == self.id {
            return Err("an account does not name itself".into());
        }
        let state = AccountState::naming(next);
        state.check()?;
        Ok(state)
    }

    /// The account after a transaction that spent it at input `index` and
    /// leaves it holding `next`: its successor is the output bound to that
    /// input, wherever it stands.
    pub fn successor(&self, next: &AccountState, tx: &Transaction, index: usize) -> Result<Account> {
        Ok(Account { id: self.id, coin: Coin::continued(tx, index, self.id, "account")?, state: *next })
    }
}

/// Whether `entries` are the UTXO entries of `tx`, one per input.
fn check_entries(tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
    if entries.len() != tx.inputs.len() {
        return Err("every input needs its UTXO entry, in input order".into());
    }
    Ok(())
}
