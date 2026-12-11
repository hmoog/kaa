//! The account's script: one output that names its controller, written
//! opcode by opcode.
//!
//! The script is `OpData32`, a 32-byte slot that holds the covenant ID of
//! the controller, and the code after it, the same for every account
//! ([`Account::CODE`]). Its output carries the P2SH hash of the script.
//!
//! The code is a short run of blocks, and each block below has a comment
//! that says what it checks and what it does to the stack. A stack is
//! written bottom first: `[next, i]` has `i` on top. Every rule is a block
//! of its own ([`AccountRule::block`]), so that a test can put other code in
//! its place, in the bytes [`Account::redeem`], and show what the rule
//! stops.
//!
//! The account's script, block by block. Its witness pushes `next`, the
//! controller the account names next:
//!
//! ```text
//! OpData32 <controller>     [next]               -> [next, controller]
//! CONTROLLER_RIGHT_AFTER    [next, controller]   -> [next]
//! ZERO_CLOSES               [next]               -> [next]; zero goes to OpElse
//!     NEXT_IS_32_BYTES      [next]               -> [next]
//!     ONE_SUCCESSOR         [next]               -> [next]
//!     FIND_SUCCESSOR        [next]               -> [next, i]
//!     VALUE_IS_KEPT         [next, i]            -> [next, i]
//!     NEXT_AS_PUSH          [next, i]            -> [i, 0x20 || next]
//!     own_code(tail)        [i, 0x20 || next]    -> [i, script]
//!     AS_P2SH               [i, script]          -> [i, P2SH script]
//!     SUCCESSOR_HOLDS_IT    [i, P2SH script]     -> [true or false]
//! OpElse
//!     CLOSED_FOR_GOOD       [next]               -> [true or false]
//! OpEndIf
//! ```

use std::ops::Range;

use kaspa_consensus_core::{Hash, tx::ScriptPublicKey};
use kaspa_txscript::{opcodes::codes::*, pay_to_script_hash_script, pay_to_script_hash_signature_script};

use crate::Error;

mod account_rule;
mod account_update;

pub use account_rule::AccountRule;
pub use account_update::AccountUpdate;

/// The account's script, naming a controller: its bytes, with the covenant
/// ID of the controller in the slot.
///
/// An account is a covenant ID, carried by one output that holds this
/// script. The ID is not part of it. Consensus derives the ID from the
/// account's opening, which commits to these bytes, so the script exists
/// before the ID does. The account's address is what takes the ID
/// ([`crate::Address`]).
///
/// [`Account::new`] gives the standard script naming a controller, and
/// [`Account::default`] the standard script with zero in the slot, which
/// no account comes to hold. The bytes are open: a test puts other code in
/// place of a rule, or zero in the slot, to show what the rule stops.
/// [`Account::is_standard`] tells whether the code is the standard code,
/// and the openings of kaa-devkit-argent refuse zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Account {
    /// The script: `OpData32`, the slot ([`Account::SLOT`]), and the code
    /// ([`Account::CODE`] in a standard account). The hash of
    /// [`Account::script`] covers these bytes.
    pub redeem: [u8; Account::LEN],
}

impl Default for Account {
    /// The standard script with zero in the slot. No account comes to hold
    /// it: zero closes the account, and [`Account::update`] refuses it.
    fn default() -> Self {
        Self { redeem: Account::EMPTY }
    }
}

impl Account {
    /// Where the slot stands in the script: right after the `OpData32` that
    /// pushes it.
    pub const SLOT: Range<usize> = 1..33;

    /// The code after the slot: the same for every standard account.
    pub const CODE: [u8; Account::CODE_LEN] = Account::concat(&Account::BLOCKS);

    /// The length of the script.
    pub const LEN: usize = Account::SLOT.end + Account::CODE_LEN;

    /// The standard account naming `controller`. Refused for zero.
    pub fn new(controller: Hash) -> Result<Self, Error> {
        Self::default().with_controller(controller)
    }

    /// The controller it names: the covenant ID in its slot.
    pub fn controller(&self) -> Hash {
        Hash::from_slice(&self.redeem[Self::SLOT])
    }

    /// The P2SH script of the account's output.
    pub fn script(&self) -> ScriptPublicKey {
        pay_to_script_hash_script(&self.redeem)
    }

