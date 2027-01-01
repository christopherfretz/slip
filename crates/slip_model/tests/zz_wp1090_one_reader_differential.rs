//! differential: the one-reader read against the whole read, on damaged and resealed files.
use slip_model::Digest;
use slip_model::hash::Hasher;
use slip_model::overlay::{Content, HeadMember, HeadObligation, Obligation, Overlay, OverlayFile, SpellingRole};

fn d(n: u8) -> Digest { Digest([n; 32]) }

fn overlay(places: u64, readers: &[u8]) -> Overlay {
    let same = Content { size: 10 * places + 10, content: d(0x51) };
    let spellings: Vec<_> = (0..places).map(|p| Obligation { file: 0, lo: 10 * p, hi: 10 * p + 4, key: d(0x10) }).collect();
    let spelling_roles = (0..places)
        .flat_map(|p| readers.iter().map(move |&r| (p, r)))
        .filter(|&(p, r)| (p + u64::from(r)) % 3 != 0)
        .map(|(p, r)| SpellingRole { spelling: p, observer: d(r), role: (p % 5) as u8, pre_lo: 10 * p, pre_hi: 10 * p + 4, candidate_only: p % 2 == 0 })
        .collect();
    let members = vec![HeadMember { ident: b"a".to_vec(), key: d(0x20) }];
    Overlay {
        edits: d(4),
        files: vec![OverlayFile { path: b"/s/a.h".to_vec(), pre: same, post: same, spans: Vec::new() }],
        spellings,
        heads: vec![HeadObligation { file: 0, hi: 9, members }],
        spelling_roles,
        residue: Vec::new(),
    }
}

#[test]
fn zz_wp1090_damaged_and_resealed_reads_agree() {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut rnd = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
    let (mut n, mut both_ok, mut diffs) = (0u32, 0u32, Vec::new());
    for (places, readers) in [(3u64, &[1u8, 2, 3][..]), (1, &[1][..]), (4, &[][..]), (2, &[2][..])] {
        let good = overlay(places, readers).to_bytes();
        let body = &good[..good.len() - 32];
        for _ in 0..60_000 {
            let mut b = body.to_vec();
            for _ in 0..1 + rnd(3) {
                if b.is_empty() { break; }
                let at = rnd(b.len());
                match rnd(6) {
                    0 => b[at] ^= 1 << rnd(8),
                    1 => b[at] = [0, 1, 0x7f, 0x80, 0xff, 4, 3, 2][rnd(8)],
                    2 => { b.remove(at); }
                    3 => b.insert(at, [0, 1, 0x80, 0xff, 5, 16, 17][rnd(7)]),
                    4 => b.truncate(at),
                    _ => { let t = b[at..].to_vec(); b.extend(t.iter().take(rnd(48))); }
                }
            }
            let mut h = Hasher::new();
            h.update(&b);
            let id = h.finalize();
            b.extend_from_slice(&id.0);
            for reader in [1u8, 9] {
                n += 1;
                let whole = Overlay::from_bytes_with_id(&b);
                let one = Overlay::read_one_reader(&b[..], d(reader));
                match (whole, one) {
                    (Ok((mut x, wid)), Ok(o)) => {
                        both_ok += 1;
                        let all = x.spelling_roles.len();
                        x.spelling_roles.retain(|r| r.observer == d(reader));
                        if x != o.overlay || wid != o.id || o.whole != (all == x.spelling_roles.len()) {
                            diffs.push(format!("value differs {b:?}"));
                        }
                    }
                    (Err(_), Err(_)) => {}
                    (w, o) => diffs.push(format!("whole ok={} one ok={} {:?}", w.is_ok(), o.is_ok(), b)),
                }
            }
            if diffs.len() > 3 { break; }
        }
    }
    println!("reads {n}, both accept {both_ok}, diffs {}", diffs.len());
    for x in diffs.iter().take(4) { println!("{x}"); }
    assert!(diffs.is_empty());
}

#[test]
fn zz_wp1090_without_a_table_the_section_is_the_file() {
    let x = overlay(100_000, &[]);
    let bytes = x.to_bytes();
    let r = slip_model::container::Reader::open(&bytes, Overlay::KIND, Overlay::VERSION).unwrap();
    println!("file {} bytes, section 1 {} bytes", bytes.len(), r.section(1).unwrap().len());
}
