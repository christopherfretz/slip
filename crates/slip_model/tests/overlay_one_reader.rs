//! WP-1090: an overlay read for one reader (`spec/landed/exec/WP-1090.md`) has that reader's
//! rows of `spelling_roles` and nothing else less, and refuses what the whole read refuses.

use std::io::Read;

use slip_model::Digest;
use slip_model::container::{Reader, Writer};
use slip_model::formats::{OneReader, ReadError};
use slip_model::overlay::{
    Content, HeadMember, HeadObligation, Obligation, Overlay, OverlayFile, SpellingRole,
};
use slip_model::wire::{Encoder, ErrorKind};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

/// `places` spellings of one unchanged file. Reader `r` reads place `p` if `reads(p, r)`, in
/// a role that no other reader of the place has.
fn overlay(places: u64, readers: &[u8], reads: impl Fn(u64, u8) -> bool) -> Overlay {
    let same = Content { size: 10 * places, content: d(0x51) };
    let spellings: Vec<_> = (0..places)
        .map(|p| Obligation { file: 0, lo: 10 * p, hi: 10 * p + 4, key: d(0x10) })
        .collect();
    let role = |p: u64, r: u8| SpellingRole {
        spelling: p,
        observer: d(r),
        role: (p % 7) as u8 * 10 + r,
        pre_lo: 10 * p,
        pre_hi: 10 * p + 4,
        candidate_only: (p + u64::from(r)).is_multiple_of(2),
    };
    let spelling_roles = (0..places)
        .flat_map(|p| readers.iter().map(move |&r| (p, r)))
        .filter(|&(p, r)| reads(p, r))
        .map(|(p, r)| role(p, r))
        .collect();
    let members = vec![HeadMember { ident: b"a".to_vec(), key: d(0x20) }];
    Overlay {
        edits: d(4),
        files: vec![OverlayFile {
            path: b"/s/a.h".to_vec(),
            pre: same,
            post: same,
            spans: Vec::new(),
        }],
        spellings,
        heads: vec![HeadObligation { file: 0, hi: 9, members }],
        spelling_roles,
        residue: Vec::new(),
    }
}

fn of(x: &Overlay, reader: u8) -> Overlay {
    let rows = x.spelling_roles.iter().copied().filter(|r| r.observer == d(reader));
    Overlay { spelling_roles: rows.collect(), ..x.clone() }
}

fn read(bytes: &[u8], reader: u8) -> OneReader {
    Overlay::read_one_reader(bytes, d(reader)).unwrap()
}

/// Gives at most `1` byte, then `2`, and so on, so that no piece ends where a row does.
struct Pieces<'a>(&'a [u8], usize);

impl Read for Pieces<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        self.1 = self.1 % 97 + 1;
        let n = self.1.min(out.len());
        self.0.read(&mut out[..n])
    }
}

/// The rows of a reader, in order, with the answers of the whole overlay. The table is larger
/// than the window of the read, so that rows lie over its ends.
#[test]
fn wp1090_one_reader_has_its_own_rows() {
    let x = overlay(12_000, &[1, 2, 3], |p, r| (p + u64::from(r)) % 5 != 0);
    x.validate().unwrap();
    let bytes = x.to_bytes();
    assert!(bytes.len() > 1 << 20, "{} bytes are one window", bytes.len());
    let (_, id) = Overlay::from_bytes_with_id(&bytes).unwrap();
    for reader in [1, 2, 3] {
        let read = read(&bytes, reader);
        assert_eq!((read.id, read.whole), (id, false));
        assert_eq!(read.overlay.spelling_roles, of(&x, reader).spelling_roles);
        assert_eq!(read.overlay, of(&x, reader));
        for i in 0..=x.spellings.len() as u64 {
            let (one, all) = (&read.overlay, &x);
            assert_eq!(one.spelling_role(i, d(reader)), all.spelling_role(i, d(reader)), "{i}");
        }
        let pieces = Overlay::read_one_reader(Pieces(&bytes, 0), d(reader)).unwrap();
        assert_eq!(pieces, read);
    }
}

/// A reader without a row has an empty table, and the rest of the overlay.
#[test]
fn wp1090_a_reader_without_a_row_has_the_rest() {
    let x = overlay(20, &[1, 2], |_, _| true);
    let one = read(&x.to_bytes(), 9);
    assert_eq!(one.overlay, Overlay { spelling_roles: Vec::new(), ..x });
    assert!(!one.whole);
}

