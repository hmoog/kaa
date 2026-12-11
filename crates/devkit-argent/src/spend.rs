//! One transaction of an account, signed by a sigscheme: the spend builder
//! every signing library of this workspace shares.
//!
//! A [`Spend`] is started from the account ([`AccountExt::spend`]) with the
//! sigscheme that signs and what that sigscheme holds afterwards. The
//! caller adds the policies between the account and the sigscheme, the
//! repair switch, further accounts the same signature covers, the coins,
//! the outputs, the token transfers and the lock time, and finishes it into
//! an unsigned transaction, a signing hash, a message to sign, a signed and
//! assembled transaction, or a proven one. Every check of the library runs
//! before a signing hash leaves the builder, so before anything is signed:
//! a signing library signs only a transaction in which every account among
//! the inputs is one the caller named.
//!
//! What differs from one sigscheme to another is small, and is the
//! [`SigScheme`] trait: what its key signs, given the engine's signing hash
//! of its input, the arguments of its witness, and what it refuses beyond
//! the checks here. A sigscheme whose key the caller holds directly
//! implements [`Signer`] as well, and a spend then signs with it.

use std::fmt::Debug;

use argent_runtime::{ArgValue, EntryCall, TxContext};
use kaspa_consensus_core::{
    Hash,
    constants::{MAX_SOMPI, TX_VERSION_TOCCATA},
    hashing::{
        sighash::{SigHashReusedValuesUnsync, calc_schnorr_signature_hash},
        sighash_type::SIG_HASH_ALL,
    },
    subnets::SUBNETWORK_ID_NATIVE,
    tx::{CovenantBinding, PopulatedTransaction, Transaction, TransactionInput, TransactionOutput, UtxoEntry},
};
use kaspa_txscript::{covenants::CovenantsContext, is_unspendable};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use kaa_account::{Account, AccountState, Coin, Result, Word};

use crate::{
    AccountExt, Controller, Kit, Output, Policy,
    engine::{check_relay, commit_storage_mass},
    kcc20::{self, Transfer},
};

/// The engine's signing hash of input `index` of `tx`, with hash type
/// "all": what `OpCheckSig` checks a signature against.
/// `calc_schnorr_signature_hash` of kaspa-consensus-core with
/// `SIG_HASH_ALL`. `entries` are the spent UTXOs in input order.
///
/// It does not cover the witnesses, the committed compute budgets or the
/// storage mass, so it can be taken before they are set. It stays a
/// function: it is a hash of a transaction, which is not defined in this
/// crate, and it signs nothing.
pub fn signing_hash(tx: &Transaction, entries: &[UtxoEntry], index: usize) -> Result<Word> {
    if tx.inputs.len() != entries.len() || index >= entries.len() {
        return Err("one spent UTXO entry is required per input".into());
    }
    let reused = SigHashReusedValuesUnsync::new();
    Ok(calc_schnorr_signature_hash(&PopulatedTransaction::new(tx, entries.to_vec()), index, SIG_HASH_ALL, &reused).as_bytes())
}

/// Sompi the inputs of `tx` hold beyond its outputs: the miner's fee.
/// Refused for a transaction no node would accept: an outpoint spent
/// twice, an amount out of range, or outputs beyond the inputs. It stays a
/// function for the reason [`signing_hash`] does.
pub fn fee(tx: &Transaction, entries: &[UtxoEntry]) -> Result<u64> {
    fn total(values: impl Iterator<Item = u64>) -> Result<u64> {
        let mut sum = 0u64;
        for value in values {
            if value == 0 || value > MAX_SOMPI {
                return Err("an amount is zero or exceeds the Kaspa supply".into());
            }
            sum = sum.checked_add(value).filter(|sum| *sum <= MAX_SOMPI).ok_or("an amount is zero or exceeds the Kaspa supply")?;
        }
        Ok(sum)
    }
    if tx.inputs.len() != entries.len() {
        return Err("one spent UTXO entry is required per input".into());
    }
    for (index, input) in tx.inputs.iter().enumerate() {
        if tx.inputs[..index].iter().any(|earlier| earlier.previous_outpoint == input.previous_outpoint) {
            return Err(format!("outpoint {} appears twice", input.previous_outpoint).into());
        }
    }
    let spent = total(entries.iter().map(|entry| entry.amount))?;
    let created = total(tx.outputs.iter().map(|output| output.value))?;
    spent.checked_sub(created).ok_or_else(|| "outputs exceed inputs".into())
}

/// The transaction being assembled is not the one whose signing hash was
/// signed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransactionChanged;

impl std::fmt::Display for TransactionChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the transaction differs from the one signed")
    }
}

impl std::error::Error for TransactionChanged {}

/// The engine's signing hash of the sigscheme's input in a spend that
/// passed every check of [`Spend`]. Only a spend makes one, so a library
/// that signs nothing but this signs nothing the builder has not checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SigningHash(Word);

impl SigningHash {
    /// The 32 bytes a signature is made over.
    pub fn bytes(&self) -> Word {
        self.0
    }
}

/// A controller that checks a signature and names no other controller,
/// and signs a spend: the one the account's path ends in. Its crate says what its key signs, what its
/// witness carries, and what it refuses beyond the builder's own checks.
pub trait SigScheme: Controller + Clone + Debug + PartialEq + Eq + Serialize + DeserializeOwned {
    /// What its key signs for a spend.
    type Message;

