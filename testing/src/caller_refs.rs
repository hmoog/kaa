//! The caller references of the tests.

use kaa_core_account::CallerRef;

/// The reference to the caller at input `index`, changed or only spent.
pub const fn caller_at(index: usize, changed: bool) -> CallerRef {
    CallerRef::new(index as u16, changed).unwrap()
}

/// The reference to an account at input 0 that is only spent.
pub const ONLY_SPENT: CallerRef = caller_at(0, false);

/// The reference to an account at input 0 that names another controller next, or none.
pub const CHANGED: CallerRef = caller_at(0, true);
