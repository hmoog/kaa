//! The rules of the account's script.

use std::ops::Range;

use crate::Account;

/// The rules of the account's script, in the order the script holds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountRule {
    /// The input right after the account carries the covenant ID it names.
    ControllerRightAfter,
    /// A next controller that reads as false, zero, closes the account.
    /// Without this rule, zero is named like any other controller.
    ZeroCloses,
    /// The controller it names next is 32 bytes.
    NextIs32Bytes,
    /// The account authorizes exactly one output.
    OneSuccessor,
    /// That output keeps the account's value.
    ValueIsKept,
    /// That output holds the account's script, naming the next controller.
    SuccessorScript,
    /// Closed, the account authorizes no output: it does not come back.
    ClosedForGood,
}

impl AccountRule {
    /// Where the rule's block stands in [`Account::CODE`]: one run of
    /// bytes, after [`Account::SLOT`] in [`Account::redeem`].
    pub fn block(self) -> Range<usize> {
        let (mut at, mut block) = (0, None::<Range<usize>>);
        for (rule, bytes) in Account::BLOCKS {
            let end = at + bytes.len();
            if rule == Some(self) {
                block = Some(block.map_or(at..end, |block| block.start..end));
            }
            at = end;
        }
        block.expect("every rule of the account has a block")
    }
}
