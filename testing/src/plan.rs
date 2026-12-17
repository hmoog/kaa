//! A transaction made of one spend.

use std::ops::{Deref, DerefMut};

use argent_runtime::TxContext;
use kaa_devkit_argent::{AccountCoinExt, Kit, SigScheme, Spend, kcc20::Transfer};
use kaa_devkit_wallet::{AccountCoin, Coin, Policy, Result, TransactionExt, Word};
use kaspa_consensus_core::{
    Hash,
    constants::TX_VERSION_TOCCATA,
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{
        CovenantBinding, Transaction, TransactionInput, TransactionOutpoint, TransactionOutput,
        UtxoEntry,
    },
};

/// A transaction made of one [`Spend`] and nothing else: the spend, the outputs the caller adds,
/// the lock time and the order of the outputs. It derefs to the spend.
///
/// The inputs are the spend's, in its order. The outputs are the successors of the spend, each in
/// the order of its input, then `outputs`, then the token outputs, unless `output_order` says
/// otherwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan<S: SigScheme> {
    /// The spend.
    pub spend: Spend<S>,
    /// The outputs after the signing controller's successor, in order.
    pub outputs: Vec<TransactionOutput>,
    /// The transaction's lock time.
    pub lock_time: u64,
    /// The order of the outputs, if not the plan's own. Empty for the plan's order. Otherwise a
    /// permutation of it: output `p` of the transaction is output `output_order[p]` of the plan's
    /// order.
    pub output_order: Vec<usize>,
}

impl<S: SigScheme> Deref for Plan<S> {
    type Target = Spend<S>;

    fn deref(&self) -> &Spend<S> {
        &self.spend
    }
}

impl<S: SigScheme> DerefMut for Plan<S> {
    fn deref_mut(&mut self) -> &mut Spend<S> {
        &mut self.spend
    }
}

impl<S: SigScheme> From<Spend<S>> for Plan<S> {
    fn from(spend: Spend<S>) -> Self {
        Self::new(spend)
    }
}

impl<S: SigScheme> Plan<S> {
    /// A transaction of `spend` alone, with no further output and lock time zero.
    pub fn new(spend: Spend<S>) -> Self {
        Self { spend, outputs: vec![], lock_time: 0, output_order: vec![] }
    }

    /// The outputs after the signing controller's successor, in order.
    pub fn outputs(mut self, outputs: Vec<TransactionOutput>) -> Self {
        self.outputs = outputs;
        self
    }

    /// The transaction's lock time.
    pub fn lock_time(mut self, lock_time: u64) -> Self {
        self.lock_time = lock_time;
        self
    }

    /// The order of the outputs: see [`Plan::output_order`].
    pub fn output_order(mut self, order: Vec<usize>) -> Self {
        self.output_order = order;
        self
    }

    /// The plan with another account.
    pub fn account(mut self, account: AccountCoin) -> Self {
        self.spend.account = account;
        self
    }

    /// The plan with another path.
    pub fn path(mut self, path: Vec<Policy>) -> Self {
        self.spend.path = path;
        self
    }

    /// The plan with another signing controller.
    pub fn signer(mut self, signer: S) -> Self {
        self.spend.signer = signer;
        self
    }

    /// The plan with another state for the signing controller afterwards.
    pub fn next(mut self, next: S::State) -> Self {
        self.spend.next = next;
        self
    }

    /// The plan with another controller for the account to name afterwards.
    pub fn next_controller(mut self, next_controller: Option<Hash>) -> Self {
        self.spend.next_controller = next_controller;
        self
    }

    /// The plan with the account closing, or not.
    pub fn close(mut self, close: bool) -> Self {
        self.spend.close = close;
        self
    }

    /// The plan with other coins.
    pub fn coins(mut self, coins: Vec<Coin>) -> Self {
        self.spend.coins = coins;
        self
    }

    /// The plan with other token transfers.
    pub fn transfers(mut self, transfers: Vec<Transfer>) -> Self {
        self.spend.transfers = transfers;
        self
    }

