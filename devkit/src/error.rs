//! Why the devkit refuses.

use std::num::TryFromIntError;

use argent_runtime::BuilderError;
use kaspa_consensus_core::{Hash, tx::TransactionOutpoint};
use kaspa_txscript_errors::TxScriptError;

use crate::kcc20;

/// Why this crate refuses a transaction, a coin, an account or an address, or to build, check or
/// sign for a transaction.
#[derive(Debug, thiserror::Error)]
pub enum Error {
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

    /// A transaction does not come with one UTXO entry for each input.
    #[error("every input needs its UTXO entry, in input order")]
    Entries,

    /// More than one input spends the outpoint.
    #[error("{0} is spent twice")]
    SpentTwice(TransactionOutpoint),

    /// No input spends the outpoint.
    #[error("no input spends {0}")]
    NotSpent(TransactionOutpoint),

    /// The input at `input` does not spend `outpoint`.
    #[error("input {input} does not spend {outpoint}")]
    NotSpentAt {
        /// The outpoint expected there.
        outpoint: TransactionOutpoint,
        /// The index of the input.
        input: usize,
    },

    /// The transaction has no input at the index.
    #[error("the transaction has no input {0}")]
    NoInput(usize),

    /// The transaction has no output at the index.
    #[error("the transaction has no output {0}")]
    NoOutput(u32),

    /// An index is beyond what a transaction can hold.
    #[error(transparent)]
    Index(#[from] TryFromIntError),

    /// A transaction that opens a lineage is a coinbase or not of the Toccata version.
    #[error("expected an ordinary Toccata funding transaction")]
    NotFunding,

    /// A transaction that opens a lineage binds this many outputs, and not one.
    #[error("a genesis binds exactly one output, and this transaction binds {0}")]
    GenesisOutputs(usize),

    /// The output a genesis binds does not hold the stated script.
    #[error("the genesis output does not hold the stated script")]
    GenesisScript,

    /// The output a genesis binds is bound to an input the transaction does not have.
    #[error("the genesis output is bound to input {0}, which the transaction does not have")]
    GenesisInput(u16),

    /// The covenant ID of a genesis is not the one consensus derives for a lineage that starts with
    /// its one output.
    #[error("covenant ID does not commit to this singleton genesis")]
    GenesisCovenantId,

    /// A transaction's ID is not the hash of its contents.
    #[error("funding transaction ID does not match its contents")]
    TransactionId,

    /// An amount is zero or beyond the Kaspa supply.
    #[error("an amount is zero or exceeds the Kaspa supply")]
    Amount,

    /// The outputs hold more than the inputs.
    #[error("outputs exceed inputs")]
    OutputsExceedInputs,

    /// The transaction has no storage mass: it has no input, or an amount is zero.
    #[error("storage mass needs an input and nonzero amounts")]
    NoStorageMass,

    /// The storage mass is beyond what a block takes.
    #[error("transaction exceeds the storage mass limit")]
    StorageMassLimit,

    /// The fee is below the default relay floor.
    #[error("fee of {paid} sompi is below the default relay floor of {floor} sompi")]
    FeeBelowRelayFloor {
        /// The fee the transaction pays, in sompi.
        paid: u64,
        /// The default relay floor for the transaction, in sompi.
        floor: u64,
    },

    /// The script engine refuses an input.
    #[error(transparent)]
    Engine(#[from] TxScriptError),

    /// A coin does not carry the covenant ID, or the ID is zero.
    #[error("the UTXO does not carry the covenant ID {0}")]
    WrongCovenant(Hash),

    /// A coin of the covenant does not hold the script of the stated state.
    #[error("the UTXO of the covenant {0} does not hold its script with the stated state")]
    WrongState(Hash),

    /// `count` outputs, and not one, carry the covenant ID `id` of the output spent at `input`.
    #[error(
        "{count} outputs continue the covenant {id} spent at input {input}, and a lineage stays \
         one output"
    )]
    Successors {
        /// The covenant ID.
        id: Hash,
        /// The index of the input that spends the covenant's output.
        input: usize,
        /// How many outputs carry the covenant ID.
        count: usize,
    },

    /// The one output that carries the covenant ID `id` is not bound to `input`, where the
    /// covenant's output is spent.
    #[error(
        "output {output} continues the covenant {id}, and is not bound to input {input}, where it \
         is spent"
    )]
    SuccessorUnbound {
        /// The covenant ID.
        id: Hash,
        /// The index of the output that carries it.
        output: usize,
        /// The index of the input that spends the covenant's output.
        input: usize,
    },

    /// Two accounts in one transaction name the controller.
    #[error("two accounts in one transaction name the controller {0}")]
    SharedController(Hash),

    /// No input carries the covenant ID `controller`, which the account spent at `input` names.
    #[error(
        "the controller {controller} that the account at input {input} names is not among the inputs"
    )]
    ControllerNotSpent {
        /// The covenant ID the account names.
        controller: Hash,
        /// The index of the input that spends the account.
        input: usize,
    },

    /// An output carries the ID of the account the transaction closes.
    #[error("a closed account does not come back, and an output carries its ID {0}")]
    ClosedAccountContinues(Hash),

    /// An account would name its own ID.
    #[error("an account does not name itself")]
    NamesItself,

    /// An account names zero, which no output carries.
    #[error("an account names a nonzero controller: no output carries zero")]
    ZeroController,

    /// An account ID is zero, which no account has.
    #[error("an address needs a nonzero account ID")]
    ZeroAccountId,

    /// The coin at the outpoint belongs to a covenant or is not at the account's address.
    #[error("input {0} is not an unbound coin at this account's address")]
    NotAtAddress(TransactionOutpoint),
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
