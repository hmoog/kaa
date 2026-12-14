//! The exact bytes a one-time key signs for this sigscheme.
//!
//! `contracts/sigscheme.ag` rebuilds the message from its witness and from transaction
//! introspection. The encodings here must match it exactly. `docs/protocol.md` specifies each
//! field.

mod message_bytes;
mod message_error;
mod spend_message;

pub use message_bytes::MessageBytes;
pub use message_error::MessageError;
pub use spend_message::SpendMessage;
