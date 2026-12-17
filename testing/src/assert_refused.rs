//! The assertion that a call was refused, and why.

/// Assert that the result `$result` is an error that matches the pattern `$refusal`, which may
/// carry an `if` guard. Panics with the error if it is another one, and if the call was accepted.
#[macro_export]
macro_rules! assert_refused {
    ($result:expr, $refusal:pat $(if $guard:expr)? $(,)?) => {
        match $result {
            Err($refusal) $(if $guard)? => {}
            Err(other) => {
                panic!("refused for another reason than `{}`: {other:?}", stringify!($refusal))
            }
            Ok(_) => panic!("accepted, where the refusal `{}` was expected", stringify!($refusal)),
        }
    };
}
