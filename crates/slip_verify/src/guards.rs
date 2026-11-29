//! The overlay's guards O1 and O2 (`spec/verify.md` §5.1 "What guards
//! it", §5.3), as one pure function the verify job calls in step 2. Work
//! package WP-070.
//!
//! Trusted base: a guard that passes when it should not lets a parse that
//! was not of the post-image the overlay describes, or of a pre-image the
//! map phase saw, be compared as if it were. So the function depends on no
//! order of its inputs: it sorts what it reads, and a path listed twice
//! must agree with every entry of it.

use std::fmt::Write as _;

use slip_model::overlay::OverlaySpan;
use slip_model::{FileRef, Overlay};

/// Reason for an `unverifiable` verdict when an `OVLY` version 2 file's
/// applied edit spans do not match the pre and post bytes gap by gap
/// (`spec/edits.md` §7.1, `spec/verify.md` §5.3,
/// `docs/design/notes/m4-trusted-base-gaps.md` §4.2; WP-188).
pub const SPANS_MISMATCH_REASON: &str = "overlay: spans do not match the contents";

/// Trusted-base span guard (`spec/edits.md` §7.1, `spec/verify.md` §5.3,
/// `m4-trusted-base-gaps.md` §4.2; WP-188): checks that `spans` are in bounds,
/// non-overlapping and ascending in both coordinates, and that outside `spans`
/// `pre` and `post` are byte-for-byte equal gap by gap and end with equal
/// remaining tails.
pub fn check_overlay_spans(pre: &[u8], post: &[u8], spans: &[OverlaySpan]) -> bool {
    let mut pre_cur = 0usize;
    let mut post_cur = 0usize;
    for s in spans {
        let (Ok(pre_lo), Ok(pre_hi), Ok(post_lo), Ok(post_hi)) = (
            usize::try_from(s.pre_lo),
            usize::try_from(s.pre_hi),
            usize::try_from(s.post_lo),
            usize::try_from(s.post_hi),
        ) else {
            return false;
        };
        if pre_lo < pre_cur || pre_lo > pre_hi || pre_hi > pre.len() {
            return false;
        }
        if post_lo < post_cur || post_lo > post_hi || post_hi > post.len() {
            return false;
        }
        if pre[pre_cur..pre_lo] != post[post_cur..post_lo] {
            return false;
        }
        pre_cur = pre_hi;
        post_cur = post_hi;
    }
    pre[pre_cur..] == post[post_cur..]
}

/// The guard that failed, and the path its reason names (§5.3).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum OverlayGuard {
    /// An entry of the post-image parse's `inputs` whose path the overlay
    /// names does not have the overlay's `post` size and content digest.
    O1(Vec<u8>),
    /// An entry whose path the overlay does not name, and that the pre
    /// shard's `inputs` list, does not have the size and content digest the
    /// pre shard gives it.
    O2(Vec<u8>),
}

impl OverlayGuard {
    /// The `reason` of the `unverifiable` verdict, as §5.3's table gives
    /// it; the caller cuts it as §6 says (`compare::unverifiable`).
    pub fn reason(&self) -> String {
        match self {
            OverlayGuard::O1(p) => {
                format!("post-image: {} was not read through the overlay", reason_path(p))
            }
            OverlayGuard::O2(p) => {
                format!("pre-image: {} changed since the map phase", reason_path(p))
            }
        }
    }
}

/// A path in a reason (§5.3): its bytes where they are UTF-8, each other
/// byte as `\xNN` in lower-case hexadecimal.
fn reason_path(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        for b in chunk.invalid() {
            let _ = write!(out, "\\x{b:02x}");
        }
    }
    out
}

