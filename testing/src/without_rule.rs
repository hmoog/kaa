//! A script with other code in place of one of its rules, for a test that shows what the rule
//! stops.

use kaa_core_account::{Account, AccountRule, Address, AddressRule};
use kaa_devkit_argent::Kit;
use kaspa_txscript::opcodes::codes::{Op1, OpDrop, OpNop};

/// An account or an address, or a kit's, with other code in place of one rule. The code stands at
/// the start of the rule's block in its code ([`AccountRule::block`], [`AddressRule::block`]), and
/// `OpNop` fills the rest, so the script keeps its length, and an account's successors carry the
/// same code.
pub trait WithoutRule<Rule> {
    /// `code` in place of `rule`. Panics for code longer than the rule's block.
    fn replacing(self, rule: Rule, code: &[u8]) -> Self;

    /// `rule` taken out: in its place stands the least code that keeps the rest working.
    fn without_rule(self, rule: Rule) -> Self
    where
        Self: Sized;
}

impl WithoutRule<AccountRule> for Account {
    fn replacing(mut self, rule: AccountRule, code: &[u8]) -> Self {
        put(&mut self.code[rule.block()], code);
        self
    }

    fn without_rule(self, rule: AccountRule) -> Self {
        self.replacing(rule, account_stand_in(rule))
    }
}

impl WithoutRule<AddressRule> for Address {
    fn replacing(mut self, rule: AddressRule, code: &[u8]) -> Self {
        put(&mut self.code[rule.block()], code);
        self
    }

    fn without_rule(self, rule: AddressRule) -> Self {
        self.replacing(rule, address_stand_in(rule))
    }
}

impl WithoutRule<AccountRule> for Kit<'_> {
    fn replacing(mut self, rule: AccountRule, code: &[u8]) -> Self {
        self.framework.account_template = self.framework.account_template.replacing(rule, code);
        self
    }

    fn without_rule(mut self, rule: AccountRule) -> Self {
        self.framework.account_template = self.framework.account_template.without_rule(rule);
        self
    }
}

impl WithoutRule<AddressRule> for Kit<'_> {
    fn replacing(mut self, rule: AddressRule, code: &[u8]) -> Self {
        self.framework.address_template = self.framework.address_template.replacing(rule, code);
        self
    }

    fn without_rule(mut self, rule: AddressRule) -> Self {
        self.framework.address_template = self.framework.address_template.without_rule(rule);
        self
    }
}

/// `code` at the start of `block`, and `OpNop` in the rest of it.
fn put(block: &mut [u8], code: &[u8]) {
    assert!(
        code.len() <= block.len(),
        "the code is longer than the block of the rule it stands in"
    );
    block.fill(OpNop);
    block[..code.len()].copy_from_slice(code);
}

/// What stands in place of `rule` in the account's script.
fn account_stand_in(rule: AccountRule) -> &'static [u8] {
    match rule {
        // The controller is left on the stack, and dropped.
        AccountRule::ControllerReceivesCallerRef => &[OpDrop],
        // Every next controller takes the branch that names it.
        AccountRule::NextControllerIsNonZero => &[Op1],
        // `[next, i]` is left, and the script must end true.
        AccountRule::SuccessorNamesNextController => &[OpDrop, OpDrop, Op1],
        // `[next]` is left, and the script must end true.
        AccountRule::NoSuccessor => &[OpDrop, Op1],
        // The block changes nothing on the stack.
        AccountRule::NextControllerIs32Bytes
        | AccountRule::OneSuccessor
        | AccountRule::SuccessorKeepsValue => &[],
    }
}

/// What stands in place of `rule` in the address script.
fn address_stand_in(rule: AddressRule) -> &'static [u8] {
    match rule {
        // `[account ID]` is left: 32 bytes that are not zero, which read as true.
        AddressRule::AccountIsSpent => &[],
    }
}
