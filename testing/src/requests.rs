//! The requests of the tests: what a caller asks of the controller it names.

use kaa_core_account::Request;

/// The request of the caller at input `caller`, changed or only spent.
pub const fn asked(caller: usize, changed: bool) -> Request {
    Request::new(caller as u16, changed).unwrap()
}

/// The request of an account at input 0 that is only spent.
pub const ONLY_SPENT: Request = asked(0, false);

/// The request of an account at input 0 that names another controller next, or none.
pub const CHANGED: Request = asked(0, true);