    /// What its witness carries of a signature.
    type Signature;

    /// The entry of its script that a spend calls.
    const ENTRY: &'static str;

    /// What the sigscheme refuses in `spend` beyond what the builder
    /// checks: its own successor, and inputs its key cannot afford. The
    /// builder runs it before anything is signed.
    fn check_spend(spend: &Spend<Self>, kit: &Kit<'_>) -> Result<()>;

    /// What its key signs for `spend`, whose signing hash is `m`.
    fn message(spend: &Spend<Self>, m: SigningHash) -> Result<Self::Message>;

    /// The arguments of [`SigScheme::ENTRY`] for `spend`, carrying
    /// `signature` over the message whose signing hash is `m`.
    fn arguments(spend: &Spend<Self>, signature: &Self::Signature, m: Word) -> Result<Vec<ArgValue>>;
}

/// A sigscheme whose key the caller holds and signs with directly. The
/// one-time-signature sigscheme is none: its keys sign through a journal
/// that binds each key to one message.
pub trait Signer: SigScheme {
    /// The key, as the caller holds it.
    type Key: ?Sized;

    /// `message` signed by `key`.
    fn sign(key: &Self::Key, message: &Self::Message) -> Result<Self::Signature>;
}

/// One spend: the account, the controllers between it and the one that
/// signs, the controller that signs, what the account gives up, and every
/// output after the successors.
///
/// The inputs are, in this order: the account, the path, the signing
/// controller, the coins and then the token outputs. So the account is
/// input 0 and the controller it names input 1. A spend that changes a
/// policy of the path puts every later policy that comes back as it was in
/// front of the account instead, from input 0 on, in the order of the
/// path. A further account the caller names ([`Spend::beside`]) stands
/// right before the policy it names, and its coins follow the spend's own.
///
/// In the builder's own order of outputs every successor stands at the
/// output with the index of its input, then come `outputs`, then the token
/// outputs. [`Spend::output_order`] puts them in any other order. A
/// successor is bound to its input wherever it stands, and every script of
/// this workspace finds it there.
///
/// The signature covers the whole transaction. So the builder refuses
/// every transaction with an account among its inputs that the caller
/// did not name: the spend's own account, or one in [`Spend::beside`].
///
/// The fields are public, so that a journal can store a spend and read it
/// back. The methods named after them set them one by one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound = "")]
pub struct Spend<S: SigScheme> {
    pub account: Account,
    /// The controllers between the account and the one that signs. The
    /// account names the first, each is meant to name the next, and the
    /// last to name `signer`. Empty when the account names `signer`
    /// itself.
    ///
    /// The account's script puts the first right after the account. A
    /// later policy that comes back as it was may require that the input
    /// right before it comes back with the script it had, as the spend path
    /// of kaa-policy-recovery does. In a spend that changes no policy
    /// every input before it does. In one that changes a policy, every such
    /// policy stands in front of the account, at input 0 or right after
    /// another such policy. [`Spend::policy_indexes`] says where each one
    /// stands.
    ///
    /// The library of the sigscheme does not know their scripts. The crate
    /// of each makes its policy, and says what the policy asks for and names
    /// ([`Policy::asks_for`], [`Policy::names`]) as far as it knows: the
    /// builder reads that, and whether a policy comes back as it was (see
    /// `repair`). A policy's script passes wherever the output it names is
    /// among the inputs, whether or not the account leads to it.
    #[serde(default)]
    pub path: Vec<Policy>,
    /// Whether a policy may come back under another script than it has. A
    /// policy that comes back as it was leaves its controller exactly as
    /// the transaction found it, so a spend without this changes no
    /// controller but the one that signs, and the account only as
    /// `next_controller` says. A policy that changes what its controller
    /// holds is a repair, of this account's controller or of somebody
    /// else's that names `signer`, and the key signs for it only when
    /// the spend says so.
    #[serde(default)]
    pub repair: bool,
    /// The controller that signs.
    pub signer: S,
    /// What the signing controller holds afterwards.
    pub next: S::State,
    /// The controller the account names afterwards. `None` leaves the
    /// account as it is. Whether another one is allowed is up to the path:
    /// the signature covers the account's successor either way.
    #[serde(default)]
    pub next_controller: Option<Hash>,
    /// Whether the spend closes the account: it names zero next, is spent
    /// for the last time and does not come back. Its value goes wherever
    /// the signature sends it, like everything else the spend takes. The
    /// account then has no successor, and every output after it in the
    /// builder's order stands one place earlier. Coins paid to its address
    /// afterwards, and tokens it still holds, are released by nothing.
    #[serde(default)]
    pub close: bool,
    /// The inputs after the signing controller, in order. The account's
    /// coins at the address, each with sequence zero.
    #[serde(default)]
    pub coins: Vec<Coin>,
    /// The outputs after the signing controller's successor, in order.
    #[serde(default)]
    pub outputs: Vec<Output>,
    /// KCC-20 transfers of tokens the account holds, at most one per token.
    /// Their inputs follow the coins and their outputs follow `outputs`,
    /// and the signature covers them like every other input and output.
    #[serde(default)]
    pub transfers: Vec<Transfer>,
    #[serde(default)]
    pub lock_time: u64,
    /// Further accounts the caller names for this spend, each with what
    /// the spend does to it. Empty for a spend of one account.
    #[serde(default)]
    pub beside: Vec<Beside>,
    /// The order of the outputs, if not the builder's own. Empty for the
    /// builder's order: the successors, each at the index of its input,
    /// then `outputs`, then the token outputs. Otherwise a permutation of
    /// that order: output `p` of the transaction is output
    /// `output_order[p]` of the builder's order. So a caller puts its
    /// outputs before or between the successors. The outputs of one token
    /// transfer keep their order among themselves: the token's leader
    /// checks its next states in that order, and [`Spend::check`] refuses
    /// an order that changes it.
    #[serde(default)]
    pub output_order: Vec<usize>,
}

/// A further account the caller names for a spend. It stands in the
/// transaction right before the policy of the path it names, and the coins
/// at its address follow the spend's own. The key that signs signs for it
/// as well: one signature covers the whole transaction.
///
/// Name one when one key signs for several accounts at once: two accounts
/// whose controllers name one sigscheme, or an account whose controller
/// names the sigscheme for recovery and is repaired in a spend of
/// another account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beside {
    pub account: Account,
    /// The controller it names afterwards. `None` leaves it as it is.
    #[serde(default)]
    pub next_controller: Option<Hash>,
    /// The coins at its address the spend takes.
    #[serde(default)]
    pub coins: Vec<Coin>,
}

