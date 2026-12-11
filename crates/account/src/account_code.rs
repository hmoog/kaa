//! The account's code: what its script holds after the controller.

use kaa_script::{Asm, Assembled};
use kaspa_txscript::opcodes::codes::{Op0, OpAuthOutputIdx, OpTxInputIndex};

use crate::AccountRule::{self, *};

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
///     NoSuccessor             []                   -> [true or false]
/// ```
///
/// A next controller of zero closes the account: it is spent with its
/// controller for the last time and does not come back. So the account
/// never comes to name zero, and whatever the controller approves, the
/// account's value included, leaves.
///
/// The bytes are open: a test puts other code in place of a rule
/// ([`AccountRule::block`]) to show what it stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountCode(pub [u8; AccountCode::LEN]);

impl Default for AccountCode {
    /// The standard code.
    fn default() -> Self {
        AccountCode(AccountCode::STANDARD.bytes)
    }
}

impl AccountCode {
    /// The length of the code. [`AccountRule::SuccessorNamesNext`] holds it,
    /// and the layout below adds up to it.
    pub const LEN: usize = 55;

    /// The code of every standard account, the rules laid out as the
    /// script runs them, and where each rule stands in it.
    pub const STANDARD: Assembled<{ AccountCode::LEN }, { AccountRule::COUNT }> = Asm::assemble(&[
        ControllerRightAfter.asm(),
        Asm::If {
            condition: &[NextIsNonzero.asm()],
            then: &[
                NextIs32Bytes.asm(),
                OneSuccessor.asm(),
                // [next] -> [next, i]: the index among the outputs of the one
                // the account's input authorizes, which the two rules after
                // it read.
                Asm::Ops(&[OpTxInputIndex, Op0, OpAuthOutputIdx]),
                ValueIsKept.asm(),
                SuccessorNamesNext.asm(),
            ],
            otherwise: &[NoSuccessor.asm()],
        },
    ]);

    /// Whether this is the standard code.
    pub fn is_standard(&self) -> bool {
        self.0 == AccountCode::STANDARD.bytes
    }
}

const _: () = assert!(AccountCode::LEN < 0x80, "the code's length fits the one byte that SuccessorNamesNext holds it in");