    /// Where the account stands: input 0.
    pub fn account_index(&self) -> usize {
        self.index_of(&self.spend.account.coin.outpoint)
    }

    /// Where each policy of the path stands, in the order of the path.
    pub fn policy_indexes(&self) -> Vec<usize> {
        self.spend.path.iter().map(|policy| self.index_of(&policy.coin.outpoint)).collect()
    }

    /// Where the signing controller stands: behind the account and every policy.
    pub fn signer_index(&self) -> usize {
        self.spend.path.len() + 1
    }

    /// The first input after the account, the path and the signing controller.
    pub fn first_free(&self) -> usize {
        self.signer_index() + 1
    }

    /// The first output after the successors in the plan's order: [`Plan::first_free`], or one less
    /// when the spend closes the account, which has no successor.
    pub fn first_output(&self) -> usize {
        self.first_free() - usize::from(self.spend.close)
    }

    /// How many outputs the transaction has.
    pub fn output_count(&self) -> usize {
        self.first_output()
            + self.outputs.len()
            + self.spend.transfers.iter().map(|transfer| transfer.outputs.len()).sum::<usize>()
    }

    /// Where output `at` of the plan's order stands in the transaction: at `at`, unless
    /// [`Plan::output_order`] moves it.
    pub fn output_index(&self, at: usize) -> Result<usize> {
        if at >= self.output_count() {
            return Err(format!(
                "the plan makes {} outputs, and output {at} is not one of them",
                self.output_count()
            )
            .into());
        }
        match self.output_order.is_empty() {
            true => Ok(at),
            false => self
                .output_order
                .iter()
                .position(|placed| *placed == at)
                .ok_or_else(|| "the order of the outputs does not hold every output".into()),
        }
    }