impl Beside {
    /// `account`, left as it is, with no coins.
    pub fn new(account: Account) -> Self {
        Self { account, next_controller: None, coins: vec![] }
    }

    /// The controller it names afterwards, if that changes.
    pub fn next_controller(mut self, next_controller: Option<Hash>) -> Self {
        self.next_controller = next_controller;
        self
    }

    /// The coins at its address the spend takes.
    pub fn coins(mut self, coins: Vec<Coin>) -> Self {
        self.coins = coins;
        self
    }

    /// What it holds after the spend.
    pub fn next(&self) -> Result<AccountState> {
        self.account.next(self.next_controller)
    }
}

/// What stands before the signing controller, in input order: the
/// spend's account, a further account, or a policy of the path, each by its
/// place in the spend.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Account,
    Beside(usize),
    Policy(usize),
}

impl<S: SigScheme> Spend<S> {
    /// A spend of `account` that `signer` signs and leaves holding `next`,
    /// with no path, no coins, no outputs, no transfers and lock time 0.
    /// [`AccountExt::spend`] starts the same.
    pub fn new(account: Account, signer: S, next: S::State) -> Self {
        Self {
            account,
            path: vec![],
            repair: false,
            signer,
            next,
            next_controller: None,
            close: false,
            coins: vec![],
            outputs: vec![],
            transfers: vec![],
            lock_time: 0,
            beside: vec![],
            output_order: vec![],
        }
    }

    /// The policies between the account and the signer.
    pub fn path(mut self, path: Vec<Policy>) -> Self {
        self.path = path;
        self
    }

    /// Whether a policy may come back changed.
    pub fn repair(mut self, repair: bool) -> Self {
        self.repair = repair;
        self
    }

    /// The controller the account names afterwards, if it changes.
    pub fn next_controller(mut self, next_controller: Option<Hash>) -> Self {
        self.next_controller = next_controller;
        self
    }

    /// Whether the spend closes the account.
    pub fn close(mut self, close: bool) -> Self {
        self.close = close;
        self
    }

    /// The coins at the account's address the spend takes.
    pub fn coins(mut self, coins: Vec<Coin>) -> Self {
        self.coins = coins;
        self
    }

    /// The outputs after the successors.
    pub fn outputs(mut self, outputs: Vec<Output>) -> Self {
        self.outputs = outputs;
        self
    }

    /// The KCC-20 transfers of the account's tokens.
    pub fn transfers(mut self, transfers: Vec<Transfer>) -> Self {
        self.transfers = transfers;
        self
    }

    /// The lock time.
    pub fn lock_time(mut self, lock_time: u64) -> Self {
        self.lock_time = lock_time;
        self
    }

    /// The further accounts the caller names for this spend.
    pub fn beside(mut self, beside: Vec<Beside>) -> Self {
        self.beside = beside;
        self
    }

    /// The order of the outputs: output `p` of the transaction is output
    /// `order[p]` of the builder's own order. Empty for the builder's
    /// order.
    pub fn output_order(mut self, order: Vec<usize>) -> Self {
        self.output_order = order;
        self
    }

    // -----------------------------------------------------------------------
    // Where everything stands
    // -----------------------------------------------------------------------

    /// Whether policy `at` of the path stands in front of the account: in a
    /// spend that changes a policy, every policy after the first that comes
    /// back as it was.
    fn leads(&self, at: usize, policy: &Policy) -> bool {
        at > 0 && !policy.changed() && self.path.iter().any(Policy::changed)
    }

