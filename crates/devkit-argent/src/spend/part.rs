//! What stands before the signing controller.

/// What stands before the signing controller, in input order: the
/// spend's account, a further account, or a policy of the path, each by its
/// place in the spend.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Account,
    Beside(usize),
    Policy(usize),
}
