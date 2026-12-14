//! The bytes of a message as a key signs them.

use crate::SpendMessage;

/// One signed message.
pub type MessageBytes = [u8; SpendMessage::LEN];