    /// What stands before the signing controller, in input order: the
    /// policies in front of the account, the account, the other policies. A
    /// further account stands right before the policy it names, and one
    /// that names no policy stands last, where [`Spend::check`] refuses it.
    fn parts(&self) -> Vec<Part> {
        let (mut front, mut behind) = (Vec::new(), Vec::new());
        let mut placed = vec![false; self.beside.len()];
        for (at, policy) in self.path.iter().enumerate() {
            let group = if self.leads(at, policy) { &mut front } else { &mut behind };
            for (other, beside) in self.beside.iter().enumerate() {
                if beside.account.state.controller == policy.id.as_bytes() && !placed[other] {
                    placed[other] = true;
                    group.push(Part::Beside(other));
                }
            }
            group.push(Part::Policy(at));
        }
        behind.extend((0..self.beside.len()).filter(|other| !placed[*other]).map(Part::Beside));
        front.push(Part::Account);
        front.extend(behind);
        front
    }

    fn index_of(&self, part: Part) -> usize {
        self.parts().iter().position(|placed| *placed == part).expect("every part has a place")
    }

    /// Where the account stands: behind the policies that stand in front
    /// of it. Input 0 unless the spend changes a policy and has a later
    /// policy that comes back as it was: a repair through a lower level.
    /// Its successor is bound to this input, and stands at the same index
    /// in the builder's order of outputs.
    pub fn account_index(&self) -> usize {
        self.index_of(Part::Account)
    }

    /// Where each policy of the path stands, in the order of the path. The
    /// policies in front of the account stand from input 0 on, the others
    /// from the input right after the account on, each group in the order
    /// of the path. Each successor is bound to its policy's input, and
    /// stands at the same index in the builder's order of outputs.
    pub fn policy_indexes(&self) -> Vec<usize> {
        (0..self.path.len()).map(|at| self.index_of(Part::Policy(at))).collect()
    }

    /// Where each further account stands, in the order of
    /// [`Spend::beside`]: right before the policy it names. Each successor
    /// is bound to its account's input, and stands at the same index in
    /// the builder's order of outputs.
    pub fn beside_indexes(&self) -> Vec<usize> {
        (0..self.beside.len()).map(|other| self.index_of(Part::Beside(other))).collect()
    }

    /// The policies in the order the transaction spends them, each with its
    /// input index.
    fn laid_out(&self) -> Vec<(usize, &Policy)> {
        let mut policies: Vec<(usize, &Policy)> = self.policy_indexes().into_iter().zip(&self.path).collect();
        policies.sort_by_key(|(index, _)| *index);
        policies
    }

    /// Where the signing controller stands: behind the accounts and every
    /// policy. Its successor is bound to this input, and stands at the same
    /// index in the builder's order of outputs.
    pub fn signer_index(&self) -> usize {
        self.path.len() + 1 + self.beside.len()
    }

    /// The first input after the accounts, the path and the signing
    /// controller, and the first output after their successors in the
    /// builder's order of outputs, unless the spend closes the account: see
    /// [`Spend::first_output`].
    pub fn first_free(&self) -> usize {
        self.signer_index() + 1
    }

    /// The first output after the successors in the builder's order of
    /// outputs: [`Spend::first_free`], or one less when the spend closes
    /// the account, which has no successor.
    pub fn first_output(&self) -> usize {
        self.first_free() - usize::from(self.close)
    }

    /// Where the token inputs sit, and the coin that stands for the
    /// account's address when a token is held there.
    fn token_layout(&self) -> kcc20::Layout {
        let first = self.first_free();
        let coins = self.coins.len() + self.beside.iter().map(|beside| beside.coins.len()).sum::<usize>();
        kcc20::Layout { first_input: first + coins, coin: (!self.coins.is_empty()).then_some(first) }
    }

    /// What the account holds after this spend. Refused for a spend that
    /// closes it: it holds nothing afterwards.
    pub fn account_next(&self) -> Result<AccountState> {
        if self.close {
            return Err("the spend closes the account: it holds nothing afterwards".into());
        }
        self.account.next(self.next_controller)
    }

    /// The account and the signing controller after this spend confirms in
    /// `tx`, each found by its binding to its input, wherever it stands.
    /// Refused for a spend that closes the account.
    /// The successor of policy `i` of the path is bound to input
    /// `policy_indexes()[i]`: [`Policy::successor`] finds it.
    pub fn successors(&self, tx: &Transaction) -> Result<(Account, S)> {
        Ok((
            self.account.successor(&self.account_next()?, tx, self.account_index())?,
            self.signer.successor(&self.next, tx, self.signer_index())?,
        ))
    }

    /// The further accounts after this spend confirms in `tx`, in the order
    /// of [`Spend::beside`].
    pub fn beside_successors(&self, tx: &Transaction) -> Result<Vec<Account>> {
        self.beside
            .iter()
            .zip(self.beside_indexes())
            .map(|(beside, index)| beside.account.successor(&beside.next()?, tx, index))
            .collect()
    }

    // -----------------------------------------------------------------------
    // Checks
    // -----------------------------------------------------------------------

