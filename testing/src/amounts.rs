//! The amounts of the tests.

/// One KAS in sompi.
pub const KAS: u64 = 100_000_000;

/// What the account and a controller each hold in the tests. Storage mass penalizes small outputs,
/// and a spend recreates both.
pub const RESERVE: u64 = 2 * KAS;

/// The fee a test transaction pays.
pub const FEE: u64 = 5_000_000;

/// The fee a test transaction that moves tokens pays: a token input carries the token program in
/// its witness, about 4 KB.
pub const TOKEN_FEE: u64 = 3 * FEE;
