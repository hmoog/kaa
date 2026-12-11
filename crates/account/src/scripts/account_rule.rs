//! The rules of the account's script.

/// The rules of the account's script, in the order the script holds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRule {
    /// The input right after the account carries the covenant ID it names.
    ControllerRightAfter,
    /// A next controller that reads as false, zero, closes the account.
    /// Without this rule, zero is named like any other controller.
    ZeroCloses,
    /// The controller it names next is 32 bytes.
    NextIs32Bytes,
    /// The account authorizes exactly one output.
    OneSuccessor,
    /// That output keeps the account's value.
    ValueIsKept,
    /// That output holds the account's script, naming the next controller.
    SuccessorScript,
    /// Closed, the account authorizes no output: it does not come back.
    ClosedForGood,
}
