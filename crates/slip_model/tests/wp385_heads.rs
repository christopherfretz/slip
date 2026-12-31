//! WP-385: the overlay's head obligations (`spec/landed/verify/WP-385.md`
//! §2): the critical section `heads` (id 2), present only when there is
//! one; its invariants and the order of their checks; the numbering of
//! obligations a verify shard's `spellings` section uses.

use slip_model::Digest;
use slip_model::container::{Reader, Writer};
use slip_model::formats::{dump, undump};
use slip_model::json;
use slip_model::overlay::{
    Content, HeadMember, HeadObligation, Obligation, ObligationAt, Overlay, OverlayFile,
    OverlaySpan, SpellingRole,
};
use slip_model::wire::{Encoder, ErrorKind};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn member(ident: &str, key: u8) -> HeadMember {
    HeadMember { ident: ident.as_bytes().to_vec(), key: d(key) }
}

fn file(path: &[u8], post: u64) -> OverlayFile {
    OverlayFile {
        path: path.to_vec(),
        pre: Content { size: 100, content: d(0x51) },
        post: Content { size: post, content: d(0x61) },
        spans: Vec::new(),
    }
}

/// Three files; spellings in the first and third, heads in the first and
/// second (two in the first).
fn overlay() -> Overlay {
    Overlay {
        edits: d(4),
        files: vec![file(b"/s/a.cc", 98), file(b"/s/a.h", 60), file(b"/s/b.h", 41)],
        spellings: vec![
            Obligation { file: 0, lo: 10, hi: 11, key: d(0x10) },
            Obligation { file: 2, lo: 0, hi: 1, key: d(0x11) },
        ],
        heads: vec![
            HeadObligation {
                file: 0,
                hi: 40,
                members: vec![member("FEATURE_AVX", 0x20), member("FEATURE_CMOV", 0x21)],
            },
            HeadObligation { file: 0, hi: 98, members: vec![member("vp_add", 0x22)] },
            HeadObligation {
                file: 1,
                hi: 1,
                members: vec![member("a", 0x23), member("b", 0x23), member("c", 0x24)],
            },
        ],
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    }
}

/// `x`'s file written without checking it: the overlay section of `x`
/// without heads (valid), then `x`'s heads as the section's wire form.
fn raw(x: &Overlay) -> Vec<u8> {
    let bare = Overlay { heads: Vec::new(), ..x.clone() };
    let bytes = bare.to_bytes();
    let r = Reader::open(&bytes, Overlay::KIND, Overlay::VERSION).unwrap();
    let mut w = Writer::new(Overlay::KIND, r.version());
    w.section(1, r.section(1).unwrap());
    let mut e = Encoder::new();
    e.count(x.heads.len());
    for h in &x.heads {
        e.uv(h.file).uv(h.hi).count(h.members.len());
        for m in &h.members {
            e.bytes(&m.ident).digest(&m.key);
        }
    }
    w.section(2, e.as_bytes());
    w.finish()
}

fn parse(text: &str) -> json::Value {
    json::parse(text.as_bytes()).unwrap()
}

#[test]
fn d1_roles_bind_one_ordinary_spelling_and_observer() {
    let mut x = overlay();
    x.files[0].spans = vec![
        OverlaySpan { pre_lo: 0, pre_hi: 0, post_lo: 0, post_hi: 3 },
        OverlaySpan { pre_lo: 95, pre_hi: 100, post_lo: 98, post_hi: 98 },
    ];
    x.spelling_roles = vec![
        SpellingRole {
            spelling: 0,
            observer: d(1),
            role: 0,
            pre_lo: 7,
            pre_hi: 8,
            candidate_only: true,
        },
        SpellingRole {
            spelling: 0,
            observer: d(2),
            role: 4,
            pre_lo: 7,
            pre_hi: 8,
            candidate_only: true,
        },
    ];
    x.validate().unwrap();
    let bytes = x.to_bytes();
    let r = Reader::open(&bytes, Overlay::KIND, Overlay::VERSION).unwrap();
    assert_eq!(r.ids().collect::<Vec<_>>(), vec![1, 2, 4]);
    assert_eq!(Overlay::from_bytes(&bytes).unwrap(), x);
    assert_eq!(Overlay::from_json(&x.to_json()).unwrap(), x);
    assert_eq!(undump(&parse(&dump(&bytes).unwrap())).unwrap(), bytes);
    assert_eq!(x.spelling_role(0, d(1)), Some(0));
    assert_eq!(x.spelling_role(0, d(2)), Some(4));
    assert_eq!(x.spelling_role(1, d(1)), None);

    x.spelling_roles[1].pre_lo = 6;
    assert!(x.validate().is_err(), "a role's range misses the exact post-image placement");
    x.spelling_roles[1].pre_lo = 7;
    x.spelling_roles[1].observer = d(1);
    assert!(x.validate().is_err(), "two roles for the same spelling and observer");
    x.spelling_roles[1].spelling = x.spellings.len() as u64;
    assert!(x.validate().is_err(), "a role points past ordinary spellings");
}

#[test]
fn wp385_heads_round_trip() {
    let x = overlay();
    x.validate().unwrap();
    let bytes = x.to_bytes();
    assert_eq!(bytes, raw(&x), "to_bytes and the raw encoder disagree");
    assert_eq!(Overlay::from_bytes(&bytes).unwrap(), x);
    let v = parse(&dump(&bytes).unwrap());
    assert_eq!(v, x.to_json());
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(Overlay::from_json(&v).unwrap(), x);
    // Section 2, critical, after the overlay.
    let r = Reader::open(&bytes, Overlay::KIND, Overlay::VERSION).unwrap();
    assert_eq!(r.ids().collect::<Vec<_>>(), vec![1, 2]);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"heads\""), "{text}");
}

