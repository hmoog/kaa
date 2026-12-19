//! The assertion that a call was refused, and why.

/// Assert that the result `$result` is an error that matches the pattern `$refusal`, which may
/// carry an `if` guard, or, after `==`, that it is the error `$refusal`: the same reason with the
/// same values, as the two print. Panics with the error if it is another one, and if the call was
/// accepted.
#[macro_export]
macro_rules! assert_refused {
    ($result:expr, == $refusal:expr $(,)?) => {
        match $result {
            Err(refused) => assert_eq!(format!("{refused:?}"), format!("{:?}", $refusal)),
            Ok(_) => panic!("accepted, where the refusal `{}` was expected", stringify!($refusal)),
        }
    };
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
