//! WP-385: the edit map of head obligations
//! (`build_into_with_obligations`, `spec/landed/verify/WP-385.md` §3): a
//! head obligation in the pre-image is mapped through the applied spans to
//! the post-image; one whose anchor an edit reaches is refused, and two at
//! one end merge.

mod common;

use common::{Mem, edit, key_id, lit, set};
use slip_apply::{ApplyError, PreHead, build_into_with_obligations};
use slip_model::Digest;
use slip_model::editset::EditSet;
use slip_model::overlay::{HeadMember, HeadObligation, Overlay};

const A: &[u8] = b"#define F(E) llvm::X86::FEATURE_##E\n";
const B: &[u8] = b"#define G(E) X86::FEATURE_##E\n";

fn m(ident: &str, k: u8) -> HeadMember {
    HeadMember { ident: ident.as_bytes().to_vec(), key: key_id(k) }
}

fn end_of(text: &[u8], needle: &str) -> u64 {
    let at = text.windows(needle.len()).position(|w| w == needle.as_bytes()).unwrap();
    (at + needle.len()) as u64
}

/// `A`'s `llvm` respelled `::mason` (three bytes longer), `B`'s `#`
/// rewritten as it is (post equal to pre).
fn sample() -> (EditSet, Digest, Mem) {
    let lo = end_of(A, "llvm") - 4;
    set(
        &[("/t/a.h", A), ("/t/b.h", B)],
        vec![edit(0, lo, lo + 4, vec![lit(b"::mason")]), edit(1, 0, 1, vec![lit(b"#")])],
    )
}

fn build(s: &EditSet, id: Digest, mem: &Mem, heads: &[PreHead]) -> Result<Overlay, ApplyError> {
    build_into_with_obligations(s, id, mem, &[], heads, &mut |_, _| Ok(()))
}

/// The end of the anchor's carrier follows the respelled qualifier; in a
/// file whose post-image is its pre-image the end is unchanged.
#[test]
fn wp385_head_end_follows_the_applied_spans() {
    let (s, id, mem) = sample();
    let ha = end_of(A, "FEATURE_##E");
    let hb = end_of(B, "FEATURE_##E");
    let heads = [
        PreHead { file: 0, hi: ha, members: vec![m("FEATURE_AVX", 1)] },
        PreHead { file: 1, hi: hb, members: vec![m("FEATURE_AVX", 1), m("FEATURE_CMOV", 2)] },
    ];
    let o = build(&s, id, &mem, &heads).unwrap();
    assert_eq!(o.files.len(), 2);
    assert_eq!(o.files[1].pre, o.files[1].post);
    assert_eq!(
        o.heads,
        [
            HeadObligation { file: 0, hi: ha + 3, members: vec![m("FEATURE_AVX", 1)] },
            HeadObligation {
                file: 1,
                hi: hb,
                members: vec![m("FEATURE_AVX", 1), m("FEATURE_CMOV", 2)]
            },
        ]
    );
    o.validate().unwrap();
    // No head obligation: no section, as before.
    assert!(build(&s, id, &mem, &[]).unwrap().heads.is_empty());
}

/// An edit that replaces the carrier's last byte reaches the anchor: the
/// obligation is refused. One right after the end does not (the end maps
/// before it), nor one before the carrier (the end moves with it).
#[test]
fn wp385_an_edit_reaching_the_anchor_is_refused() {
    let hi = end_of(A, "FEATURE_##E");
    let head = [PreHead { file: 0, hi, members: vec![m("FEATURE_AVX", 1)] }];
    for (lo, h) in [(hi - 1, hi), (hi - 2, hi + 1), (hi - 11, hi)] {
        let (s, id, mem) = set(&[("/t/a.h", A)], vec![edit(0, lo, h, vec![lit(b"Q")])]);
        let r = build(&s, id, &mem, &head);
        assert!(matches!(r, Err(ApplyError::Invalid(_))), "{lo}..{h}: {r:?}");
    }
    let (s, id, mem) = set(&[("/t/a.h", A)], vec![edit(0, hi, hi + 1, vec![lit(b"\n\n")])]);
    assert_eq!(build(&s, id, &mem, &head).unwrap().heads[0].hi, hi);
    let x86 = end_of(A, "X86") - 3;
    let (s, id, mem) = set(&[("/t/a.h", A)], vec![edit(0, x86, x86 + 3, vec![lit(b"Y")])]);
    assert_eq!(build(&s, id, &mem, &head).unwrap().heads[0].hi, hi - 2);
}

/// Two head obligations at one end merge, their members' union. The edit there
/// is one, so one spelling can be meant as two entities (WP-1055): the overlay
/// has both.
#[test]
fn wp385_heads_at_one_end_merge() {
    let (s, id, mem) = sample();
    let hi = end_of(A, "FEATURE_##E");
    let two = [
        PreHead { file: 0, hi, members: vec![m("FEATURE_CMOV", 2)] },
        PreHead { file: 0, hi, members: vec![m("FEATURE_AVX", 1), m("FEATURE_CMOV", 2)] },
    ];
    let o = build(&s, id, &mem, &two).unwrap();
    assert_eq!(o.heads.len(), 1);
    assert_eq!(o.heads[0].members, vec![m("FEATURE_AVX", 1), m("FEATURE_CMOV", 2)]);
    let both = [
        PreHead { file: 0, hi, members: vec![m("FEATURE_CMOV", 2)] },
        PreHead { file: 0, hi, members: vec![m("FEATURE_CMOV", 3)] },
    ];
    let mut members = vec![m("FEATURE_CMOV", 2), m("FEATURE_CMOV", 3)];
    members.sort();
    let o = build(&s, id, &mem, &both).unwrap();
    o.validate().unwrap();
    assert_eq!(o.heads.iter().map(|h| &h.members).collect::<Vec<_>>(), [&members]);
    // Within one obligation too, in either order.
    members.reverse();
    let one = [PreHead { file: 0, hi, members }];
    assert_eq!(build(&s, id, &mem, &one).unwrap(), o);
}

/// What a head obligation must be: a file of the set, an end within its
/// pre-image (not 0), a member, no empty spelling.
#[test]
fn wp385_malformed_heads_are_refused() {
    let (s, id, mem) = sample();
    let size = A.len() as u64;
    let bad = [
        PreHead { file: 2, hi: 1, members: vec![m("a", 1)] },
        PreHead { file: 0, hi: 0, members: vec![m("a", 1)] },
        PreHead { file: 0, hi: size + 1, members: vec![m("a", 1)] },
        PreHead { file: 0, hi: size, members: vec![] },
        PreHead { file: 0, hi: size, members: vec![m("", 1)] },
    ];
    for h in bad {
        let r = build(&s, id, &mem, std::slice::from_ref(&h));
        assert!(matches!(r, Err(ApplyError::Invalid(_))), "{h:?}: {r:?}");
    }
    // The pre-image's last byte is a valid end.
    let ok = PreHead { file: 0, hi: size, members: vec![m("a", 1)] };
    assert_eq!(build(&s, id, &mem, &[ok]).unwrap().heads[0].hi, size + 3);
}
