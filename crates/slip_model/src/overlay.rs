//! The overlay, kind `OVLY` (`spec/edits.md` §7.1): the files of a
//! post-image and its spelling obligations (`spec/verify.md` §10.1). Work
//! package WP-061.
//!
//! Plain data, with the two lookups apply's readers need. The binary and
//! JSON forms and the invariants are in `formats`
//! (`spec/landed/edits/WP-061.md`).

use std::ops::Range;

use crate::Digest;
use crate::edits::KeyId;

/// The size and content digest of one image of a file (§7.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Content {
    pub size: u64,
    pub content: Digest,
}

/// One applied edit span of an overlay file (`OVLY` version 2;
/// `spec/edits.md` §7.1, `docs/design/notes/m4-trusted-base-gaps.md` §4.2;
/// work package WP-188): the piece's own pre-image and post-image ranges,
/// never a minimised diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OverlaySpan {
    pub pre_lo: u64,
    pub pre_hi: u64,
    pub post_lo: u64,
    pub post_hi: u64,
}

/// A file the overlay replaces (§7.1): `post` equal to `pre` is valid.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OverlayFile {
    /// Its real path: canonical (`transform::is_canonical`).
    pub path: Vec<u8>,
    pub pre: Content,
    pub post: Content,
    /// Applied edit spans (`OVLY` version 2): strictly ascending and disjoint
    /// in both coordinates (`pre_lo <= pre_hi <= pre.size`,
    /// `post_lo <= post_hi <= post.size`). Empty in version 1.
    pub spans: Vec<OverlaySpan>,
}

impl OverlayFile {
    /// The post-image coordinates of an unchanged pre-image range.
    pub fn kept_post_range(&self, lo: u64, hi: u64) -> Option<(u64, u64)> {
        let at = self.spans.partition_point(|span| span.pre_hi <= lo);
        if lo >= hi || hi > self.pre.size || self.spans.get(at).is_some_and(|span| span.pre_lo < hi)
        {
            return None;
        }
        let range = if let Some(prior) = at.checked_sub(1).and_then(|i| self.spans.get(i)) {
            let post = |pre| prior.post_hi.checked_add(pre - prior.pre_hi);
            (post(lo)?, post(hi)?)
        } else {
            (lo, hi)
        };
        (range.1 <= self.post.size).then_some(range)
    }
}

/// The pre-image offset of the post-image byte `at`, when none of the edits
/// `spans` of its file wrote it: the inverse of
/// [`OverlayFile::kept_post_range`].
pub fn kept_pre_offset(spans: &[OverlaySpan], at: u64) -> Option<u64> {
    let i = spans.partition_point(|span| span.post_hi <= at);
    if spans.get(i).is_some_and(|span| span.post_lo <= at) {
        return None;
    }
    let Some(prior) = i.checked_sub(1).and_then(|i| spans.get(i)) else { return Some(at) };
    prior.pre_hi.checked_add(at - prior.post_hi)
}

/// A spelling obligation (`spec/verify.md` §10.1). The derived order is
/// the overlay's: `(file, lo, hi, key)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Obligation {
    /// Index into the overlay's `files`.
    pub file: u64,
    pub lo: u64,
    /// `lo < hi <=` the file's `post.size`.
    pub hi: u64,
    /// The entity meant, in the key space of the pre-image.
    pub key: KeyId,
}

/// The recorded written-name role required by one reader of a D-1 candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpellingRole {
    /// Index into the overlay's ordinary `spellings`.
    pub spelling: u64,
    pub observer: Digest,
    /// Kiln `RefRole` under the plan's pin, or `DEFINITION_CANDIDATES`.
    pub role: u8,
    /// Physical pre-image range of the candidate in the spelling's file.
    pub pre_lo: u64,
    pub pre_hi: u64,
    /// True when no ordinary edit requires this slot independently of D-1.
    pub candidate_only: bool,
}

impl SpellingRole {
    /// The required proof is a complete Kiln definition-time candidate set.
    pub const DEFINITION_CANDIDATES: u8 = 255;
}

/// One member of a [`HeadObligation`]: an anchor's spelling and the
/// entity it is meant to denote (WP-385).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeadMember {
    /// The anchor's spelling: an identifier, compared whole; not empty.
    pub ident: Vec<u8>,
    /// The entity meant, in the key space of the pre-image.
    pub key: KeyId,
}

/// A head obligation (`spec/landed/verify/WP-385.md`; macro-viability
/// design §3.4): an edit wrote the namespace qualifier of names whose
/// anchor is made by `##` or delivered from a macro argument, and `hi` is
/// where the anchor's carrier ends in the post-image. The derived order is
/// the overlay's: `(file, hi, members)`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeadObligation {
    /// Index into the overlay's `files`.
    pub file: u64,
    /// `0 < hi <=` the file's `post.size`.
    pub hi: u64,
    /// Strictly ascending by `ident` (no spelling twice); not empty.
    pub members: Vec<HeadMember>,
}

/// An incurable site admitted by the migration residue budget
/// (`spec/migrate.md` §8.3), in pre-image coordinates.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ResidueSite {
    /// Canonical path of a file in the edit set and overlay.
    pub path: Vec<u8>,
    pub lo: u64,
    /// The end of the range, equal to `lo` for an insertion site.
    pub hi: u64,
    /// Expected pre-image keys, sorted and unique. May be empty.
    pub expected_entities: Vec<Digest>,
    /// Refusal reasons and causes, sorted and unique.
    pub reasons: Vec<String>,
    /// Known readers and reporting observers, sorted and unique.
    pub observers: Vec<Digest>,
}

