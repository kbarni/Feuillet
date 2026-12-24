//! The writing assistant (design §2.6, CLAUDE.md rule 22a): sends a passage of the document to a server the
//! user set up, and reads its answer. Nothing here runs by itself: one [`Job`] is one request, to
//! that server only (sent again if the server refuses what it says about reasoning), holding the passage, its language, our instructions, and what
//! the user asks in their own words. The model is given no tools, and
//! nothing is logged.

mod client;
mod conversation;
mod effort;
mod job;
mod key;
mod passage;
mod server;
mod suggestions;
mod task;

pub use client::{Cancel, Error, ask};
pub use conversation::{Conversation, Exchange};
pub use effort::Refused;
pub use job::{Job, Outcome, Trouble, keyring_trouble};
pub use key::{Key, KeyStore, VARIABLE};
pub use passage::{Passage, Rewrite, Unusable};
pub use server::{Address, BadAddress, Server};
pub use suggestions::{Pieces, Suggestion, Suggestions};
pub use task::Task;
