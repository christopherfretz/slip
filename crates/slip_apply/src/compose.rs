//! The text of a range and expansions (`spec/edits.md` §7.1
//! "What the edits mean", step 5).
//!
//! For one post-image: the edits it needs (its outermost edits and,
//! through every copy, the edits each copy carries), the files they read,
//! then each expansion in the layout's order, each held until its last use.
//! Spelling and dependent landings are computed by [`slip_model::landings`].

use std::collections::BTreeMap;

use slip_model::edits::Piece;
use slip_model::landings::Layout;

use crate::ApplyError;
use crate::Files;
use crate::build::read_checked;

/// The state kept across the post-images of one build: per-edit marks,
/// use counts and expansions, reset by epoch, so one post-image costs what
/// its own edits cost.
#[derive(Debug)]
pub(crate) struct Work<'a, 'b> {
    lay: &'b Layout<'a>,
    position: Vec<usize>,
    mark: Vec<u32>,
    epoch: u32,
    uses: Vec<usize>,
    expansions: Vec<Option<Vec<u8>>>,
}

impl<'a, 'b> Work<'a, 'b> {
    pub fn new(lay: &'b Layout<'a>) -> Work<'a, 'b> {
        let n = lay.edits();
        let mut position = vec![0; n];
        for (k, &e) in lay.order.iter().enumerate() {
            position[e] = k;
        }
        Work {
            lay,
            position,
            mark: vec![0; n],
            epoch: 0,
            uses: vec![0; n],
            expansions: (0..n).map(|_| None).collect(),
        }
    }

    /// The post-image bytes of file `f`.
    pub fn post_image(&mut self, f: usize, files: &dyn Files) -> Result<Vec<u8>, ApplyError> {
        let lay = self.lay;
        self.epoch += 1;
        let epoch = self.epoch;
        // The edits this post-image needs, and how often each is used.
        let mut needed = Vec::new();
        let mut stack = Vec::new();
        for &r in &lay.children[lay.root(f)] {
            self.mark[r] = epoch;
            self.uses[r] = 1;
            needed.push(r);
            stack.push(r);
        }
        while let Some(e) = stack.pop() {
            for c in lay.copies_of(e) {
                for &m in lay.carried(c) {
                    if self.mark[m] != epoch {
                        self.mark[m] = epoch;
                        self.uses[m] = 0;
                        needed.push(m);
                        stack.push(m);
                    }
                    self.uses[m] += 1;
                }
            }
        }
        // The files they read, in path order.
        let mut bytes: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        for g in lay.files_needed(f, &needed) {
            bytes.insert(g, read_checked(lay.set, g, files)?);
        }
        needed.sort_unstable_by_key(|&e| self.position[e]);
        for &e in &needed {
            let x = self.expand(e, &bytes);
            debug_assert_eq!(
                x.len() as u64,
                lay.lengths[e],
                "an expansion has its planned length"
            );
            self.expansions[e] = Some(x);
        }
        let size = lay.set.files[f].size;
        let roots = &lay.children[lay.root(f)];
        let mut post = Vec::new();
        self.text(&mut post, &bytes[&f], roots, 0, size);
        debug_assert!(
            needed.iter().all(|&e| self.expansions[e].is_none()),
            "every expansion was used"
        );
        Ok(post)
    }

    /// The expansion of edit `e`: its pieces in order.
    fn expand(&mut self, e: usize, bytes: &BTreeMap<usize, Vec<u8>>) -> Vec<u8> {
        let lay = self.lay;
        let mut out = Vec::new();
        let mut copy = lay.copy_at[e];
        for p in &lay.edit(e).pieces {
            match p {
                Piece::Literal(b) => out.extend_from_slice(b),
                Piece::Spelled { text, .. }
                | Piece::Identifier { text, .. }
                | Piece::Dependent { text, .. } => out.extend_from_slice(text),
                Piece::Copy(_) => {
                    let c = lay.copies[copy];
                    copy += 1;
                    self.text(&mut out, &bytes[&c.file], lay.carried(&c), c.lo, c.hi);
                }
            }
        }
        out
    }

    /// Appends the text of `[lo, hi)` of `file` to `out`: its bytes with
    /// each edit of `carried` (the edits properly inside the range and
    /// within no other edit properly inside it, ascending) replaced by its
    /// expansion. Each expansion used is released after its last use.
    fn text(&mut self, out: &mut Vec<u8>, file: &[u8], carried: &[usize], lo: u64, hi: u64) {
        let lay = self.lay;
        let mut at = lo as usize;
        for &m in carried {
            let edit = lay.edit(m);
            out.extend_from_slice(&file[at..edit.lo as usize]);
            let x = self.expansions[m]
                .as_ref()
                .unwrap_or_else(|| unreachable!("edit {m} is expanded before it is used"));
            out.extend_from_slice(x);
            self.uses[m] -= 1;
            if self.uses[m] == 0 {
                self.expansions[m] = None;
            }
            at = edit.hi as usize;
        }
        out.extend_from_slice(&file[at..hi as usize]);
    }
}