    /// Check what a signer must know is true before it uses a key: the
    /// account and the signing controller are the live outputs they claim
    /// to be, the account names the first controller of the path, or the
    /// signing controller when there is no path, every policy carries its
    /// covenant ID, no controller stands twice, a policy that comes back
    /// changed is signed for only in a spend that says it is a repair,
    /// every account among the inputs is one the caller named, every policy
    /// is on an account's way to the signing controller, each further
    /// account names a policy of the path that no other account names, no
    /// account and no policy that changes names an account of the spend,
    /// every further input is a coin at the address or a token of an
    /// account of the spend, no output of the caller's continues the
    /// lineage of an input or pays to a script no transaction can spend,
    /// the token's own rules will accept each transfer, and the sigscheme
    /// has no objection of its own ([`SigScheme::check_spend`]).
    ///
    /// The scripts enforce part of this. The rest are mistakes a caller
    /// can make that the scripts accept: the repair switch, an account
    /// the caller did not name, a policy on no account's way, a name, an
    /// output nobody can spend. Checking here gives a signer a reason
    /// instead of a failed execution, or instead of a signature over more
    /// than it meant to sign.
    ///
    /// What a policy names and asks for is known here only as far as the
    /// policy's library says it ([`Policy::asks_for`], [`Policy::names`]).
    /// The policy's own script refuses a transaction without the output it
    /// asks for, and [`Spend::assemble`] runs it.
    pub fn check(&self, kit: &Kit<'_>) -> Result<()> {
        self.check_output_order()?;
        self.account.check(kit.framework())?;
        self.check_close()?;
        self.signer.check(kit)?;
        let mut seen = vec![self.account.id, self.signer.id()];
        for policy in &self.path {
            if policy.id == Hash::default() || policy.coin.utxo.covenant_id != Some(policy.id) {
                return Err("a policy of the path does not carry its covenant ID".into());
            }
            if seen.contains(&policy.id) {
                return Err("a controller stands in the transaction once".into());
            }
            if policy.changed() && !self.repair {
                return Err("a policy comes back changed, and the spend does not say it is a repair".into());
            }
            seen.push(policy.id);
        }
        let named = self.path.first().map_or(self.signer.id(), |policy| policy.id);
        if self.account.state.controller != named.as_bytes() {
            return Err(match self.path.is_empty() {
                true => "the account does not name this controller".into(),
                false => "the account does not name the first controller of the path".into(),
            });
        }
        self.check_beside(kit, &mut seen)?;
        self.check_no_other_account(kit)?;
        self.check_ways()?;
        self.check_names()?;
        self.check_outputs(kit)?;
        kit.framework().check_coins(self.account.id, &self.coins)?;
        for beside in &self.beside {
            kit.framework().check_coins(beside.account.id, &beside.coins)?;
        }
        Transfer::check_all(kit, self.account.id, &self.transfers, !self.coins.is_empty())?;
        S::check_spend(self, kit)
    }

    /// A spend that closes the account names no controller for it, and
    /// takes no path whose first policy keeps the account: that policy's
    /// script asks that the account come back as it was. Without a close,
    /// the account comes back naming a controller it may name.
    fn check_close(&self) -> Result<()> {
        if !self.close {
            return self.account_next().map(|_| ());
        }
        if self.next_controller.is_some() {
            return Err("a spend that closes the account names no controller for it".into());
        }
        if self.path.first().is_some_and(|policy| policy.holds_input_before) {
            return Err("the policy the account names keeps the account as it was, and this path cannot close it".into());
        }
        Ok(())
    }

    /// Each further account is the live account it claims to be, stands in
    /// the spend once, and names a policy of the path that no other account
    /// of the spend names.
    fn check_beside(&self, kit: &Kit<'_>, seen: &mut Vec<Hash>) -> Result<()> {
        let mut named = vec![Hash::from_bytes(self.account.state.controller)];
        for beside in &self.beside {
            beside.account.check(kit.framework())?;
            beside.next()?;
            if seen.contains(&beside.account.id) {
                return Err("an account stands in the spend once".into());
            }
            seen.push(beside.account.id);
            let controller = Hash::from_bytes(beside.account.state.controller);
            if !self.path.iter().any(|policy| policy.id == controller) {
                return Err("a further account names no policy of the path".into());
            }
            if named.contains(&controller) {
                return Err("two accounts in one transaction name one controller".into());
            }
            named.push(controller);
        }
        Ok(())
    }

    /// No policy is an account: an account among the inputs is signed for
    /// only when the caller names it, as the spend's account or in
    /// [`Spend::beside`]. An input is an account if it holds the account
    /// script naming a controller of the transaction, and an account that
    /// names none can never be spent beside it.
    fn check_no_other_account(&self, kit: &Kit<'_>) -> Result<()> {
        let controllers: Vec<Hash> = self.inputs().iter().filter_map(|coin| coin.utxo.covenant_id).collect();
        let scripts =
            controllers.iter().map(|id| Account::script(kit.framework(), &AccountState::naming(*id))).collect::<Result<Vec<_>>>()?;
        for (policy, index) in self.path.iter().zip(self.policy_indexes()) {
            if scripts.contains(&policy.coin.utxo.script_public_key) {
                return Err(format!("input {index} is an account, and the spend does not name it").into());
            }
        }
        Ok(())
    }

