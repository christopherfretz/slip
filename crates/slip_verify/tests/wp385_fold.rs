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
    let short = Spellings { seen: 1, held: vec![Span { first: 2, count: 1 }], failed: vec![] };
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
