//! A script without one of its rules, for a test that shows what the rule
//! stops.

use kaspa_txscript::opcodes::codes::{Op1, OpDrop, OpIf};

use kaa_account::{Account, AccountRule, Address, AddressRule};
use kaa_devkit_argent::Kit;

/// An account's or an address's script, or the scripts a kit opens and
/// pays, without one rule. In place of the rule stands the least code that
/// keeps the rest working, padded with `OpNop` to the rule's length
/// ([`Account::replacing`], [`Address::replacing`]).
pub trait WithoutRule<Rule> {
    fn without_rule(self, rule: Rule) -> Self;
}

impl WithoutRule<AccountRule> for Account {
    fn without_rule(self, rule: AccountRule) -> Self {
        self.replacing(rule, account_stand_in(rule)).expect("a stand-in fits its rule's block")
    }
}

impl WithoutRule<AddressRule> for Address {
    fn without_rule(self, rule: AddressRule) -> Self {
        self.replacing(rule, address_stand_in(rule)).expect("a stand-in fits its rule's block")
    }
}

impl WithoutRule<AccountRule> for Kit<'_> {
    fn without_rule(self, rule: AccountRule) -> Self {
        self.with_account_code(rule, account_stand_in(rule)).expect("a stand-in fits its rule's block")
    }
}

impl WithoutRule<AddressRule> for Kit<'_> {
    fn without_rule(self, rule: AddressRule) -> Self {
        self.with_address_code(rule, address_stand_in(rule)).expect("a stand-in fits its rule's block")
    }
}

/// What stands in place of `rule` in the account's script.
fn account_stand_in(rule: AccountRule) -> &'static [u8] {
    match rule {
        // The controller is left on the stack, and dropped.
        AccountRule::ControllerRightAfter => &[OpDrop],
        // Every next controller takes the branch that names it.
        AccountRule::ZeroCloses => &[Op1, OpIf],
        // `[next, i]` is left, and the script must end true.
        AccountRule::SuccessorScript => &[OpDrop, OpDrop, Op1],
        // `[zero]` is left, and the script must end true.
        AccountRule::ClosedForGood => &[OpDrop, Op1],
        // The block changes nothing on the stack.
        AccountRule::NextIs32Bytes | AccountRule::OneSuccessor | AccountRule::ValueIsKept => &[],
    }
}

/// What stands in place of `rule` in the address script.
fn address_stand_in(rule: AddressRule) -> &'static [u8] {
    match rule {
        // `[account ID]` is left: 32 bytes that are not zero, which read as
        // true.
        AddressRule::AccountIsSpent => &[],
    }
}
