//! Feuillet's editing core: the document model, positions and selections, primitive operations, undo
//! history and editor commands.
//!
//! This crate does no I/O and knows nothing about the UI (see `CLAUDE.md`, rule 11). Time is passed in by
//! the caller, in seconds, so undo grouping stays testable.

pub mod anchors;
pub mod attrs;
pub mod citations;
pub mod code;
pub mod comments;
pub mod containers;
pub mod count;
pub mod diff;
pub mod editor;
pub mod figure;
pub mod find;
pub mod footnotes;
pub mod history;
pub mod i18n;
pub mod id;
pub mod inline;
pub mod keymap;
pub mod labels;
pub mod map;
pub mod math;
pub mod merge;
pub mod model;
pub mod numbering;
pub mod ops;
pub mod props;
pub mod replace;
pub mod selection;
pub mod sidebar;
pub mod slash;
pub mod spans;
pub mod table;
pub mod table_edit;
pub mod text;
pub mod typography;

pub use attrs::Attrs;
pub use containers::Family;
pub use editor::{BlockAction, Editor, Motion};
pub use id::BlockId;
pub use model::{Block, BlockKind, Document, NewBlock};
pub use selection::{Pos, Selection};
pub use spans::{Mark, Span};
pub use table::{Align, Area, Table};
pub use table_edit::{CaptionError, TableAction};
pub use typography::Typography;