/// O1 over every entry of `post`, then O2: the first failure in that
/// order, each in path order. `pre` and `post` are `inputs` lists: the
/// pre shard's and the post-image parse's (§5.2 step 1).
///
/// - **O1**: every entry of `post` whose path the overlay names has the
///   overlay's `post` size and content digest. An overlay entry with
///   `post == pre` is no exception.
/// - **O2**: every entry of `post` whose path the overlay does not name and
///   that `pre` lists has the size and content digest `pre` gives it.
///
/// A file in only one of the two lists is not an error, and an overlay
/// file the post-image did not read is not one. Neither list need be
/// sorted: the entries are taken in path order, and a path that `pre`
/// lists more than once must agree with each of them (one that `post`
/// lists more than once is checked once per entry).
pub fn overlay_inputs(
    pre: &[FileRef],
    post: &[FileRef],
    overlay: &Overlay,
) -> Result<(), OverlayGuard> {
    let mut post: Vec<&FileRef> = post.iter().collect();
    post.sort_by(|a, b| a.path.cmp(&b.path));
    let named = |f: &FileRef| overlay.files.iter().find(|o| o.path == f.path);
    // The overlay's files are sorted by path when it is valid; a search
    // that does not rely on it costs a scan per entry only when it is not.
    let sorted = overlay.files.windows(2).all(|w| w[0].path < w[1].path);
    let find = |f: &FileRef| {
        if sorted { overlay.find(&f.path).map(|i| &overlay.files[i]) } else { named(f) }
    };
    for f in &post {
        if let Some(o) = find(f)
            && (f.size != o.post.size || f.content != o.post.content)
        {
            return Err(OverlayGuard::O1(f.path.clone()));
        }
    }
    let mut pre: Vec<&FileRef> = pre.iter().collect();
    pre.sort_by(|a, b| a.path.cmp(&b.path));
    for f in &post {
        if find(f).is_some() {
            continue;
        }
        let lo = pre.partition_point(|p| p.path < f.path);
        let hi = pre.partition_point(|p| p.path <= f.path);
        if pre[lo..hi].iter().any(|p| p.size != f.size || p.content != f.content) {
            return Err(OverlayGuard::O2(f.path.clone()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(pre_lo: u64, pre_hi: u64, post_lo: u64, post_hi: u64) -> OverlaySpan {
        OverlaySpan { pre_lo, pre_hi, post_lo, post_hi }
    }

    #[test]
    fn check_overlay_spans_valid_and_invalid() {
        // Empty spans: equal files pass, differing files fail.
        assert!(check_overlay_spans(b"abc", b"abc", &[]));
        assert!(!check_overlay_spans(b"abc", b"abd", &[]));
        assert!(!check_overlay_spans(b"abc", b"ab", &[]));

        // Single replacement spanning the edit.
        assert!(check_overlay_spans(b"foo(legacy::x);", b"foo(acme::x);", &[span(4, 13, 4, 11)]));
        // Unchanged gap bytes changed -> rejected.
        assert!(!check_overlay_spans(b"foo(legacy::x);", b"bar(acme::x);", &[span(4, 13, 4, 11)]));
        // Tail byte changed -> rejected.
        assert!(!check_overlay_spans(b"foo(legacy::x);", b"foo(acme::x)!", &[span(4, 13, 4, 11)]));
        // Gap length mismatch -> rejected.
        assert!(!check_overlay_spans(b"foo(legacy::x);", b"foo(acme::x);", &[span(5, 13, 4, 11)]));

        // Multiple spans: replacement + insertion + deletion.
        assert!(check_overlay_spans(
            b"aaBBccDDee",
            b"aa111ccXXee",
            &[span(2, 4, 2, 5), span(6, 8, 7, 7), span(8, 8, 7, 9)]
        ));

        // Overlapping / inverted / out-of-bounds spans -> rejected.
        assert!(!check_overlay_spans(b"abcdef", b"abXXef", &[span(4, 2, 2, 4)]));
        assert!(!check_overlay_spans(b"abcdef", b"abXXef", &[span(2, 4, 4, 2)]));
        assert!(!check_overlay_spans(b"abcdef", b"abXXef", &[span(2, 7, 2, 4)]));
        assert!(!check_overlay_spans(b"abcdef", b"abXXef", &[span(2, 4, 2, 7)]));
        assert!(!check_overlay_spans(b"abcdef", b"abcdef", &[span(1, 4, 1, 4), span(3, 5, 3, 5)]));
    }
}
