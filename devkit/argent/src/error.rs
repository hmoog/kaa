//! Why the devkit refuses.

use std::num::TryFromIntError;

use argent_runtime::BuilderError;
use kaspa_consensus_core::Hash;

use crate::kcc20;

/// Why this crate refuses to build, check or sign for a transaction.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// What the wallet kit refuses.
    #[error(transparent)]
    Wallet(#[from] kaa_devkit_wallet::Error),

    /// What the KCC-20 code refuses in a token program or a transfer.
    #[error(transparent)]
    Token(#[from] kcc20::Error),

    /// What the Argent runtime refuses while it builds a transaction or a script.
    #[error(transparent)]
    Builder(#[from] BuilderError),

    /// A file could not be read.
    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// A file, or the artifact a controller's crate ships, is not the JSON it should be.
    #[error(transparent)]
    Json(#[from] serde_json::Error),

    /// What a controller's own library refuses, or what signs for it.
    #[error(transparent)]
    Controller(Box<dyn std::error::Error + Send + Sync>),

    /// The signing controller's library refuses the state the controller would hold after the
    /// spend.
    #[error("the next state is refused: {0}")]
    NextState(#[source] Box<Error>),

    /// The app has no contract of the name.
    #[error("missing contract {0}")]
    NoContract(String),

    /// The contract has no entry of the name.
    #[error("missing entry {contract}.{entry}")]
    NoEntry {
        /// The contract.
        contract: String,
        /// The entry it lacks.
        entry: String,
    },

    /// The signature script of a controller does not start with a caller reference.
    #[error("the signature script of a controller starts with a caller reference")]
    NoCallerRef,

    /// A transaction is to be built over no app: the Argent runtime builds over at least one.
    #[error("a transaction is built over at least one app")]
    NoApp,

    /// A change output of a genesis belongs to a covenant.
    #[error("this output cannot belong to a covenant")]
    BoundChange,

    /// The inputs hold less than the outputs and the fee.
    #[error("the inputs do not hold the outputs and the fee")]
    InsufficientFunds,

    /// The witness of a spend's sigscheme is open: no signature was put into it.
    #[error("the witness of the spend's sigscheme is open: it has no signature yet")]
    Unsigned,

    /// The spend closes the account, which then has no successor.
    #[error("the spend closes the account: it has no successor")]
    Closed,

    /// The controller with the covenant ID stands twice in the spend.
    #[error("a controller stands in the transaction once, and {0} stands in it twice")]
    ControllerTwice(Hash),

    /// The account does not name the controller with the covenant ID, at which the spend's way to
    /// its signing controller starts.
    #[error("the account does not name the controller {0}, the first of the spend")]
    NotNamed(Hash),

    /// The policy at the index of the path is asked about a change, and the entry its witness takes
    /// answers none.
    #[error("policy {0} of the path is asked about a change, and its witness answers none")]
    PolicyAnswersNoChange(usize),

    /// The policy at the index of the path is an account.
    #[error("policy {0} of the path is an account, and the spend does not name it")]
    PolicyIsAccount(usize),

    /// The policy at the index of the path does not ask for the controller that stands after it.
    #[error("policy {0} of the path does not ask for the controller after it")]
    PolicyAsksElsewhere(usize),

    /// The policy at the index of the path is changed and comes back naming the account.
    #[error("policy {0} of the path comes back naming the account")]
    PolicyNamesAccount(usize),

    /// An input stands beyond the indexes a caller reference holds.
    #[error("the spend stands too far back among the inputs for a caller reference")]
    CallerRefRange,

    /// A spend that closes the account takes its change at the account's address, where nothing is
    /// released afterwards.
    #[error("the spend closes the account and takes its change at the account's address")]
    ChangeKeptForClosed,

    /// A spend that closes the account keeps a token output for it, which nothing moves afterwards.
    #[error("the spend closes the account and keeps a token output for it")]
    TokenKeptForClosed,

    /// An output pays to a script that no transaction can spend.
    #[error("an output pays to a script that no transaction can spend")]
    UnspendableOutput,

    /// The input at the index belongs to a covenant and is no input of the spend.
    #[error(
        "input {0} belongs to a covenant the spend does not spend, and the signature would move it"
    )]
    ForeignCovenant(usize),

    /// The input at the index is a coin at the account's address and no input of the spend.
    #[error("input {0} is a coin at the account's address, and the spend does not take it")]
    UntakenCoin(usize),

    /// The transaction lacks an output the spend makes.
    #[error("the transaction does not hold every output the spend makes")]
    MissingOutput,

    /// An output continues the lineage of an input of the spend, and the spend does not make it.
    #[error(
        "an output continues the lineage of an input of the spend, and the spend does not make it"
    )]
    ForeignSuccessor,

    /// The outputs of a token transfer do not stand in the order of the transfer.
    #[error(
        "the order of the outputs changes the order of a token transfer's outputs, which its \
         leader checks in order"
    )]
    TransferOrder,
}

impl Error {
    /// The refusal `error` of a controller's own library, or of what signs for it.
    pub fn controller(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Controller(Box::new(error))
    }

    /// The refusal of a controller's own library, if this is one and of type `E`: of the state the
    /// controller holds, or of the one it would hold after the spend.
    pub fn controller_ref<E: std::error::Error + 'static>(&self) -> Option<&E> {
        match self {
            Self::Controller(error) => error.downcast_ref(),
            Self::NextState(error) => error.controller_ref(),
            _ => None,
        }
    }
}

/// An index beyond what a transaction can hold is the wallet kit's refusal.
impl From<TryFromIntError> for Error {
    fn from(error: TryFromIntError) -> Self {
        Self::Wallet(error.into())
    }
}
