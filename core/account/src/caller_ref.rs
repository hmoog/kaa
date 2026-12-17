//! The caller reference: how a controller's signature script names its caller.

use kaa_core_txscript::opcodes::OpData2;
use zerocopy::{Immutable, IntoBytes};

/// A reference to the caller of a controller: the first push of that controller's signature script.
/// It names the input the caller stands at and says whether the caller is only spent or changed.
/// The caller is an account or a policy.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(IntoBytes, Immutable)]
pub struct CallerRef {
    /// `OpData2`, the opcode that pushes the two bytes of the number.
    push: u8,
    /// `2 * index + spent`, little-endian. `index` is the input the caller stands at. `spent` is 1
    /// if the caller is only spent and 0 if it is changed.
    number: [u8; 2],
}

impl CallerRef {
    /// The reference to the caller at input `index`, or `None` behind [`CallerRef::LAST_INDEX`].
    pub const fn new(index: u16, changed: bool) -> Option<Self> {
        if index > Self::LAST_INDEX {
            return None;
        }
        Some(Self { push: OpData2, number: (2 * index + !changed as u16).to_le_bytes() })
    }

    /// The reference as script bytes.
    pub fn script(&self) -> &[u8] {
        self.as_bytes()
    }

    /// The two bytes the reference pushes: `2 * index + spent`, little-endian.
    pub const fn number(&self) -> [u8; 2] {
        self.number
    }

    /// The last input a caller can stand at: the number stays positive in two bytes.
    pub const LAST_INDEX: u16 = (i16::MAX as u16 - 1) / 2;
}
