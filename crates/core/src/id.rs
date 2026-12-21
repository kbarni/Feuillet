//! Stable block identifiers.

/// Identifies a block for the life of a document in memory. Never reused within one document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u64);
