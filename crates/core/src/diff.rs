//! Which blocks of one version of a document match which blocks of another, so replacing a document's
//! content (a reload from disk) edits only what changed and keeps the ids of the other blocks.

use crate::model::Block;

/// Above this many pairs to compare, blocks between the common start and end are paired in order.
const MAX_PAIRS: usize = 1_000_000;

fn same(a: &Block, b: &Block) -> bool {
    a.kind == b.kind && a.indent == b.indent && a.text == b.text && a.spans == b.spans
}

/// For each block of `new`, the index of the `old` block it continues, or `None` for a new block. The
/// indices increase. Unchanged blocks are matched first; changed blocks between them are paired in order.
/// Two non-empty lists always share at least one pair.
pub(crate) fn match_blocks(old: &[Block], new: &[Block]) -> Vec<Option<usize>> {
    let start = old.iter().zip(new).take_while(|(a, b)| same(a, b)).count();
    let (old_mid, new_mid) = (&old[start..], &new[start..]);
    let end = old_mid
        .iter()
        .rev()
        .zip(new_mid.iter().rev())
        .take_while(|(a, b)| same(a, b))
        .count();
    let (n, m) = (old_mid.len() - end, new_mid.len() - end);
    let mut unchanged: Vec<(usize, usize)> = (0..start).map(|i| (i, i)).collect();
    if n.saturating_mul(m) <= MAX_PAIRS {
        let common = common_blocks(&old_mid[..n], &new_mid[..m]);
        unchanged.extend(common.into_iter().map(|(i, j)| (start + i, start + j)));
    }
    unchanged.extend((0..end).map(|k| (start + n + k, start + m + k)));

    let mut out = vec![None; new.len()];
    let (mut i, mut j) = (0, 0);
    for (a, b) in unchanged.into_iter().chain([(old.len(), new.len())]) {
        for (x, y) in (i..a).zip(j..b) {
            out[y] = Some(x);
        }
        if b < new.len() {
            out[b] = Some(a);
        }
        (i, j) = (a + 1, b + 1);
    }
    out
}

/// The longest common subsequence of equal blocks, as (old, new) indices.
fn common_blocks(old: &[Block], new: &[Block]) -> Vec<(usize, usize)> {
    let (n, m) = (old.len(), new.len());
    let w = m + 1;
    // `len[i * w + j]`: the length of the longest common subsequence of `old[i..]` and `new[j..]`.
    let mut len = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            len[i * w + j] = if same(&old[i], &new[j]) {
                len[(i + 1) * w + j + 1] + 1
            } else {
                len[(i + 1) * w + j].max(len[i * w + j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if same(&old[i], &new[j]) {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if len[(i + 1) * w + j] >= len[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The changed part between two texts, in chars: where it starts, and its end in `old` and in `new`.
pub(crate) fn changed_range(old: &str, new: &str) -> (usize, usize, usize) {
    let start = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let (n, m) = (old.chars().count(), new.chars().count());
    let end = old
        .chars()
        .rev()
        .zip(new.chars().rev())
        .take(n.min(m) - start)
        .take_while(|(a, b)| a == b)
        .count();
    (start, n - end, m - end)
}
