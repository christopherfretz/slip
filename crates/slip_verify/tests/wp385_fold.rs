//! WP-385: the fold over an overlay with head obligations
//! (`spec/landed/verify/WP-385.md` §4). Their members are obligations
//! numbered after the spellings, each of its head's file; the fold places
//! them by file as it places the spellings, and a section that names a
//! member of a file the shard did not read is refused.

mod common;

use common::{file, key, overlay, post_input, section};
use slip_model::FileRef;
use slip_model::overlay::{HeadMember, HeadObligation, Overlay};
use slip_model::spellings::{Span, Spellings};
use slip_verify::spelling::{Fold, Outcome};

/// [`overlay`]'s spellings (0, 1 of file 0; 2 of file 1) and heads, numbered
/// head by head after them: file 0's (members 3, 4), file 1's (5), file 2's
/// (6). A file's obligations are not contiguous: file 0 has 0, 1, 3, 4.
fn with_heads() -> Overlay {
    let m = |i: &str, k| HeadMember { ident: i.as_bytes().to_vec(), key: key(k) };
    let mut o = overlay();
    o.heads = vec![
        HeadObligation { file: 0, hi: 12, members: vec![m("a", 0x50), m("b", 0x51)] },
        HeadObligation { file: 1, hi: 3, members: vec![m("c", 0x52)] },
        HeadObligation { file: 2, hi: 1, members: vec![m("d", 0x53)] },
    ];
    o.validate().unwrap();
    o
}

fn inputs(o: &Overlay, read: &[usize]) -> Vec<FileRef> {
    let mut v: Vec<FileRef> = read.iter().map(|&i| post_input(o, i)).collect();
    v.push(file("/s/x.cpp", 1, 0x99));
    v.sort_by(|a, b| a.path.cmp(&b.path));
    v
}

#[test]
fn wp385_fold_numbers_members_after_the_spellings() {
    let o = with_heads();
    let mut f = Fold::new(&o);
    assert_eq!(f.len(), 7);
    // File 1 alone: its spelling (2) and its head's member (5).
    let i = inputs(&o, &[1]);
    let s = section(&o, &i, &[2, 5], &[]);
    assert_eq!(s.seen, 2);
    f.add(0, &i, &s).unwrap();
    // Files 0 and 2: spellings 0, 1, members 3, 4 (file 0) and 6 (file 2).
    let i = inputs(&o, &[0, 2]);
    let s = section(&o, &i, &[0, 1, 3, 6], &[(4, 9)]);
    assert_eq!(s.seen, 5);
    f.add(1, &i, &s).unwrap();
    let out = f.finish();
    assert!(out[..4].iter().all(Outcome::passed), "{out:?}");
    assert!(matches!(out[4], Outcome::DenotesOther { first: 1, .. }), "{out:?}");
    assert!(out[5].passed() && out[6].passed(), "{out:?}");
}

/// A member of a file the shard did not read, or a `seen` that leaves out
/// the members, is refused and changes nothing.
#[test]
fn wp385_fold_refuses_members_of_files_not_read() {
    let o = with_heads();
    let mut f = Fold::new(&o);
    let i = inputs(&o, &[1]);
    let bad = section(&o, &i, &[2, 3], &[]);
    assert!(f.add(0, &i, &bad).is_err());
    let short = Spellings {
        seen: 1,
        held: vec![Span { first: 2, count: 1 }],
        failed: vec![],
        incomplete: vec![],
    };
    assert!(f.add(0, &i, &short).is_err());
    assert!(f.finish().iter().all(|o| *o == Outcome::Unseen));
}

/// Members no shard answers stay unseen; a member answered by no section
/// never passes.
#[test]
fn wp385_fold_unanswered_members_are_unseen() {
    let o = with_heads();
    let mut f = Fold::new(&o);
    let i = inputs(&o, &[0, 1, 2]);
    f.add(0, &i, &section(&o, &i, &[0, 1, 2], &[])).unwrap();
    let out = f.finish();
    assert!(out[..3].iter().all(Outcome::passed));
    assert!(out[3..].iter().all(|o| *o == Outcome::Unseen), "{out:?}");
}

/// [`section`] with the members `incomplete` left incomplete (review round
/// 1, F2).
fn incomplete(o: &Overlay, i: &[FileRef], held: &[u64], inc: &[u64]) -> Spellings {
    Spellings { incomplete: inc.to_vec(), ..section(o, i, held, &[]) }
}

/// Review round 1, F2 (`spec/landed/verify/WP-385.md` §5): a member that
/// holds in one observer and that another read and left incomplete is
/// unseen, in either order, and whatever the other members do. A member
/// only incomplete is unseen too.
#[test]
fn wp385_fold_a_member_left_incomplete_is_unseen() {
    let o = with_heads();
    let i = inputs(&o, &[0]);
    for order in [[0, 1], [1, 0]] {
        let mut f = Fold::new(&o);
        let held = section(&o, &i, &[0, 1, 3, 4], &[]);
        let left = incomplete(&o, &i, &[0, 1], &[3]);
        for p in order {
            f.add(p, &i, if p == 0 { &held } else { &left }).unwrap();
        }
        let out = f.finish();
        assert!(out[0].passed() && out[1].passed(), "{out:?}");
        assert_eq!(out[3], Outcome::Unseen, "{order:?}: {out:?}");
        assert_eq!(out[4], Outcome::Passed { not_seen: 1 }, "{order:?}: {out:?}");
    }
    let mut f = Fold::new(&o);
    f.add(0, &i, &incomplete(&o, &i, &[], &[3, 4])).unwrap();
    assert!(f.finish()[3..5].iter().all(|o| *o == Outcome::Unseen));
}

/// A member failed in one observer and left incomplete in another fails:
/// the failure wins, in either order.
#[test]
fn wp385_fold_a_failure_wins_over_incomplete() {
    let o = with_heads();
    let i = inputs(&o, &[0]);
    for order in [[0, 1], [1, 0]] {
        let mut f = Fold::new(&o);
        let failed = section(&o, &i, &[], &[(3, 7)]);
        let left = incomplete(&o, &i, &[], &[3]);
        for p in order {
            f.add(p, &i, if p == 0 { &failed } else { &left }).unwrap();
        }
        let out = f.finish();
        assert!(
            matches!(out[3], Outcome::DenotesOther { observers: 1, first: 0, .. }),
            "{order:?}: {out:?}"
        );
    }
}

/// An incomplete index that is a spelling's, of a file not read, not one
/// of the overlay's, out of order, or also held or failed, is refused and
/// changes nothing.
#[test]
fn wp385_fold_refuses_a_bad_incomplete_index() {
    let o = with_heads();
    let i = inputs(&o, &[0]);
    let mut f = Fold::new(&o);
    let bad = [
        (incomplete(&o, &i, &[], &[0]), "not a head obligation's member"),
        (incomplete(&o, &i, &[], &[5]), "which the shard did not read"),
        (incomplete(&o, &i, &[], &[7]), "not one of the overlay's"),
        (incomplete(&o, &i, &[], &[4, 3]), "not strictly ascending"),
        (incomplete(&o, &i, &[3], &[3]), "held or failed"),
        (Spellings { incomplete: vec![3], ..section(&o, &i, &[], &[(3, 1)]) }, "held or failed"),
    ];
    for (s, why) in &bad {
        let e = f.add(0, &i, s).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
    assert!(f.finish().iter().all(|o| *o == Outcome::Unseen));
}
