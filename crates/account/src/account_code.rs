//! The account's code: what its script holds after the controller.

use std::ops::Range;

use kaspa_txscript::opcodes::codes::{Op0, OpAuthOutputIdx, OpElse, OpEndIf, OpTxInputIndex};

use crate::AccountRule::{self, *};

/// The account's code: its rules in order, and between them the three
/// pieces that belong to no rule. The same for every standard account
/// ([`AccountCode::STANDARD`]).
///
/// ```text
/// ControllerRightAfter      [next, controller]   -> [next]
/// ZeroCloses                [next]               -> [next]; zero goes to OpElse
///     NextIs32Bytes         [next]               -> [next]
///     OneSuccessor          [next]               -> [next]
///     (find the successor)  [next]               -> [next, i]
///     ValueIsKept           [next, i]            -> [next, i]
///     SuccessorScript       [next, i]            -> [true or false]
/// OpElse
///     ClosedForGood         [next]               -> [true or false]
/// OpEndIf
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
    /// The length of the code. [`AccountRule::SuccessorScript`] holds it,
    /// and the pieces below add up to it.
    pub const LEN: usize = 57;

    /// The code of every standard account.
    pub const STANDARD: AccountCode = AccountCode(AccountCode::concat());

    /// Whether this is the standard code.
    pub fn is_standard(&self) -> bool {
        *self == AccountCode::STANDARD
    }

    /// Where the code of `rule` stands.
    pub fn block(rule: AccountRule) -> Range<usize> {
        let mut at = 0;
        for (piece, code) in AccountCode::PIECES {
            if piece == Some(rule) {
                return at..at + code.len();
            }
            at += code.len();
        }
        unreachable!("every rule of the account has a block")
    }

    /// The code in order: each rule's code, and the pieces that belong to
    /// no rule.
    const PIECES: [(Option<AccountRule>, &'static [u8]); 10] = [
        (Some(ControllerRightAfter), ControllerRightAfter.code()),
        (Some(ZeroCloses), ZeroCloses.code()),
        (Some(NextIs32Bytes), NextIs32Bytes.code()),
        (Some(OneSuccessor), OneSuccessor.code()),
        // [next] -> [next, i]: the index among the outputs of the one the
        // account's input authorizes, which the two rules after it read.
        (None, &[OpTxInputIndex, Op0, OpAuthOutputIdx]),
        (Some(ValueIsKept), ValueIsKept.code()),
        (Some(SuccessorScript), SuccessorScript.code()),
        (None, &[OpElse]),
        (Some(ClosedForGood), ClosedForGood.code()),
        (None, &[OpEndIf]),
    ];

    /// The pieces one after another.
    const fn concat() -> [u8; AccountCode::LEN] {
        let mut code = [0; AccountCode::LEN];
        let (mut end, mut piece) = (0, 0);
        while piece < AccountCode::PIECES.len() {
            let bytes = AccountCode::PIECES[piece].1;
            let mut at = 0;
            while at < bytes.len() {
                assert!(end < AccountCode::LEN, "the pieces are longer than the code");
                code[end] = bytes[at];
                end += 1;
                at += 1;
            }
            piece += 1;
        }
        assert!(end == AccountCode::LEN, "the pieces are shorter than the code");
        code
    }
}

const _: () = assert!(AccountCode::LEN < 0x80, "the code's length fits the one byte that SuccessorScript holds it in");
