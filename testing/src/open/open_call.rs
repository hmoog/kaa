//! An open controller taken as a policy.

use kaspa_consensus_core::Hash;

use super::OpenController;

/// What a test has an open controller say of itself as a policy. Its script checks nothing and asks
/// nobody, so whatever a test claims for it, the open controller lets pass: what refuses such a
/// path is the library, or another script on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenCall {
    /// What the open controller holds afterwards.
    pub next: OpenController,
    /// The controller it is said to ask.
    pub asks: Hash,
    /// Whether it is said to answer a caller that is changed.
    pub answers_change: bool,
}
