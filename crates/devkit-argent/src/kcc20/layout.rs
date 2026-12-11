//! Where the token inputs and outputs of a spend stand.

/// Where a transaction of the account has its token inputs, and one of its
/// coins at the address.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Index of the first token input.
    pub first_input: usize,
    /// Index of a coin at the account's address, if the spend has any.
    pub coin: Option<usize>,
}
