//! The request: what a caller asks of the controller it names.

use kaa_core_txscript::opcodes::OpData2;
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

/// What a caller asks of the controller it names: the first push of that controller's signature
/// script. The caller is an account or a policy.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
pub struct Request {
    /// `OpData2`, the opcode that pushes the two bytes of the number.
    pub push: u8,
    /// `2 * index + spent`, little-endian. `index` is the input the caller stands at. `spent` is 1
    /// if the caller is only spent and 0 if it is changed.
    pub number: [u8; 2],
}

impl Request {
    /// The last input a caller can stand at: the number stays positive in two bytes.
    pub const LAST_CALLER: u16 = (i16::MAX as u16 - 1) / 2;

    /// The request of the caller at input `caller`, or `None` behind [`Request::LAST_CALLER`].
    pub const fn new(caller: u16, changed: bool) -> Option<Self> {
        if caller > Self::LAST_CALLER {
            return None;
        }
        Some(Self { push: OpData2, number: (2 * caller + !changed as u16).to_le_bytes() })
    }

    /// The request as script bytes.
    pub fn script(&self) -> &[u8] {
        self.as_bytes()
    }
}
