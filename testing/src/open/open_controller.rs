//! The open controller: a controller whose script checks nothing.

use std::{collections::BTreeMap, sync::OnceLock};

use argent_runtime::{ArgValue, Artifact, ArtifactValue, EntryCall, args, state};
use kaa_core_account::CallerRef;
use kaa_devkit_argent::{ArtifactExt, Controller, Kit, Result, SigScheme, Spend};
use kaa_devkit_wallet::{Live, Word};

use crate::KitTestExt;

/// What an open controller holds, of the script in `contracts/open.ag`: a word that tells one open
/// controller from another. Its script checks nothing, so as a sigscheme it signs nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenController {
    /// The word it holds.
    pub tag: Word,
}

impl OpenController {
    /// Fund an open controller that holds `tag` in every byte and return it verified.
    pub fn open(kit: &Kit<'_>, tag: u8) -> Live<Self> {
        kit.open(tag, 1, Self { tag: [tag; 32] })
    }

    /// Another open controller that holds the same word and the same value as `controller`, funded
    /// by another coin. It is another lineage: nothing but its covenant ID tells it from
    /// `controller`.
    pub fn twin(kit: &Kit<'_>, controller: &Live<Self>) -> Live<Self> {
        let twin = kit.open(controller.state.tag[0], 6, controller.state);
        assert_eq!(twin.coin.utxo.script_public_key, controller.coin.utxo.script_public_key);
        assert_ne!(twin.id, controller.id);
        twin
    }

    /// The open controller's app, as this crate ships it.
    pub fn app() -> &'static Artifact {
        static SHIPPED: OnceLock<Artifact> = OnceLock::new();
        SHIPPED.get_or_init(|| Self::artifact().unwrap())
    }

    /// The open controller's entry, called with `caller_ref`, the reference to its caller.
    pub fn call(caller_ref: CallerRef) -> EntryCall<'static> {
        EntryCall::new(Self::ENTRY).args(args![ArtifactValue::Bytes(caller_ref.number().to_vec())])
    }

    /// The signature script that spends an open controller holding this state beside the caller
    /// that `caller_ref` names. It holds nothing else: an open controller answers every caller.
    pub fn witness(&self, caller_ref: CallerRef) -> Vec<u8> {
        let args = [ArtifactValue::Bytes(caller_ref.number().to_vec())];
        let app = Self::app();
        app.entry_signature_script(Self::CONTRACT, self.values(), Self::ENTRY, &args).unwrap()
    }

    /// The actor's contract in its app.
    const CONTRACT: &'static str = "Open";
}

impl Controller for OpenController {
    fn values(&self) -> BTreeMap<String, ArtifactValue> {
        state! { tag: self.tag }
    }

    const ACTOR: &'static str = "kaa_open_type::Open";
    const ARTIFACT: &'static str = include_str!("../../contracts/generated/artifact.json");
}

/// The open controller's script checks no signature: its key, what the key signs and its signature
/// are nothing.
impl SigScheme for OpenController {
    fn message(_spend: &Spend<Self>, _m: Word) -> Result<()> {
        Ok(())
    }

    fn sign(_key: &(), _message: &()) -> Result<()> {
        Ok(())
    }

    fn arguments(_spend: &Spend<Self>, _signature: &()) -> Result<Vec<ArgValue>> {
        Ok(vec![])
    }

    type Key = ();
    type Message = ();
    type Signature = ();

    const ENTRY: &'static str = "spend";
}