/// No head obligation, no section: the bytes (and so the content id) of an
/// overlay without heads are what they were before WP-385.
#[test]
fn wp385_no_heads_no_section() {
    let mut x = overlay();
    x.heads.clear();
    let bytes = x.to_bytes();
    let r = Reader::open(&bytes, Overlay::KIND, Overlay::VERSION).unwrap();
    assert_eq!(r.ids().collect::<Vec<_>>(), vec![1]);
    assert!(!dump(&bytes).unwrap().contains("\"heads\""));
    assert_eq!(Overlay::from_bytes(&bytes).unwrap(), x);
}

/// An empty `heads` section is refused (none is ever written), in both
/// forms.
#[test]
fn wp385_empty_heads_section_is_malformed() {
    let mut x = overlay();
    x.heads.clear();
    let err = Overlay::from_bytes(&raw(&x)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert_eq!(err.what, "a heads section has no head obligation");
    let mut v = x.to_json();
    let json::Value::Object(root) = &mut v else { panic!() };
    let sections = root.iter_mut().find(|(k, _)| k == "sections").unwrap();
    let json::Value::Object(s) = &mut sections.1 else { panic!() };
    s.push(("heads".to_owned(), json::Value::Array(Vec::new())));
    let j = Overlay::from_json(&v).unwrap_err();
    assert_eq!(j.path, "sections.heads");
    assert_eq!(j.message, "a heads section has no head obligation");
}

/// Each invariant alone: the path and message of `validate`, `from_json`
/// and `from_bytes` (`Malformed`).
#[test]
fn wp385_heads_invariants() {
    type Row = (fn(&mut Overlay), &'static str, &'static str);
    let rows: [Row; 8] = [
        (
            |x| x.heads.swap(0, 1),
            "sections.heads[1]",
            "heads are not strictly ascending by (file, hi)",
        ),
        (
            |x| x.heads[1].hi = 40,
            "sections.heads[1]",
            "heads are not strictly ascending by (file, hi)",
        ),
        (
            |x| x.heads[2].file = 3,
            "sections.heads[2]",
            "a head obligation's file is not the index of a file",
        ),
        (
            |x| x.heads[0].hi = 0,
            "sections.heads[0]",
            "a head obligation's end is not within its post-image",
        ),
        (
            |x| x.heads[1].hi = 99,
            "sections.heads[1]",
            "a head obligation's end is not within its post-image",
        ),
        (|x| x.heads[1].members.clear(), "sections.heads[1]", "a head obligation has no member"),
        (
            |x| x.heads[2].members[1].ident.clear(),
            "sections.heads[2].members[1]",
            "a member's identifier is empty",
        ),
        (
            |x| x.heads[2].members.swap(1, 2),
            "sections.heads[2].members[2]",
            "members are not strictly ascending by (ident, key)",
        ),
    ];
    for (f, path, what) in rows {
        let mut x = overlay();
        f(&mut x);
        assert_eq!(x.validate().unwrap_err(), format!("{path}: {what}"));
        let j = Overlay::from_json(&x.to_json()).unwrap_err();
        assert_eq!((j.path.as_str(), j.message.as_str()), (path, what));
        let e = Overlay::from_bytes(&raw(&x)).unwrap_err();
        assert_eq!((e.kind, e.what), (ErrorKind::Malformed, what), "{path}");
    }
    // Two members of one spelling are refused; the same key twice is not.
    let mut x = overlay();
    x.heads[2].members[1].ident = b"a".to_vec();
    assert!(x.validate().is_err());
    // `hi` at the post size is valid; the spellings' checks come first.
    let mut x = overlay();
    x.heads[1].hi = 98;
    x.validate().unwrap();
    x.spellings[1].file = 9;
    x.heads[0].hi = 0;
    assert!(x.validate().unwrap_err().starts_with("sections.overlay.spellings[1]: "));
}

/// The numbering of obligations: the spellings, then each head's members.
#[test]
fn wp385_obligation_numbers() {
    let x = overlay();
    assert_eq!(x.obligation_count(), 2 + 2 + 1 + 3);
    assert_eq!(x.head_bases(), vec![2, 4, 5]);
    assert_eq!(x.heads_of(0), 0..2);
    assert_eq!(x.heads_of(1), 2..3);
    assert_eq!(x.heads_of(2), 3..3);
    assert!(matches!(x.obligation(1), Some(ObligationAt::Spelled(o)) if o.file == 2));
    let at = |i| match x.obligation(i) {
        Some(ObligationAt::Head(h, m)) => {
            (h.file, h.hi, String::from_utf8(m.ident.clone()).unwrap())
        }
        other => panic!("{i}: {other:?}"),
    };
    assert_eq!(at(2), (0, 40, "FEATURE_AVX".to_owned()));
    assert_eq!(at(3), (0, 40, "FEATURE_CMOV".to_owned()));
    assert_eq!(at(4), (0, 98, "vp_add".to_owned()));
    assert_eq!(at(7), (1, 1, "c".to_owned()));
    assert_eq!(x.obligation(8), None);
    assert_eq!(x.obligation(7).unwrap().key(), d(0x24));
    assert_eq!(x.obligation(7).unwrap().file(), 1);
}