/// Without a dropped row the overlay is the one of the file, and says so.
#[test]
fn wp1090_whole_if_no_row_is_dropped() {
    for readers in [&[][..], &[1]] {
        let x = overlay(20, readers, |_, _| true);
        let (bytes, id) = (x.to_bytes(), Overlay::from_bytes_with_id(&x.to_bytes()).unwrap().1);
        assert_eq!(read(&bytes, 1), OneReader { overlay: x, id, whole: true });
    }
}

/// `x`'s file with the section of the roles made by `roles`, sealed as it is.
fn with_roles(x: &Overlay, roles: &[SpellingRole], count: usize) -> Vec<u8> {
    let bytes = x.to_bytes();
    let r = Reader::open(&bytes, Overlay::KIND, Overlay::VERSION).unwrap();
    let mut w = Writer::new(Overlay::KIND, r.version());
    w.section(1, r.section(1).unwrap()).section(2, r.section(2).unwrap());
    let mut e = Encoder::new();
    e.count(count);
    for r in roles {
        e.uv(r.spelling).digest(&r.observer).u8(r.role).uv(r.pre_lo).uv(r.pre_hi);
        e.bool(r.candidate_only);
    }
    w.section(4, e.as_bytes());
    w.finish()
}

fn refused(bytes: &[u8], reader: u8) -> ErrorKind {
    match Overlay::read_one_reader(bytes, d(reader)) {
        Err(ReadError::Format(e)) => e.kind,
        other => panic!("{other:?}"),
    }
}

/// The content check is over every byte: one flipped bit anywhere is refused, in the rows of
/// the reader, in those of another one and in the trailer.
#[test]
fn wp1090_a_flipped_byte_is_refused() {
    let bytes = overlay(4, &[1, 2], |_, _| true).to_bytes();
    for at in 0..bytes.len() {
        let mut bad = bytes.clone();
        bad[at] ^= 0x04;
        assert!(Overlay::from_bytes(&bad).is_err());
        assert!(Overlay::read_one_reader(&bad[..], d(1)).is_err(), "byte {at}");
    }
    // The role of a row of reader 2 is free: nothing but the digest can see it.
    let row = bytes.windows(32).rposition(|w| w == [2; 32]).unwrap();
    let mut bad = bytes.clone();
    bad[row + 32] ^= 0x04;
    assert_eq!(refused(&bad, 1), ErrorKind::Corrupt);
    assert_eq!(refused(&bytes[..bytes.len() - 1], 1), ErrorKind::Truncated);
    assert!(Overlay::read_one_reader(&[&bytes[..], &[0]].concat()[..], d(1)).is_err());
}

/// The rules of a row hold for a row of another reader too.
#[test]
fn wp1090_a_wrong_row_of_another_reader_is_refused() {
    let x = overlay(4, &[1, 2], |_, _| true);
    let rows = &x.spelling_roles;
    assert_eq!(with_roles(&x, rows, rows.len()), x.to_bytes());
    let change = |i: usize, change: &dyn Fn(&mut SpellingRole)| {
        let mut rows = rows.clone();
        change(&mut rows[i]);
        with_roles(&x, &rows, rows.len())
    };
    // Row 3 is of reader 2 at place 1.
    assert_eq!(rows[3].observer, d(2));
    let mut wrong = vec![
        ("no spelling", change(3, &|r| r.spelling = 99)),
        ("another range", change(3, &|r| r.pre_hi += 1)),
        (
            "a set that is no candidate",
            change(3, &|r| {
                (r.role, r.candidate_only) = (SpellingRole::DEFINITION_CANDIDATES, false);
            }),
        ),
        ("twice", change(3, &|r| r.observer = d(1))),
        ("too few rows", with_roles(&x, &rows[..7], 8)),
        ("too many rows", with_roles(&x, rows, 7)),
        ("no row", with_roles(&x, &[], 0)),
    ];
    let (first, second) = rows.split_at(4);
    wrong.push(("not in order", with_roles(&x, &[second, first].concat(), 8)));
    for (what, bytes) in wrong {
        assert!(Overlay::from_bytes(&bytes).is_err(), "{what}: the whole read");
        assert!(Overlay::read_one_reader(&bytes[..], d(1)).is_err(), "{what}");
    }
}
