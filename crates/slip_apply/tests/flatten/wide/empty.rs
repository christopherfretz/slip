//! Empty copied insertions. Each piece may read a different file or a
//! disjoint range, with deletion sites hidden by an enclosing rewrite.
use super::*;

fn scenario(seed: usize, retain_byte: bool) -> (MemFiles, EditSet) {
    let mut rng = Rng(0x5eed ^ seed as u64);
    let hidden = seed.is_multiple_of(2);
    let sources = if seed == 0 { 1 } else { 1 + seed % 3 };
    let mut t0 = MemFiles::default();
    let mut edits = Vec::new();
    let mut copies = Vec::new();
    for file in 0..sources {
        let pieces = if seed == 0 { 1 } else { 1 + rng.range(3) };
        let mut bytes = Vec::new();
        for _ in 0..pieces {
            let lo = bytes.len() as u64;
            let count = if seed == 0 { 2 } else { 2 + rng.range(4) };
            for _ in 0..count {
                let at = bytes.len() as u64;
                bytes.push(b'a' + (at % 26) as u8);
                let payload = if retain_byte && edits.is_empty() {
                    vec![Piece::Literal(b"v".to_vec())]
                } else {
                    vec![]
                };
                edits.push(make_edit(file as u64, at, at + 1, payload));
            }
            copies.push(Piece::Copy(Place { file: file as u64, lo, hi: bytes.len() as u64 }));
            bytes.push(b'c');
        }
        if hidden {
            edits.push(make_edit(
                file as u64,
                0,
                bytes.len() as u64,
                vec![Piece::Literal(b"q".to_vec())],
            ));
        } else {
            // A deletion just beyond the last copied segment is not a
            // reason for the insertion to disappear.
            let end = bytes.len() as u64;
            edits.push(make_edit(file as u64, end - 1, end, vec![]));
        }
        t0.0.insert(vec![b'/', b'a' + file as u8], bytes);
    }
    // On an otherwise untouched destination an ordinary token needs a
    // separator even for an empty insertion. A whitespace token does
    // not, so no settled span survives to supply its inline decision.
    let token = match seed % 5 {
        1 => b' ',
        2 => b'z',
        _ => {
            edits.push(make_edit(sources as u64, 0, 1, vec![]));
            b'z'
        }
    };
    t0.0.insert(b"/z".to_vec(), vec![token]);
    for (index, e) in edits.iter_mut().enumerate() {
        e.subjects = vec![d(index as u8 + 1)];
        e.notes = vec![format!("at{index}").into_bytes()];
    }
    let insert =
        make_insert(sources as u64, 0, Side::Before, 0, TokenRange { lo: 0, hi: 1 }, copies);
    let pass = make_set(1, t0.0.keys().map(|p| t0.file_ref(p)).collect(), edits, vec![insert]);
    (t0, pass)
}

pub(super) fn exercise(seed: usize) {
    for retain_byte in [false, true] {
        let (t0, pass) = scenario(seed, retain_byte);
        pass.validate().unwrap();
        let flat = settle_to_flat(&pass, 1, &t0).unwrap();
        assert_i4(&empty_base(), &pass, &flat, &t0).unwrap();
        round_trip(&flat).unwrap();
        laws::normal(&flat, &t0).unwrap();
        labels::check(&empty_base(), &pass, &flat, &t0).unwrap_or_else(|why| {
            panic!("empty-copy seed {seed}, retain_byte={retain_byte}: {why}\n{pass:?}")
        });
        let live = retain_byte || seed % 5 == 2;
        assert_eq!(flat.flat.as_ref().unwrap().cancelled.len(), usize::from(!live));
        assert_eq!(flat.insertion_count(), usize::from(live));
    }
}

#[test]
fn empty_copy_uses_exactly_the_replacements_that_removed_its_bytes() {
    for seed in 0..24 {
        exercise(seed);
    }
}
