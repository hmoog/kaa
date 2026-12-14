//! The bytes of a message as a key signs them.

use crate::message::MESSAGE_BYTES;

/// One signed message.
pub type MessageBytes = [u8; MESSAGE_BYTES];
