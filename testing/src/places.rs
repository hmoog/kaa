//! Where the parts of a spend stand when the account names its signing controller directly.

/// Where the account stands, as an input and as an output.
pub const AT_ACCOUNT: usize = 0;
/// Where the controller the account names stands, as an input and as an output.
pub const AT_CONTROLLER: usize = 1;
/// The first input and the first output after those two.
pub const FIRST_FREE: usize = 2;