    /// The spent UTXO entries in input order.
    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.spend.inputs().into_iter().map(|coin| coin.utxo.clone()).collect()
    }

    /// The input that spends `outpoint`.
    fn index_of(&self, outpoint: &TransactionOutpoint) -> usize {
        self.spend
            .inputs()
            .iter()
            .position(|coin| coin.outpoint == *outpoint)
            .expect("the spend spends it")
    }

    /// `outputs`, in the plan's order, put in [`Plan::output_order`].
    fn ordered<T>(&self, outputs: Vec<T>) -> Result<Vec<T>> {
        if self.output_order.is_empty() {
            return Ok(outputs);
        }

        // The order holds every output of the plan once.
        let mut order = self.output_order.clone();
        order.sort_unstable();
        if order != (0..outputs.len()).collect::<Vec<_>>() {
            return Err(format!(
                "the order of the outputs is no order of the plan's {} outputs: each must stand once",
                outputs.len()
            )
            .into());
        }

        // Each output goes where the order puts it.
        let mut slots: Vec<Option<T>> = outputs.into_iter().map(Some).collect();
        Ok(self
            .output_order
            .iter()
            .map(|at| slots[*at].take().expect("checked to be an order"))
            .collect())
    }

    /// The transaction without witnesses, compute budgets or storage mass, laid out by hand and
    /// with no check of the spend: what the engine's signing hash covers.
    pub fn unsigned(&self, kit: &Kit<'_>) -> Result<Transaction> {
        let spend = &self.spend;
        let coins = spend.inputs();

        // The successors of the account and of each policy, bound to their inputs.
        let mut outputs = Vec::new();
        for (index, coin) in coins.iter().take(self.signer_index()).enumerate() {
            if coin.outpoint == spend.account.coin.outpoint {
                if !spend.close {
                    outputs.push(spend.account.successor_output(&spend.next_account()?, index));
                }
                continue;
            }
            let policy = spend
                .path
                .iter()
                .find(|policy| policy.coin.outpoint == coin.outpoint)
                .ok_or("an input before the signing controller is no policy of the path")?;
            outputs.push(policy.successor_output(index));
        }

        // The signing controller's successor.
        let signer = spend.signer.coin();
        outputs.push(TransactionOutput {
            value: signer.utxo.amount,
            script_public_key: S::script(kit, &spend.next)?,
            covenant: Some(CovenantBinding::new(
                u16::try_from(self.signer_index())?,
                spend.signer.id(),
            )),
        });

        // The plan's outputs, then the token outputs of each transfer.
        outputs.extend(self.outputs.iter().cloned());
        let mut leader = self.first_free() + spend.coins.len();
        for transfer in &spend.transfers {
            outputs.extend(transfer.created(kit, leader)?);
            leader += transfer.inputs.len();
        }

        // The inputs, without witnesses or compute budgets.
        let inputs = coins
            .into_iter()
            .map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0))
            .collect();
        Ok(Transaction::new(
            TX_VERSION_TOCCATA,
            inputs,
            self.ordered(outputs)?,
            self.lock_time,
            SUBNETWORK_ID_NATIVE,
            0,
            vec![],
        ))
    }

    /// The transaction as an Argent context: the spend appended to an empty context
    /// ([`Spend::append`]) with the signing function `sign`, and the plan's outputs laid in.
    pub fn context<'a>(
        &self,
        kit: &'a Kit<'_>,
        sign: impl Fn(&S::Message) -> Result<S::Signature> + 'a,
    ) -> Result<TxContext<'a>>
    where
        Spend<S>: 'a,
    {
        let mut context =
            self.spend.append(TxContext::new().lock_time(self.lock_time), kit, sign)?;

        // The plan's outputs, laid in after the successors.
        let added = self
            .outputs
            .iter()
            .fold(TxContext::new(), |added, output| {
                added.output(output.script_public_key.clone(), output.covenant, output.value)
            })
            .outputs;
        let at = self.first_output();
        context.outputs.splice(at..at, added);

        // Every output, in the order the plan gives.
        context.outputs = self.ordered(std::mem::take(&mut context.outputs))?;
        Ok(context)
    }

    /// What the signing controller's key signs for the spend in this transaction, after every check
    /// of the spend and of the transaction ([`Spend::message`]).
    pub fn message(&self, kit: &Kit<'_>) -> Result<S::Message>
    where
        Spend<S>: 'static,
    {
        let context = self.context(kit, |_| Err("the message is asked for, not signed".into()))?;
        self.spend.message(kit, &context)
    }

    /// The engine's signing hash of the signing controller's input, hash type "all", after every
    /// check of the spend and of the transaction: what a signature over this plan covers.
    pub fn signing_hash(&self, kit: &Kit<'_>) -> Result<Word>
    where
        Spend<S>: 'static,
    {
        self.message(kit)?;
        self.unsigned(kit)?.signing_hash(&self.entries(), self.signer_index())
    }

    /// Build the transaction with [`Kit::assemble`], signing with `sign` after every check of the
    /// spend and of the transaction.
    pub fn assemble_with(
        &self,
        kit: &Kit<'_>,
        sign: impl Fn(&S::Message) -> Result<S::Signature>,
    ) -> Result<Transaction>
    where
        Spend<S>: 'static,
    {
        kit.assemble(&self.context(kit, sign)?)
    }

    /// As [`Plan::assemble_with`], and require what a node's mempool would ([`Kit::prove`]).
    pub fn prove_with(
        &self,
        kit: &Kit<'_>,
        sign: impl Fn(&S::Message) -> Result<S::Signature>,
    ) -> Result<Transaction>
    where
        Spend<S>: 'static,
    {
        kit.prove(&self.context(kit, sign)?)
    }

    /// Build the transaction with `signature`, whatever it was made over ([`Plan::assemble_with`]).
    pub fn assemble(&self, kit: &Kit<'_>, signature: &S::Signature) -> Result<Transaction>
    where
        Spend<S>: 'static,
        S::Signature: Clone,
    {
        self.assemble_with(kit, |_| Ok(signature.clone()))
    }

    /// Build the transaction with `signature` and require what a node's mempool would
    /// ([`Plan::prove_with`]).
    pub fn prove(&self, kit: &Kit<'_>, signature: &S::Signature) -> Result<Transaction>
    where
        Spend<S>: 'static,
        S::Signature: Clone,
    {
        self.prove_with(kit, |_| Ok(signature.clone()))
    }
}
