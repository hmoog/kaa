//! The open controller, which checks nothing, and transactions of an account beside it. Whatever a
//! test shows with such a controller is enforced by the account and the coin alone.

mod open_call;
mod open_controller;
mod spends;
mod token_spends;

pub use open_call::OpenCall;
pub use open_controller::OpenController;
pub use spends::{
    account_output, assert_rejected, controller_after, controller_output, honest, open_account,
    spend,
};
pub use token_spends::{pointed_coin, refused_input, token_spend, try_token_spend};