    /// The account updated to name `controller` next: the account its
    /// successor holds, its code unchanged, and the signature script that
    /// spends this account and leaves that successor. Refused for zero,
    /// which closes the account instead ([`Account::close`]).
    ///
    /// The signature script holds no secret: the account only looks for
    /// the output it names, right after it among the inputs. It accepts
    /// the account's own ID as `controller`. An account that names itself
    /// can never be spent again, and only a caller that knows the ID can
    /// refuse that.
    pub fn update(&self, controller: Hash) -> Result<AccountUpdate, Error> {
        let successor = self.with_controller(controller)?;
        Ok(AccountUpdate { successor, unlock: self.unlock(Some(controller)) })
    }

    /// The signature script that spends the account for the last time: it
    /// names no controller next, and the account closes. It does not come
    /// back, and its value goes wherever its controller approves.
    pub fn close(&self) -> Vec<u8> {
        self.unlock(None)
    }

    /// Whether its code after the slot is the standard code,
    /// [`Account::CODE`].
    pub fn is_standard(&self) -> bool {
        self.redeem[Self::SLOT.end..] == Account::CODE
    }

    /// The account naming `controller` instead, its code unchanged.
    /// Refused for zero.
    fn with_controller(mut self, controller: Hash) -> Result<Self, Error> {
        if controller == Hash::default() {
            return Err(Error::ZeroController);
        }
        self.redeem[Self::SLOT].copy_from_slice(&controller.as_bytes());
        Ok(self)
    }

    /// The signature script that spends the account naming `next` as its
    /// next controller, `None` to close it. The witness is the one push the
    /// script reads: the 32 bytes of the controller, or an empty push, which
    /// reads as false and takes the branch that closes. Then the script
    /// itself, as P2SH asks.
    fn unlock(&self, next: Option<Hash>) -> Vec<u8> {
        let witness = match next {
            Some(controller) => [&[OpData32][..], &controller.as_bytes()].concat(),
            None => vec![OpFalse],
        };
        pay_to_script_hash_signature_script(self.redeem.to_vec(), witness).expect("the account's script fits one push")
    }
}

/// The code, block by block.
impl Account {
    /// `[next, controller] -> [next]`. The input right after the account
    /// carries the covenant ID of the controller the account names. Rule
    /// [`AccountRule::ControllerRightAfter`].
    const CONTROLLER_RIGHT_AFTER: &[u8] = &[OpTxInputIndex, Op1Add, OpInputCovenantId, OpEqualVerify];

    /// `[next] -> [next]`, and the branch to take. A next controller that reads
    /// as false, an empty push or 32 zero bytes, takes the branch after
    /// `OpElse` and closes the account. Any other goes on below. Rule
    /// [`AccountRule::ZeroCloses`].
    const ZERO_CLOSES: &[u8] = &[OpDup, OpIf];

    /// `[next] -> [next]`. The next controller is 32 bytes: in the successor's
    /// script it is a 32-byte push, and a longer one would run into the code
    /// after it. Rule [`AccountRule::NextIs32Bytes`].
    const NEXT_IS_32_BYTES: &[u8] = &[OpSize, OpData1, 32, OpNumEqualVerify];

    /// `[next] -> [next]`. The account's input authorizes exactly one output:
    /// its successor. Rule [`AccountRule::OneSuccessor`].
    const ONE_SUCCESSOR: &[u8] = &[OpTxInputIndex, OpAuthOutputCount, Op1, OpNumEqualVerify];

    /// `[next] -> [next, i]`. The index of that output among the outputs. No
    /// rule: the blocks after it read the output it finds.
    const FIND_SUCCESSOR: &[u8] = &[OpTxInputIndex, Op0, OpAuthOutputIdx];

    /// `[next, i] -> [next, i]`. The successor holds the account's value. Rule
    /// [`AccountRule::ValueIsKept`].
    const VALUE_IS_KEPT: &[u8] = &[OpDup, OpTxOutputAmount, OpTxInputIndex, OpTxInputAmount, OpNumEqualVerify];

    // The next four blocks are rule `AccountRule::SuccessorScript`: the
    // successor holds this script with `next` in the slot. They build that
    // script, hash it into a P2SH script, and compare.

    /// `[next, i] -> [i, 0x20 || next]`. The slot of the successor's script:
    /// `OpData32` followed by the next controller.
    const NEXT_AS_PUSH: &[u8] = &[OpSwap, OpData1, 32, OpSwap, OpCat];