/// One obligation of an overlay by its number ([`Overlay::obligation`]):
/// a spelling, or one member of a head obligation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObligationAt<'a> {
    Spelled(&'a Obligation),
    Head(&'a HeadObligation, &'a HeadMember),
}

impl ObligationAt<'_> {
    /// The index of its file in the overlay's `files`.
    pub fn file(&self) -> u64 {
        match self {
            ObligationAt::Spelled(o) => o.file,
            ObligationAt::Head(h, _) => h.file,
        }
    }

    /// The entity meant, in the key space of the pre-image.
    pub fn key(&self) -> KeyId {
        match self {
            ObligationAt::Spelled(o) => o.key,
            ObligationAt::Head(_, m) => m.key,
        }
    }
}

/// The overlay (§7.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Overlay {
    /// The edit set id.
    pub edits: Digest,
    /// Sorted by path, no two equal; not empty.
    pub files: Vec<OverlayFile>,
    /// Sorted by `(file, lo, hi, key)`, no two equal.
    pub spellings: Vec<Obligation>,
    /// Strictly ascending by `(file, hi)` (WP-385). Its members are
    /// obligations too, numbered after `spellings`
    /// ([`Overlay::obligation_count`]).
    pub heads: Vec<HeadObligation>,
    /// D-1 written-role requirements, strictly ascending by (spelling, observer).
    pub spelling_roles: Vec<SpellingRole>,
    /// Accepted migration residue, strictly ascending by `(path, lo, hi)`.
    pub residue: Vec<ResidueSite>,
}

impl Overlay {
    pub fn spelling_role(&self, spelling: u64, observer: Digest) -> Option<u8> {
        let index = self
            .spelling_roles
            .binary_search_by_key(&(spelling, observer), |r| (r.spelling, r.observer))
            .ok()?;
        self.spelling_roles.get(index).map(|r| r.role)
    }

    /// The index in `files` of the file at `real_path` (a binary search:
    /// `files` is sorted by path).
    pub fn find(&self, real_path: &[u8]) -> Option<usize> {
        self.files.binary_search_by(|f| f.path.as_slice().cmp(real_path)).ok()
    }

    /// The obligations of the file at `index`, as a range of indices of
    /// `spellings` (they are sorted by file); empty if it has none.
    pub fn obligations_of(&self, index: usize) -> Range<usize> {
        let index = index as u64;
        let lo = self.spellings.partition_point(|o| o.file < index);
        let hi = self.spellings.partition_point(|o| o.file <= index);
        lo..hi
    }

    /// The number of obligations a verify shard's `spellings` section
    /// numbers (`spec/verify.md` §10.4, WP-385): the `spellings`, then the
    /// members of every head obligation, head by head, in order.
    pub fn obligation_count(&self) -> usize {
        self.spellings.len() + self.heads.iter().map(|h| h.members.len()).sum::<usize>()
    }

    /// The obligation numbered `index` ([`Overlay::obligation_count`]):
    /// `None` past the last.
    pub fn obligation(&self, index: usize) -> Option<ObligationAt<'_>> {
        if let Some(o) = self.spellings.get(index) {
            return Some(ObligationAt::Spelled(o));
        }
        let mut at = index - self.spellings.len();
        for h in &self.heads {
            if let Some(m) = h.members.get(at) {
                return Some(ObligationAt::Head(h, m));
            }
            at -= h.members.len();
        }
        None
    }

    /// The obligation numbers of each head obligation's members: head `h`'s
    /// member `m` is `bases[h] + m` (after the `spellings`).
    pub fn head_bases(&self) -> Vec<usize> {
        let mut at = self.spellings.len();
        self.heads
            .iter()
            .map(|h| {
                let base = at;
                at += h.members.len();
                base
            })
            .collect()
    }

    /// The head obligations of the file at `index`, as a range of indices
    /// of `heads` (they are sorted by file); empty if it has none.
    pub fn heads_of(&self, index: usize) -> Range<usize> {
        let index = index as u64;
        let lo = self.heads.partition_point(|o| o.file < index);
        let hi = self.heads.partition_point(|o| o.file <= index);
        lo..hi
    }

    /// Whether any file of this overlay carries applied edit spans (`OVLY` v2).
    pub fn has_spans(&self) -> bool {
        self.files.iter().any(|f| !f.spans.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every byte that an edit kept comes back from its post-image place, and
    /// no written byte has one.
    #[test]
    fn kept_pre_offset_is_the_inverse_of_kept_post_range() {
        let content = |size| Content { size, content: Digest([0; 32]) };
        let span =
            |pre_lo, pre_hi, post_lo, post_hi| OverlaySpan { pre_lo, pre_hi, post_lo, post_hi };
        // Replaced by more, removed, inserted, replaced by less, at the end.
        let spans = vec![
            span(0, 2, 0, 3),
            span(5, 7, 6, 6),
            span(9, 9, 8, 11),
            span(12, 15, 14, 15),
            span(18, 20, 18, 19),
        ];
        let edited = OverlayFile { path: Vec::new(), pre: content(20), post: content(19), spans };
        let untouched = OverlayFile { spans: Vec::new(), post: content(20), ..edited.clone() };
        for file in [edited, untouched] {
            let mut kept = Vec::new();
            for pre in 0..file.pre.size {
                if let Some((post, _)) = file.kept_post_range(pre, pre + 1) {
                    assert_eq!(kept_pre_offset(&file.spans, post), Some(pre));
                    kept.push(post);
                }
            }
            for post in (0..file.post.size).filter(|post| !kept.contains(post)) {
                assert_eq!(kept_pre_offset(&file.spans, post), None, "{post}");
            }
        }
    }
}
