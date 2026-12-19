//! One way through a recovery policy.

use crate::RecoveryPolicy;

/// One way through a recovery policy's script: its spend path, or its recovery path with what the
/// policy holds afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryCall {
    /// The spend entry, which answers no caller that is changed: the policy asks its spend
    /// controller and comes back as it is.
    Spend,
    /// The recover entry, which answers any caller: the policy asks its recovery controller, or its
    /// spend controller while it names no recovery controller yet, and comes back holding these
    /// names. Refused for a policy whose recover entry never opens.
    Recover(RecoveryPolicy),
}
