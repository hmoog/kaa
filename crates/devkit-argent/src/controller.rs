//! What every controller offers, whatever its script.
//!
//! A controller is an output whose script somebody else wrote: a
//! sigscheme, which checks a signature and names no other controller, or a
//! policy, which names other controllers and checks no signature. A policy
//! that wants a signature names a sigscheme. Each controller's crate
//! implements [`Controller`] for its live output. The trait gives every
//! controller the same operations under the same names: its script, its
//! opening, the check of an opening, the check of a live output, whether an
//! account names it, and its successor. A wallet can treat controllers
//! alike through it. What a controller does beyond that, a policy's
//! witnesses or a sigscheme's signature, stays in its crate: a sigscheme
//! implements [`crate::SigScheme`] for the spend builder, and a policy's
//! crate fills a [`crate::Policy`].

use std::{collections::BTreeMap, fmt::Debug};

use argent_runtime::{ArtifactValue, InputSigScript};
use kaspa_consensus_core::{
    Hash,
    tx::{ScriptPublicKey, Transaction, TransactionOutput},
};
use serde::{Serialize, de::DeserializeOwned};

use crate::{AccountCoin, Coin, Kit, Result, genesis::verify_singleton_genesis};

/// The live output of one controller.
///
/// A controller's crate supplies its actor, its state, how its state is
/// written for the Argent runtime, and what its library refuses in a state.
/// The rest is provided.
pub trait Controller: Sized {
    /// What the controller holds.
    type State: Copy + Debug + PartialEq + Eq + Serialize + DeserializeOwned;

    /// The actor, qualified by its app.
    const ACTOR: &'static str;

    /// What errors call it.
    const WHAT: &'static str;

    /// The controller with covenant ID `id`, live at `coin`, holding
    /// `state`. Nothing is checked: [`Controller::check`] does that.
    fn new(id: Hash, coin: Coin, state: Self::State) -> Self;

    /// Its covenant ID: what an account, or a policy, names.
    fn id(&self) -> Hash;

    /// Its live output.
    fn coin(&self) -> &Coin;

    /// What it holds.
    fn state(&self) -> &Self::State;

    /// `state` as the Argent runtime takes it.
    fn artifact(state: &Self::State) -> BTreeMap<String, ArtifactValue>;

    /// What the controller's library refuses in a state it opens, verifies
    /// or installs, for the controller with covenant ID `id`. The script
    /// holds whatever it is given. Nothing is refused unless the crate says
    /// so.
    fn check_state(_state: &Self::State, _id: Hash) -> Result<()> {
        Ok(())
    }

    /// The P2SH script of a controller holding `state`.
    fn script(kit: &Kit<'_>, state: &Self::State) -> Result<ScriptPublicKey> {
        kit.actor_script(Self::ACTOR, Self::artifact(state))
    }

    /// Fund a new controller holding `initial`. `funding` is input 0 and
    /// authorizes the single output, which is output 0. `change` outputs
    /// follow it. Refused if [`Controller::check_state`] refuses `initial`
    /// for the covenant ID the opening gives it.
    ///
    /// Open a controller before whatever will name it, which needs its
    /// covenant ID.
    fn genesis(
        kit: &Kit<'_>,
        funding: &Coin,
        unlock: InputSigScript<'_>,
        initial: &Self::State,
        reserve: u64,
        change: &[TransactionOutput],
    ) -> Result<Transaction> {
        let tx =
            kit.launch(funding, unlock, Self::ACTOR, Self::artifact(initial), reserve, change)?;
        let id = tx.outputs[0]
            .covenant
            .map(|binding| binding.covenant_id)
            .ok_or("the opening binds no output")?;
        Self::check_state(initial, id)?;
        Ok(tx)
    }

    /// Verify the singleton controller in an accepted funding transaction
    /// and return it with its covenant ID.
    ///
    /// "This output is such a controller holding `state`" means exactly
    /// that this check passed: the lineage starts with one output, and that
    /// output holds the controller's script with `state`. Every later
    /// output of the lineage holds the same script if each entry of the
    /// script returns one successor of itself.
    ///
    /// The caller must separately establish that the transaction was
    /// accepted on the intended network.
    fn verify_genesis(tx: &Transaction, kit: &Kit<'_>, state: &Self::State) -> Result<Self> {
        let (id, coin) = verify_singleton_genesis(tx, &Self::script(kit, state)?, Self::WHAT)?;
        Self::check_state(state, id)?;
        Ok(Self::new(id, coin, *state))
    }

    /// Whether this is the live output it claims to be: it carries its
    /// covenant ID and holds its script with its state.
    fn check(&self, kit: &Kit<'_>) -> Result<()> {
        self.coin().check_live(self.id(), &Self::script(kit, self.state())?, Self::WHAT)
    }

    /// As [`Controller::check`], and whether `account` names it.
    fn check_named_by(&self, kit: &Kit<'_>, account: &AccountCoin) -> Result<()> {
        self.check(kit)?;
        if account.account.controller != self.id() {
            return Err("the account does not name this controller".into());
        }
        Ok(())
    }

    /// The controller after a transaction that spent it at input `index`
    /// and leaves it holding `next`: its successor is the one output bound
    /// to that input under its covenant ID, wherever it stands.
    fn successor(&self, next: &Self::State, tx: &Transaction, index: usize) -> Result<Self> {
        Ok(Self::new(self.id(), Coin::continued(tx, index, self.id(), Self::WHAT)?, *next))
    }
}