    /// Every policy is on an account's way to the signing controller: from
    /// the controller an account of the spend names, each policy leads to
    /// the one it asks for ([`Policy::asks_for`]), and the way ends at the
    /// signing controller or at a policy whose library does not say what it
    /// asks for. A policy that asks for a controller the spend does not
    /// hold is refused, and so is a policy that no way passes: it would
    /// change a controller that no account of the spend leads to.
    fn check_ways(&self) -> Result<()> {
        let indexes = self.policy_indexes();
        let mut reached = vec![false; self.path.len()];
        let starts = std::iter::once(&self.account).chain(self.beside.iter().map(|beside| &beside.account));
        for start in starts {
            let mut at = self.path.iter().position(|policy| policy.id.as_bytes() == start.state.controller);
            let mut walked = 0;
            while let Some(here) = at {
                if walked > self.path.len() {
                    return Err("the way from an account to the signing controller goes round in a circle".into());
                }
                walked += 1;
                reached[here] = true;
                let Some(next) = self.path[here].asks_for else { break };
                if next == self.signer.id() {
                    break;
                }
                at = self.path.iter().position(|policy| policy.id == next);
                if at.is_none() {
                    return Err(format!("the policy at input {} asks for a controller this spend does not hold", indexes[here]).into());
                }
            }
        }
        if let Some(at) = reached.iter().position(|reached| !reached) {
            return Err(format!("the policy at input {} is on no account's way to the signing controller", indexes[at]).into());
        }
        Ok(())
    }

    /// No policy that comes back changed names an account of the spend
    /// ([`Policy::names`]), and no account comes back naming another
    /// account of the spend. A controller that names the account it
    /// serves asks for that account where it asks for a controller, and
    /// the account is always among the inputs when it is spent: the path
    /// that names it is open to anybody. An account that names an account
    /// asks for it at the input right after it, where only its own
    /// controller can stand.
    fn check_names(&self) -> Result<()> {
        let accounts: Vec<Hash> = std::iter::once(self.account.id).chain(self.beside.iter().map(|beside| beside.account.id)).collect();
        let own = if self.close { None } else { Some(self.account_next()?) };
        let next = own.into_iter().chain(self.beside.iter().map(Beside::next).collect::<Result<Vec<_>>>()?);
        for state in next {
            if accounts.iter().any(|id| id.as_bytes() == state.controller) {
                return Err("an account comes back naming an account of the spend".into());
            }
        }
        for (policy, index) in self.path.iter().zip(self.policy_indexes()) {
            if policy.changed() && policy.names.iter().any(|name| accounts.contains(name)) {
                return Err(format!("the policy at input {index} comes back naming an account of the spend").into());
            }
        }
        Ok(())
    }

    /// No output of the caller's continues the lineage of an input of the
    /// spend: the builder makes every successor itself, and a second
    /// output of a lineage is refused by the scripts that keep their
    /// lineage one output. And none pays to a script that no transaction
    /// can spend: one the script engine's `is_unspendable` names, or the
    /// receive script of account ID zero, which no account has.
    fn check_outputs(&self, kit: &Kit<'_>) -> Result<()> {
        let lineages: Vec<Hash> = self.inputs().iter().filter_map(|coin| coin.utxo.covenant_id).collect();
        let nobody = kit.framework().address().script(&[0u8; 32]);
        for output in &self.outputs {
            if output.covenant.is_some_and(|binding| lineages.contains(&binding.covenant_id)) {
                return Err("an output continues the lineage of an input: the builder makes every successor itself".into());
            }
            let burnt = output.script.version() == 0
                && is_unspendable::<PopulatedTransaction<'_>, SigHashReusedValuesUnsync>(output.script.script());
            if burnt || output.script == nobody {
                return Err("an output pays to a script that no transaction can spend".into());
            }
        }
        Ok(())
    }