    /// `[i, 0x20 || next] -> [i, successor's script]`. Appends the code after
    /// the slot, `tail` bytes, which the script reads back from the end of its
    /// own signature script. In P2SH the last push of a signature script is
    /// the script it runs, whose hash the input's output holds, so those bytes
    /// are this script's own and nobody else's. `0x80 | tail` is `-tail` as a
    /// number of the script engine.
    const fn own_code(tail: u8) -> [u8; 10] {
        [OpTxInputIndex, OpDup, OpTxInputScriptSigLen, OpDup, OpData1, 0x80 | tail, OpAdd, OpSwap, OpTxInputScriptSigSubstr, OpCat]
    }

    /// `[i, script] -> [i, its P2SH script]`. The script public key of an
    /// output that holds `script`, as `OpTxOutputSpk` gives it: version 0
    /// (`00 00`), `OpBlake2b` (`aa`), a 32-byte push (`20`), the script's hash,
    /// `OpEqual` (`87`).
    const AS_P2SH: &[u8] = &[OpBlake2b, OpData4, 0x00, 0x00, 0xaa, 0x20, OpSwap, OpCat, OpData1, 0x87, OpCat];

    /// `[i, P2SH script] -> [true or false]`. The successor holds it.
    const SUCCESSOR_HOLDS_IT: &[u8] = &[OpSwap, OpTxOutputSpk, OpEqual];

    /// `[next] -> [true or false]`, in the branch for zero. The account's input
    /// authorizes no output: a closed account does not come back. Rule
    /// [`AccountRule::ClosedForGood`].
    const CLOSED_FOR_GOOD: &[u8] = &[OpDrop, OpTxInputIndex, OpAuthOutputCount, OpNot];

    /// The account's blocks in order, each with the rule it belongs to, given
    /// the bytes of [`Account::own_code`]. A next controller that reads as
    /// false, zero, closes the account: it is spent with its controller for
    /// the last time and does not come back. So the account never comes to
    /// name zero, and whatever the controller approves, the account's value
    /// included, leaves.
    const fn blocks(own_code: &[u8; 10]) -> [(Option<AccountRule>, &[u8]); 13] {
        use AccountRule::*;
        [
            (Some(ControllerRightAfter), Account::CONTROLLER_RIGHT_AFTER),
            (Some(ZeroCloses), Account::ZERO_CLOSES),
            (Some(NextIs32Bytes), Account::NEXT_IS_32_BYTES),
            (Some(OneSuccessor), Account::ONE_SUCCESSOR),
            (None, Account::FIND_SUCCESSOR),
            (Some(ValueIsKept), Account::VALUE_IS_KEPT),
            (Some(SuccessorScript), Account::NEXT_AS_PUSH),
            (Some(SuccessorScript), own_code),
            (Some(SuccessorScript), Account::AS_P2SH),
            (Some(SuccessorScript), Account::SUCCESSOR_HOLDS_IT),
            (None, &[OpElse]),
            (Some(ClosedForGood), Account::CLOSED_FOR_GOOD),
            (None, &[OpEndIf]),
        ]
    }

    /// The length of the code after the slot. The code holds it, in
    /// [`Account::own_code`], whose own length does not depend on it.
    const CODE_LEN: usize = {
        let len = Account::total(&Account::blocks(&[0; 10]));
        assert!(len < 0x80, "the account's code after its slot fits a one-byte length");
        len
    };

    /// The blocks as the script holds them.
    const BLOCKS: [(Option<AccountRule>, &'static [u8]); 13] = Account::blocks(&Account::own_code(Account::CODE_LEN as u8));

    /// The standard script with zero in its slot.
    const EMPTY: [u8; Account::LEN] = {
        let mut script = [0; Account::LEN];
        script[0] = OpData32;
        let mut at = 0;
        while at < Account::CODE_LEN {
            script[Account::SLOT.end + at] = Account::CODE[at];
            at += 1;
        }
        script
    };

    /// How many bytes `blocks` hold together.
    const fn total(blocks: &[(Option<AccountRule>, &[u8])]) -> usize {
        let (mut sum, mut at) = (0, 0);
        while at < blocks.len() {
            sum += blocks[at].1.len();
            at += 1;
        }
        sum
    }

    /// `blocks` one after another.
    const fn concat<const N: usize>(blocks: &[(Option<AccountRule>, &[u8])]) -> [u8; N] {
        assert!(Account::total(blocks) == N, "the blocks fill the code");
        let mut code = [0; N];
        let (mut end, mut block) = (0, 0);
        while block < blocks.len() {
            let bytes = blocks[block].1;
            let mut at = 0;
            while at < bytes.len() {
                code[end] = bytes[at];
                end += 1;
                at += 1;
            }
            block += 1;
        }
        code
    }
}
