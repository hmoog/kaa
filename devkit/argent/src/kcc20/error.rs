//! Why the KCC-20 code refuses.

use kaspa_consensus_core::{Hash, tx::TransactionOutpoint};

/// Why this module refuses a token program or a transfer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The path of a configuration file has no directory.
    #[error("the configuration file has no directory")]
    NoDirectory,

    /// A compiled source and the published artifact are not the same app.
    #[error("the source is app `{compiled}`, the published artifact `{published}`")]
    App {
        /// The app of the compiled source.
        compiled: String,
        /// The app of the published artifact.
        published: String,
    },

    /// A compiled source and the published artifact do not have the same contracts.
    #[error("the source and the published artifact do not have the same contracts")]
    Contracts,

    /// The contract of the name compiles to another script than the published one.
    #[error("contract `{0}` compiles to a script other than the published one")]
    Script(String),

    /// More than one contract of the artifact has the configured transfer entrypoints.
    #[error("more than one contract in the artifact has the configured transfer entrypoints")]
    ManyContracts,

    /// No contract of the artifact has the configured transfer entrypoints.
    #[error("the artifact has no contract with the configured transfer entrypoints")]
    NoContract,

    /// A token's configuration allows no input or no output.
    #[error("a token must allow at least one input and one output")]
    NoRoom,

    /// The coin at the outpoint is no output of a token program the kit knows, holding the stated
    /// state.
    #[error(
        "input {0} is not an output of a token program this kit knows, holding the stated state"
    )]
    UnknownToken(TransactionOutpoint),

    /// The coin at the outpoint carries no covenant ID, and so belongs to no token.
    #[error("a token output carries a covenant ID, and {0} carries none")]
    Unbound(TransactionOutpoint),

    /// A token amount, or the sum of some, is beyond what a script number holds.
    #[error("a token amount exceeds the script integer range")]
    Amount,

    /// A transfer spends no token output.
    #[error("a transfer spends at least one token output")]
    NoInput,

    /// A transfer has more inputs or outputs than the token moves at once, or no output.
    #[error(
        "this token moves at most {max_inputs} inputs to between 1 and {max_outputs} outputs in \
         one transfer"
    )]
    Bounds {
        /// Token inputs one transfer of the token may have.
        max_inputs: usize,
        /// Token outputs one transfer of the token may have.
        max_outputs: usize,
    },

    /// The input at the outpoint is no output of the transfer's token holding the stated state.
    #[error("input {0} is not an output of this token holding the stated state")]
    ForeignInput(TransactionOutpoint),

    /// The account does not hold the token input at the outpoint.
    #[error("token input {0} is not held by this account")]
    NotHeld(TransactionOutpoint),

    /// Tokens held at the account's address move without one of its coins among the inputs.
    #[error("tokens held at the account's address need one of its KAS coins among the inputs")]
    NeedsCoin,

    /// The token outputs of a transfer do not share one extension commitment.
    #[error("every token output in a transfer shares one extension commitment")]
    Extensions,

    /// The token does not accept the owner scheme of an output.
    #[error("this token does not support an output's owner scheme, {0:#04x}")]
    OwnerScheme(u8),

    /// The borrow scheme of an output is none that KCC-20 defines.
    #[error("an output's borrow scheme, {0:#04x}, is undefined")]
    BorrowScheme(u8),

    /// A token output carries no sompi.
    #[error("a token output carries sompi")]
    NoSompi,

    /// A transfer does not create as many tokens as it spends.
    #[error("the transfer spends {spent} tokens and creates {created}")]
    Unbalanced {
        /// The tokens the inputs hold.
        spent: u64,
        /// The tokens the outputs hold.
        created: u64,
    },

    /// The token input at the outpoint is open to borrowed receive.
    #[error("token input {0} is open to borrowed receive")]
    OpenInput(TransactionOutpoint),

    /// A token output the account keeps is open to borrowed receive.
    #[error("a token output the account keeps is open to borrowed receive")]
    OpenOutput,

    /// Two transfers of one transaction move the token with the covenant ID.
    #[error("a transaction holds one transfer per token, and two move {0}")]
    TwoTransfers(Hash),
}