    /// Check the laid-out transaction before anything is signed: its
    /// covenant bindings are what the engine accepts, each account is
    /// followed by the controller it names and comes back as one output
    /// bound to it ([`Account::check_paired`]), each account stands where
    /// the builder says ([`Account::check_input`]), and each policy stands
    /// where its script asks ([`Policy::check_laid_in`]). The engine and
    /// the scripts refuse the rest anyway; this gives a reason instead.
    ///
    /// The bindings: every bound output continues the covenant of the
    /// input that authorizes it, or starts a covenant under the ID the
    /// engine derives from that input's outpoint and the outputs it starts,
    /// where they stand. So a caller's output that starts a covenant under
    /// an ID made for another place, as [`Spend::output_order`] can move
    /// it, is refused here.
    fn check_layout(&self, tx: &Transaction, entries: &[UtxoEntry]) -> Result<()> {
        CovenantsContext::from_tx(&PopulatedTransaction::new(tx, entries.to_vec()))
            .map_err(|error| format!("the engine refuses the covenant bindings of the outputs: {error}"))?;
        let own = (!self.close).then_some(&self.account);
        let accounts: Vec<&Account> = own.into_iter().chain(self.beside.iter().map(|beside| &beside.account)).collect();
        Account::check_paired(tx, entries, &accounts)?;
        match self.close {
            true => self.account.check_closed(tx, entries, self.account_index())?,
            false => self.account.check_input(tx, self.account_index())?,
        }
        for (beside, index) in self.beside.iter().zip(self.beside_indexes()) {
            beside.account.check_input(tx, index)?;
        }
        for (index, policy) in self.laid_out() {
            policy.check_laid_in(tx, entries, index)?;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // The transaction
    // -----------------------------------------------------------------------

    /// Every input in order: what stands before the signing controller,
    /// the signing controller, the coins of the spend's account, those of
    /// each further account, then the token outputs the transfers spend.
    fn inputs(&self) -> Vec<&Coin> {
        let mut coins: Vec<&Coin> = self
            .parts()
            .into_iter()
            .map(|part| match part {
                Part::Account => &self.account.coin,
                Part::Beside(other) => &self.beside[other].account.coin,
                Part::Policy(at) => &self.path[at].coin,
            })
            .collect();
        coins.push(self.signer.coin());
        coins.extend(&self.coins);
        coins.extend(self.beside.iter().flat_map(|beside| &beside.coins));
        coins.extend(Transfer::coins(&self.transfers));
        coins
    }

    /// The spent UTXO entries in input order.
    pub fn entries(&self) -> Vec<UtxoEntry> {
        self.inputs().into_iter().map(|coin| coin.utxo.clone()).collect()
    }

    /// The signing controller's successor, as the signature commits to it.
    fn signer_created(&self, kit: &Kit<'_>) -> Result<Output> {
        Ok(Output {
            value: self.signer.coin().utxo.amount,
            script: S::script(kit, &self.next)?,
            covenant: Some(CovenantBinding::new(self.signer_index() as u16, self.signer.id())),
        })
    }

    /// How many outputs the spend makes: a successor for each input before
    /// the coins but an account that closes, `outputs` and the token
    /// outputs.
    pub fn output_count(&self) -> usize {
        self.first_output() + self.outputs.len() + self.transfers.iter().map(|transfer| transfer.outputs.len()).sum::<usize>()
    }

    /// Where output `at` of the builder's order stands in the transaction:
    /// at `at`, unless [`Spend::output_order`] moves it.
    pub fn output_index(&self, at: usize) -> Result<usize> {
        self.check_output_order()?;
        if at >= self.output_count() {
            return Err(format!("the spend makes {} outputs, and output {at} is not one of them", self.output_count()).into());
        }
        Ok(match self.output_order.is_empty() {
            true => at,
            false => self.output_order.iter().position(|placed| *placed == at).expect("a permutation holds every output"),
        })
    }

    /// The order of the outputs is the builder's, or a permutation of it
    /// that keeps the outputs of each token transfer in their order.
    fn check_output_order(&self) -> Result<()> {
        if self.output_order.is_empty() {
            return Ok(());
        }
        let count = self.output_count();
        if self.output_order.len() != count {
            return Err(
                format!("the order of the outputs names {} outputs, and the spend makes {count}", self.output_order.len()).into()
            );
        }
        let mut seen = vec![false; count];
        for &at in &self.output_order {
            if at >= count || seen[at] {
                return Err(
                    format!("the order of the outputs is no order of the spend's {count} outputs: each must stand once").into()
                );
            }
            seen[at] = true;
        }
        let place = |at: usize| self.output_order.iter().position(|placed| *placed == at).expect("checked above");
        let mut first = count - self.transfers.iter().map(|transfer| transfer.outputs.len()).sum::<usize>();
        for transfer in &self.transfers {
            let places: Vec<usize> = (first..first + transfer.outputs.len()).map(place).collect();
            if !places.is_sorted() {
                return Err(
                    "the order of the outputs changes the order of a token transfer's outputs, which its leader checks in order"
                        .into(),
                );
            }
            first += transfer.outputs.len();
        }
        Ok(())
    }

    /// `outputs`, in the builder's order, put in [`Spend::output_order`].
    fn ordered<T>(&self, outputs: Vec<T>) -> Result<Vec<T>> {
        self.check_output_order()?;
        if self.output_order.is_empty() {
            return Ok(outputs);
        }
        if outputs.len() != self.output_order.len() {
            return Err(
                format!("the spend lays out {} outputs, and its order names {}", outputs.len(), self.output_order.len()).into()
            );
        }
        let mut slots: Vec<Option<T>> = outputs.into_iter().map(Some).collect();
        Ok(self.output_order.iter().map(|at| slots[*at].take().expect("checked to be an order")).collect())
    }

    /// Every output in order: in the builder's order the successors first,
    /// then `outputs`, then the token outputs, and then put in
    /// [`Spend::output_order`].
    fn created(&self, kit: &Kit<'_>) -> Result<Vec<Output>> {
        let mut outputs = Vec::new();
        for (index, part) in self.parts().into_iter().enumerate() {
            outputs.push(match part {
                Part::Account if self.close => continue,
                Part::Account => self.account.created(kit, &self.account_next()?, index)?,
                Part::Beside(other) => self.beside[other].account.created(kit, &self.beside[other].next()?, index)?,
                Part::Policy(at) => self.path[at].created(index),
            });
        }
        outputs.push(self.signer_created(kit)?);
        outputs.extend(self.outputs.iter().cloned());
        outputs.extend(Transfer::created(kit, &self.transfers, self.token_layout())?);
        self.ordered(outputs)
    }

    /// The transaction this spend makes, without witnesses, compute
    /// budgets or storage mass: what the engine's signing hash covers. The
    /// assembled transaction differs from it in those alone.
    pub fn unsigned(&self, kit: &Kit<'_>) -> Result<Transaction> {
        let inputs =
            self.inputs().into_iter().map(|coin| TransactionInput::new_with_compute_budget(coin.outpoint, vec![], 0, 0)).collect();
        let outputs = self
            .created(kit)?
            .into_iter()
            .map(|output| TransactionOutput::with_covenant(output.value, output.script, output.covenant))
            .collect();
        Ok(Transaction::new(TX_VERSION_TOCCATA, inputs, outputs, self.lock_time, SUBNETWORK_ID_NATIVE, 0, vec![]))
    }

    /// Every check, then the engine's signing hash of the signing
    /// controller's input over [`Spend::unsigned`].
    fn checked(&self, kit: &Kit<'_>) -> Result<Word> {
        self.check(kit)?;
        let (tx, entries) = (self.unsigned(kit)?, self.entries());
        self.check_layout(&tx, &entries)?;
        fee(&tx, &entries)?;
        signing_hash(&tx, &entries, self.signer_index())
    }

    /// The engine's signing hash of the signing controller's input, hash
    /// type "all", over [`Spend::unsigned`], after every check: what a
    /// signature over this spend covers.
    pub fn signing_hash(&self, kit: &Kit<'_>) -> Result<Word> {
        self.checked(kit)
    }

    /// What the signing controller's key signs for this spend, after every
    /// check.
    pub fn message(&self, kit: &Kit<'_>) -> Result<S::Message> {
        S::message(self, SigningHash(self.checked(kit)?))
    }

    fn context<'a>(&self, kit: &Kit<'_>, signature: &S::Signature, m: Word) -> Result<TxContext<'a>> {
        let arguments = S::arguments(self, signature, m)?;
        // The runtime hands over the transaction before any witness is in
        // it. Its signing hash must be the `m` that was signed.
        let call = EntryCall::new(S::ENTRY).try_args_with(move |tx, index| {
            let entries: Vec<UtxoEntry> = tx.entries.iter().flatten().cloned().collect();
            if signing_hash(&tx.tx, &entries, index).ok() != Some(m) {
                return Err(TransactionChanged);
            }
            Ok(arguments.clone())
        });
        let mut context = TxContext::new().lock_time(self.lock_time);
        for (index, part) in self.parts().into_iter().enumerate() {
            context = match part {
                Part::Account if self.close => self.account.enter_closing(kit, context, index)?,
                Part::Account => self.account.enter(kit, context, &self.account_next()?, index)?,
                Part::Beside(other) => self.beside[other].account.enter(kit, context, &self.beside[other].next()?, index)?,
                Part::Policy(at) => {
                    let policy = &self.path[at];
                    let created = policy.created(index);
                    context.input(policy.coin.outpoint, policy.coin.utxo.clone(), policy.unlock.clone(), 0).output(
                        created.script,
                        created.covenant,
                        created.value,
                    )
                }
            };
        }
        let signer = self.signer.coin();
        context = context
            .actor_input(S::ACTOR, S::artifact(self.signer.state()), call, signer.outpoint, signer.utxo.clone(), 0)
            .actor_output(
                S::ACTOR,
                S::artifact(&self.next),
                CovenantBinding::new(self.signer_index() as u16, self.signer.id()),
                signer.utxo.amount,
            );
        for coin in &self.coins {
            context = kit.address_input(context, self.account.id, coin)?;
        }
        for beside in &self.beside {
            for coin in &beside.coins {
                context = kit.address_input(context, beside.account.id, coin)?;
            }
        }
        context = Transfer::append_inputs(context, kit, self.account.id, &self.transfers, self.token_layout())?;
        for output in &self.outputs {
            context = context.output(output.script.clone(), output.covenant, output.value);
        }
        let mut context = Transfer::append_outputs(context, kit, &self.transfers, self.token_layout())?;
        context.outputs = self.ordered(std::mem::take(&mut context.outputs))?;
        Ok(context)
    }

