//! Why the wallet kit refuses.

use std::num::TryFromIntError;

use kaspa_consensus_core::{Hash, tx::TransactionOutpoint};
use kaspa_txscript_errors::TxScriptError;

/// Why this crate refuses a transaction, a coin, an account or an address.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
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
