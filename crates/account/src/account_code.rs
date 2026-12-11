//! The account's code: what its script holds after the controller.

use std::ops::Range;

use kaspa_txscript::opcodes::codes::{Op0, OpAuthOutputIdx, OpTxInputIndex};

use crate::{
    AccountRule::{self, *},
    part::{Blocks, Part, RULES},
};

/// The account's code: its rules, laid out as the script runs them, with
/// the one branch on the next controller. The same for every standard
/// account ([`AccountCode::STANDARD`]).
///
/// ```text
/// ControllerRightAfter        [next, controller]   -> [next]
/// if NextIsNonzero            [next]               -> [next], or [] for zero, to `else`
///     NextIs32Bytes           [next]               -> [next]
///     OneSuccessor            [next]               -> [next]
///     (find the successor)    [next]               -> [next, i]
///     ValueIsKept             [next, i]            -> [next, i]
///     SuccessorNamesNext      [next, i]            -> [true or false]
/// else
///     ClosedForGood           []                   -> [true or false]
/// ```
///
/// A next controller of zero closes the account: it is spent with its
/// controller for the last time and does not come back. So the account
/// never comes to name zero, and whatever the controller approves, the
/// account's value included, leaves.
///
/// The bytes are open: a test puts other code in place of a rule
/// ([`AccountCode::block`]) to show what it stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountCode(pub [u8; AccountCode::LEN]);

impl Default for AccountCode {
    /// The standard code.
    fn default() -> Self {
        AccountCode::STANDARD
    }
}

impl AccountCode {
    /// The length of the code. [`AccountRule::SuccessorNamesNext`] holds it,
    /// and the layout below adds up to it.
    pub const LEN: usize = 55;

    /// The code of every standard account.
    pub const STANDARD: AccountCode = AccountCode(AccountCode::WRITTEN.0);

    /// Whether this is the standard code.
    pub fn is_standard(&self) -> bool {
        *self == AccountCode::STANDARD
    }

    /// Where the code of `rule` stands.
    pub const fn block(rule: AccountRule) -> Range<usize> {
        let (start, end) = AccountCode::WRITTEN.1[rule as usize];
        start..end
    }

    /// The code as the script runs it.
    const LAYOUT: &'static [Part] = &[
        Part::Rule(ControllerRightAfter),
        Part::If {
            condition: NextIsNonzero,
            then: &[
                Part::Rule(NextIs32Bytes),
                Part::Rule(OneSuccessor),
                // [next] -> [next, i]: the index among the outputs of the one
                // the account's input authorizes, which the two rules after
                // it read.
                Part::Ops(&[OpTxInputIndex, Op0, OpAuthOutputIdx]),
                Part::Rule(ValueIsKept),
                Part::Rule(SuccessorNamesNext),
            ],
            otherwise: &[Part::Rule(ClosedForGood)],
        },
    ];

    /// The layout written out, and where each rule's code stands in it.
    const WRITTEN: ([u8; AccountCode::LEN], Blocks) = {
        let (code, blocks) = Part::write_out(AccountCode::LAYOUT);
        let mut rule = 0;
        while rule < RULES {
            assert!(blocks[rule].0 < blocks[rule].1, "every rule of the account stands in its layout");
            rule += 1;
        }
        (code, blocks)
    };
}

const _: () = assert!(AccountCode::LEN < 0x80, "the code's length fits the one byte that SuccessorNamesNext holds it in");