    /// Build the transaction with `signature` over [`Spend::message`], run
    /// every input in Rusty Kaspa's script engine, and commit the measured
    /// compute budgets and storage mass. Refused if any input's script
    /// refuses, and with [`TransactionChanged`] if the transaction is not
    /// the one whose signing hash was signed.
    pub fn assemble(&self, kit: &Kit<'_>, signature: &S::Signature) -> Result<Transaction> {
        let m = self.checked(kit)?;
        let mut tx = kit.build(&self.context(kit, signature, m)?)?;
        let entries = self.entries();
        commit_storage_mass(&mut tx, &entries)?;
        if signing_hash(&tx, &entries, self.signer_index())? != m {
            return Err(TransactionChanged.into());
        }
        Ok(tx)
    }

    /// Assemble with `signature` and require what a node's mempool would:
    /// every script passes under its committed budget, mass is within
    /// limits, and the fee reaches the default relay floor. This is the
    /// library's own arithmetic, not a node's.
    pub fn prove(&self, kit: &Kit<'_>, signature: &S::Signature) -> Result<Transaction> {
        let transaction = self.assemble(kit, signature)?;
        check_relay(&transaction, &self.entries())?;
        Ok(transaction)
    }
}

impl<S: Signer> Spend<S> {
    /// [`Spend::message`] signed by `key`. Whether `key` is the one the
    /// controller holds is for the script to say.
    pub fn sign(&self, kit: &Kit<'_>, key: &S::Key) -> Result<S::Signature> {
        S::sign(key, &self.message(kit)?)
    }
}
