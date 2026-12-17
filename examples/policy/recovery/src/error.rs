//! Why the recovery policy's library refuses.

/// Why this crate refuses the names a recovery policy holds, or a path through it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The spend controller a policy names is zero.
    #[error("the spend controller of a recovery policy has a nonzero covenant ID")]
    ZeroSpend,

    /// The recovery controller a policy names is zero.
    #[error("a recovery controller has a nonzero covenant ID: Recovery::Never names none")]
    ZeroRecovery,

    /// The recovery controller a policy names is its spend controller.
    #[error(
        "the spend controller and the recovery controller are two outputs: Recovery::NotYet \
         leaves recovery to the spend controller"
    )]
    OneController,

    /// A policy names its own covenant ID.
    #[error("a recovery policy does not name itself")]
    NamesItself,

    /// The recovery path of a policy never opens: it names no recovery controller and never will.
    #[error("the recovery path of this recovery policy never opens")]
    NeverOpens,
}

/// A refusal of this crate is one of a controller's own library.
impl From<Error> for kaa_devkit_argent::Error {
    fn from(error: Error) -> Self {
        Self::controller(error)
    }
}
