//! Keeping `[[links]]` right when a document is renamed: which documents name it, and their text with the
//! new name. Only the names in the links change, never another byte of the file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use feuillet_core::inline::{self, Token};
use feuillet_core::{BlockKind, Document};

use crate::index::{Doc, Index};

/// The new names of link targets in one document: what stands in `[[…]]` before `#` or `|`.
pub type Names = BTreeMap<String, String>;

/// The documents with links to `old`, and what those links must say once it is called `new`. Paths are
/// those after the renaming.
pub fn affected(index: &Index, old: &Path, new: &Path) -> Vec<(PathBuf, Names)> {
    let moved = |p: &Path| if p == old { new } else { p }.to_path_buf();
    let mut docs: Vec<Arc<Doc>> = index.docs().iter().map(Arc::clone).collect();
    for d in &mut docs {
        if d.path == old {
            *d = Arc::new(Doc::renamed(d, new));
        }
    }
    let after = Index::new(index.root(), docs, index.complete);
    let mut out = Vec::new();
    for d in index.docs() {
        let from = moved(&d.path);
        let mut names = Names::new();
        for l in d.links.iter().filter(|l| !l.to.target.is_empty()) {
            let to = index.resolve(&l.to.target, Some(&d.path));
            if to.is_some_and(|t| t.path == old)
                // The same words may still lead there (a change of case).
                && after.resolve(&l.to.target, Some(&from)).is_none_or(|t| t.path != new)
                && let Some(name) = after.link_name(new, Some(&from))
            {
                names.insert(l.to.target.clone(), name);
            }
        }
        if !names.is_empty() {
            out.push((from, names));
        }
    }
    out
}

/// The characters that end the target of a link; `\` comes before `|` in a table.
const ENDS: [char; 4] = ['#', '|', ']', '\\'];

/// Changes the targets of the links in `text` that `names` has. `None` when it can't be done without
/// touching something else (the same words in a code block, say).
pub fn relink(text: &str, names: &Names) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("[[") {
        let (before, link) = rest.split_at(at + 2);
        out.push_str(before);
        rest = link;
        let Some(end) = link.find(ENDS) else { break };
        let target = &link[..end];
        out.push_str(names.get(target.trim()).map_or(target, String::as_str));
        rest = &link[end..];
    }
    out.push_str(rest);

    // The result must read as the same document, but for these links.
    let (old, new) = (feuillet_md::read(text), feuillet_md::read(&out));
    let wanted: Vec<(BlockKind, String)> = blocks(&old, |b| renamed(b, names));
    (old.front_matter == new.front_matter && wanted == blocks(&new, |b| b.text.clone()))
        .then_some(out)
}

fn blocks(
    doc: &Document,
    text: impl Fn(&feuillet_core::Block) -> String,
) -> Vec<(BlockKind, String)> {
    let of = |b: &feuillet_core::Block| (b.kind.clone(), text(b));
    doc.blocks().iter().map(of).collect()
}

/// A block's text with the new names in its links.
fn renamed(b: &feuillet_core::Block, names: &Names) -> String {
    let mut chars: Vec<char> = b.text.chars().collect();
    for f in inline::tokens(b).into_iter().rev() {
        let Token::Wiki(w) = &f.token else { continue };
        let Some(name) = names.get(&w.target) else {
            continue;
        };
        let link = &chars[f.start..f.end];
        let Some(open) = link.iter().position(|c| *c == '[') else {
            continue;
        };
        let from = f.start + open + 2;
        let Some(len) = chars[from..].iter().position(|c| ENDS.contains(c)) else {
            continue;
        };
        chars.splice(from..from + len, name.chars());
    }
    chars.into_iter().collect()
}
