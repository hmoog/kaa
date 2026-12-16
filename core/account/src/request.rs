//! The request: what a caller asks of the controller it relies on.

use kaa_core_txscript::opcodes::OpData2;
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

/// The first push of a controller's signature script: what its caller asks of it.
///
/// The caller is the account or the policy that names the controller. Its script finds the
/// controller among the inputs by covenant ID and requires that the controller's signature script
/// start with these three bytes: the opcode that pushes two bytes, then the caller's input index
/// and whether the caller is changed or only spent. So the first argument of a controller's witness
/// says which input relies on it and for what, and a controller answers one caller in a
/// transaction.
///
/// What a change is, the caller says by its own rules. An account is changed when it comes back
/// naming another controller, or closes ([`crate::Account::request`]). A controller that is asked
/// about a change, or is changed itself, asks the controller it relies on about a change in turn.
/// Which requests a controller answers is its own rule: a sigscheme answers every request, since
/// its signature covers the whole transaction.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
pub struct Request {
    /// `OpData2`, which pushes the number.
    pub push: u8,
    /// `2 * index + spent`, little-endian: the caller's input index, and the last bit, which is
    /// set when the caller is only spent and clear when it is changed. A script tells "the
    /// same" in one opcode and "another" in two, so the bit that is set says "the same". A
    /// controller written in Argent takes the number as `byte[2]`.
    pub number: [u8; 2],
}

impl Request {
    /// The last input a caller can stand at: the number stays positive in two bytes.
    pub const LAST_CALLER: u16 = (i16::MAX as u16 - 1) / 2;

    /// The request of the caller at input `caller`. `None` for a caller behind
    /// [`Request::LAST_CALLER`], which no script can ask from.
    pub const fn new(caller: u16, changed: bool) -> Option<Self> {
        if caller > Self::LAST_CALLER {
            return None;
        }
        Some(Self { push: OpData2, number: (2 * caller + !changed as u16).to_le_bytes() })
    }

    /// The request as script bytes: what the controller's signature script starts with.
    pub fn script(&self) -> &[u8] {
        self.as_bytes()
    }
}
