//! `spec/edits.md` §7.1 "What the edits mean": the text of a range, the
//! exchange, the wrap, copies across files, obligations; a chain of copies
//! a thousand deep, a doubling chain that is too large, a cycle and a
//! buried edit; and a model: the definition's own recursion on generated
//! sets, compared with `build`.

#![allow(
    clippy::similar_names,
    clippy::unused_self,
    clippy::needless_range_loop,
    reason = "the model transcribes the definitions index by index"
)]

mod common;

use std::collections::BTreeSet;

use common::{Mem, Rng, copy, edit, id_of, key_id, lit, set, spell};
use slip_apply::{ApplyError, Built, POST_MAX, build, plan};
use slip_model::edits::{KeyId, Piece};
use slip_model::editset::{Edit, EditSet};
use slip_model::overlay::Obligation;
use slip_model::{Digest, FileRef};

fn built(files: &[(&str, &[u8])], edits: Vec<Edit>) -> Built {
    let (s, id, mem) = set(files, edits);
    build(&s, id, &mem).expect("builds")
}

fn ob(file: u64, lo: u64, hi: u64, key: u8) -> Obligation {
    Obligation { file, lo, hi, key: key_id(key) }
}

// §7.1: the text of a copied range has the edits properly inside it
// applied; an edit of exactly the copied range is not applied to the copy.
#[test]
fn s7_1_text_of_a_range_with_edits_inside() {
    // "f(a + b);": the call's argument copied after a rename inside it.
    let pre: &[u8] = b"f(a + b); g();";
    let b = built(
        &[("/t/x", pre)],
        vec![edit(0, 2, 3, vec![spell(1, b"alpha")]), edit(0, 10, 11, vec![copy(0, 2, 7)])],
    );
    assert_eq!(b.blobs[0].1, b"f(alpha + b); alpha + b();");
    assert_eq!(b.overlay.spellings, vec![ob(0, 2, 7, 1), ob(0, 14, 19, 1)]);
}

// §7.1, `spec/api.md` §7.2 (WP-132): an identifier piece with a key is an
// obligation where its text lands, carried by copies like a spelled
// piece's; one without a key is text and no obligation.
#[test]
fn s7_1_identifier_pieces_and_obligations() {
    let ident =
        |t: &[u8], k: Option<u8>| Piece::Identifier { text: t.to_vec(), key: k.map(key_id) };
    let pre: &[u8] = b"f(a + b); g(); h();";
    let b = built(
        &[("/t/x", pre)],
        vec![
            edit(0, 2, 3, vec![ident(b"alpha", Some(1))]),
            edit(0, 10, 11, vec![copy(0, 2, 7)]),
            edit(0, 15, 16, vec![ident(b"k", None)]),
        ],
    );
    assert_eq!(b.blobs[0].1, b"f(alpha + b); alpha + b(); k();");
    assert_eq!(b.overlay.spellings, vec![ob(0, 2, 7, 1), ob(0, 14, 19, 1)]);
}

// §7.1: the exchange of two ranges, with an edit inside one of them; the
// edit is applied where its range is carried.
#[test]
fn s7_1_exchange() {
    let pre: &[u8] = b"f(aa, bb)";
    let b = built(
        &[("/t/x", pre)],
        vec![
            edit(0, 2, 4, vec![copy(0, 6, 8)]),
            edit(0, 6, 8, vec![copy(0, 2, 4)]),
            edit(0, 2, 3, vec![spell(7, b"X")]),
        ],
    );
    assert_eq!(b.blobs[0].1, b"f(bb, Xa)");
    assert_eq!(b.overlay.spellings, vec![ob(0, 6, 7, 7)]);
}

// §7.1: the wrap: an edit that copies its own range, with an edit inside.
#[test]
fn s7_1_wrap() {
    let pre: &[u8] = b"x = h(y);";
    let b = built(
        &[("/t/x", pre)],
        vec![
            edit(0, 4, 8, vec![lit(b"g("), copy(0, 4, 8), lit(b")")]),
            edit(0, 6, 7, vec![spell(2, b"z")]),
        ],
    );
    assert_eq!(b.blobs[0].1, b"x = g(h(z));");
    assert_eq!(b.overlay.spellings, vec![ob(0, 8, 9, 2)]);
}

// §7.1: a copy from another file reads that file's pre-image with its
// edits applied; a file only copied from is no overlay file.
#[test]
fn s7_1_copy_from_another_file() {
    let b = built(
        &[("/t/a", b"int v;"), ("/t/b", b"#X#"), ("/t/c", b"long w;")],
        vec![
            edit(0, 4, 5, vec![spell(1, b"value")]),
            edit(1, 1, 2, vec![copy(0, 0, 6), lit(b" "), copy(2, 0, 7)]),
        ],
    );
    let paths: Vec<_> = b.overlay.files.iter().map(|f| f.path.clone()).collect();
    assert_eq!(paths, vec![b"/t/a".to_vec(), b"/t/b".to_vec()]);
    assert_eq!(b.blobs[0].1, b"int value;");
    assert_eq!(b.blobs[1].1, b"#int value; long w;#");
    assert_eq!(b.overlay.spellings, vec![ob(0, 4, 9, 1), ob(1, 5, 10, 1)]);
}

// §7.1 step 5: one edit carried to three places gives three obligations,
// each in its post-image's offsets.
#[test]
fn s7_1_one_edit_carried_to_three_places() {
    let b = built(
        &[("/t/a", b"(n)"), ("/t/b", b"1 2")],
        vec![
            edit(0, 1, 2, vec![spell(5, b"name")]),
            edit(1, 0, 1, vec![copy(0, 0, 3)]),
            edit(1, 2, 3, vec![copy(0, 0, 3)]),
        ],
    );
    assert_eq!(b.blobs[0].1, b"(name)");
    assert_eq!(b.blobs[1].1, b"(name) (name)");
    assert_eq!(b.overlay.spellings, vec![ob(0, 1, 5, 5), ob(1, 1, 5, 5), ob(1, 8, 12, 5)]);
}

// §7.1 step 5: a spelled piece after a copy whose length depends on the
// edits the copy carries.
#[test]
fn s7_1_obligation_after_a_copy_of_unknown_length() {
    // [3,5) is outermost, and also carried by the copy of [2,5).
    let b = built(
        &[("/t/a", b"ab cd")],
        vec![
            edit(0, 0, 1, vec![copy(0, 2, 5), spell(3, b"K")]),
            edit(0, 3, 5, vec![lit(b"longer")]),
        ],
    );
    assert_eq!(b.blobs[0].1, b" longerKb longer");
    assert_eq!(b.overlay.spellings, vec![ob(0, 7, 8, 3)]);
}

/// A chain of `depth` nested edits, each wrapping a copy of its own range.
fn wrap_chain(depth: u64) -> (EditSet, Digest, Mem) {
    let size = 2 * depth;
    let pre = vec![b'.'; size as usize];
    let edits = (0..depth)
        .map(|k| edit(0, k, size - k, vec![lit(b"("), copy(0, k, size - k), lit(b")")]))
        .collect();
    let leaked: &'static [u8] = Box::leak(pre.into_boxed_slice());
    set(&[("/t/deep", leaked)], edits)
}

// §7.1 step 3: a chain of copies a thousand deep is built without
// recursion on the call stack; deeper still on a small stack.
#[test]
fn s7_1_chain_of_copies_a_thousand_deep() {
    let (s, id, mem) = wrap_chain(1000);
    let b = build(&s, id, &mem).unwrap();
    let post = &b.blobs[0].1;
    assert_eq!(post.len(), 4000);
    let want = [b"(.".repeat(999), b"(..)".to_vec(), b".)".repeat(999)].concat();
    assert_eq!(post, &want);
    let lengths = plan(&s).unwrap();
    assert_eq!(lengths[0], 4000);
    assert_eq!(lengths[999], 4);
    let deep = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let (s, id, mem) = wrap_chain(20_000);
            build(&s, id, &mem).map(|b| b.blobs[0].1.len())
        })
        .unwrap()
        .join()
        .expect("no stack overflow");
    assert_eq!(deep, Ok(80_000));
}

// §7.1 step 3: a chain of forty doubling copies is `too_large` from
// lengths alone, before anything is read or allocated.
#[test]
fn s7_1_doubling_chain_is_too_large_without_being_built() {
    let depth = 40u64;
    let size = 2 * depth;
    let pre = vec![b'.'; size as usize];
    let leaked: &'static [u8] = Box::leak(pre.into_boxed_slice());
    let edits = (0..depth)
        .map(|k| edit(0, k, size - k, vec![copy(0, k, size - k), copy(0, k, size - k)]))
        .collect();
    let (s, id, _) = set(&[("/t/double", leaked)], edits);
    assert_eq!(plan(&s), Err(ApplyError::TooLarge(b"/t/double".to_vec())));
    // An empty pre-image: build fails before it reads a file.
    assert_eq!(build(&s, id, &Mem::default()), Err(ApplyError::TooLarge(b"/t/double".to_vec())));
}

// §7.1 step 3: the bound is 2^31 bytes; exactly 2^31 passes. Decided from
// the FileRef's size, without bytes.
#[test]
fn s7_1_too_large_bound_is_two_to_the_31() {
    let mk = |text: &[u8]| {
        let (mut s, _, _) = set(&[("/t/big", b"x")], vec![edit(0, 0, 1, vec![lit(text)])]);
        s.files[0] = FileRef { path: b"/t/big".to_vec(), size: POST_MAX, content: Digest([0; 32]) };
        s
    };
    assert_eq!(plan(&mk(b"a")), Ok(vec![1]));
    assert_eq!(plan(&mk(b"ab")), Err(ApplyError::TooLarge(b"/t/big".to_vec())));
}

fn invalid(s: &EditSet) -> String {
    match plan(s) {
        Err(ApplyError::Invalid(m)) => m,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

// §7.1 step 2: a cycle of "draws on", of one edit and of two, is Invalid.
#[test]
fn s7_1_cycles_are_invalid() {
    let (one, ..) = set(&[("/t/a", b"abc")], vec![edit(0, 1, 2, vec![copy(0, 0, 3)])]);
    assert!(invalid(&one).contains("draws on itself"), "{}", invalid(&one));
    let (two, ..) = set(
        &[("/t/a", b"abc"), ("/t/b", b"xyz")],
        vec![edit(0, 0, 1, vec![copy(1, 0, 3)]), edit(1, 1, 2, vec![copy(0, 0, 2)])],
    );
    assert!(invalid(&two).contains("draws on itself"));
}

// §5.4: "draws on" reaches every edit properly inside a copied range, the
// nested ones too: a cycle through an edit inside a carried edit.
#[test]
fn s7_1_cycle_through_nesting_is_invalid() {
    let (s, ..) = set(
        &[("/t/a", b"abcdef"), ("/t/b", b"uv")],
        vec![
            edit(0, 0, 6, vec![copy(1, 0, 2)]),
            edit(0, 1, 4, vec![lit(b"Y")]),
            edit(0, 2, 3, vec![copy(1, 0, 2)]),
            edit(1, 0, 1, vec![copy(0, 0, 5)]),
        ],
    );
    assert!(invalid(&s).contains("draws on itself"), "{}", invalid(&s));
}

// §7.1 step 2, §5.5: an edit inside another that no copy carries is not
// effective; so is one carried only by an edit that is not effective.
#[test]
fn s7_1_buried_edits_are_invalid() {
    let (s, ..) = set(
        &[("/t/a", b"abcde")],
        vec![edit(0, 0, 5, vec![lit(b"x")]), edit(0, 1, 2, vec![lit(b"y")])],
    );
    let m = invalid(&s);
    assert!(m.contains("edits[1]") && m.contains("not effective"), "{m}");
    // [2,3) is carried by [1,4)'s copy, but [1,4) is buried in [0,5).
    let (s, ..) = set(
        &[("/t/a", b"abcde")],
        vec![
            edit(0, 0, 5, vec![lit(b"x")]),
            edit(0, 1, 4, vec![copy(0, 1, 4)]),
            edit(0, 2, 3, vec![lit(b"y")]),
        ],
    );
    assert!(invalid(&s).contains("not effective"));
    // A copy of a range carries only the edits within no other edit inside
    // it: [2,3) inside [1,4) is not carried by a copy of [0,5).
    let (s, ..) = set(
        &[("/t/a", b"abcde"), ("/t/b", b"Z")],
        vec![
            edit(0, 1, 4, vec![lit(b"q")]),
            edit(0, 2, 3, vec![lit(b"y")]),
            edit(1, 0, 1, vec![copy(0, 0, 5)]),
        ],
    );
    assert!(invalid(&s).contains("edits[1]"), "{}", invalid(&s));
}

// §7.1 step 2: an edit set that breaks §6.1 is Invalid with its reader's
// message.
#[test]
fn s7_1_invariants_are_checked() {
    let (mut s, ..) = set(&[("/t/a", b"abc")], vec![edit(0, 0, 2, vec![lit(b"x")])]);
    s.edits.push(edit(0, 1, 3, vec![lit(b"y")]));
    assert!(invalid(&s).contains("crosses"), "{}", invalid(&s));
}

// ---------------------------------------------------------------------------
// The model: §7.1's definition by its own recursion.

struct Model<'a> {
    set: &'a EditSet,
    pre: &'a [Vec<u8>],
}

type Landing = (u64, u64, KeyId);

impl Model<'_> {
    fn inside(&self, d: &Edit, file: u64, lo: u64, hi: u64) -> bool {
        d.file == file && lo <= d.lo && d.hi <= hi && (d.lo, d.hi) != (lo, hi)
    }

    /// "draws on": `e` copies a range that `d` is properly inside.
    fn draws_on(&self, e: &Edit, d: &Edit) -> bool {
        e.pieces.iter().any(|p| matches!(p, Piece::Copy(r) if self.inside(d, r.file, r.lo, r.hi)))
    }

    fn cyclic(&self) -> bool {
        let n = self.set.edits.len();
        // Transitive closure, then a self-loop.
        let mut reach = vec![vec![false; n]; n];
        for (i, e) in self.set.edits.iter().enumerate() {
            for (j, d) in self.set.edits.iter().enumerate() {
                reach[i][j] = self.draws_on(e, d);
            }
        }
        for k in 0..n {
            for i in 0..n {
                if reach[i][k] {
                    for j in 0..n {
                        reach[i][j] |= reach[k][j];
                    }
                }
            }
        }
        (0..n).any(|i| reach[i][i])
    }

    /// The edits properly inside the range, within no other edit properly inside it.
    fn top(&self, file: u64, lo: u64, hi: u64) -> Vec<usize> {
        let es = &self.set.edits;
        (0..es.len())
            .filter(|&i| self.inside(&es[i], file, lo, hi))
            .filter(|&i| {
                !(0..es.len()).any(|j| {
                    j != i
                        && self.inside(&es[j], file, lo, hi)
                        && self.inside(&es[i], file, es[j].lo, es[j].hi)
                })
            })
            .collect()
    }

    fn effective(&self) -> Vec<bool> {
        let es = &self.set.edits;
        let outer: Vec<bool> =
            es.iter().map(|e| !es.iter().any(|d| self.inside(e, d.file, d.lo, d.hi))).collect();
        let mut eff = outer;
        loop {
            let mut changed = false;
            for i in 0..es.len() {
                if !eff[i] {
                    continue;
                }
                for p in &es[i].pieces {
                    if let Piece::Copy(r) = p {
                        for m in self.top(r.file, r.lo, r.hi) {
                            if !eff[m] {
                                eff[m] = true;
                                changed = true;
                            }
                        }
                    }
                }
            }
            if !changed {
                return eff;
            }
        }
    }

    fn text(&self, file: u64, lo: u64, hi: u64) -> (Vec<u8>, Vec<Landing>) {
        let mut tops = self.top(file, lo, hi);
        tops.sort_by_key(|&i| self.set.edits[i].lo);
        let mut out = Vec::new();
        let mut spells = Vec::new();
        let mut at = lo;
        let bytes = &self.pre[file as usize];
        for i in tops {
            let e = &self.set.edits[i];
            out.extend_from_slice(&bytes[at as usize..e.lo as usize]);
            let (x, xs) = self.expansion(i);
            let shift = out.len() as u64;
            spells.extend(xs.into_iter().map(|(l, h, k)| (l + shift, h + shift, k)));
            out.extend(x);
            at = e.hi;
        }
        out.extend_from_slice(&bytes[at as usize..hi as usize]);
        (out, spells)
    }

    /// The file's bytes with each outermost edit replaced by its expansion.
    fn post_image(&self, file: u64) -> (Vec<u8>, Vec<Landing>) {
        let es = &self.set.edits;
        let mut outer: Vec<usize> = (0..es.len())
            .filter(|&i| {
                es[i].file == file && !es.iter().any(|d| self.inside(&es[i], d.file, d.lo, d.hi))
            })
            .collect();
        outer.sort_by_key(|&i| es[i].lo);
        let bytes = &self.pre[file as usize];
        let (mut out, mut spells, mut at) = (Vec::new(), Vec::new(), 0);
        for i in outer {
            out.extend_from_slice(&bytes[at as usize..es[i].lo as usize]);
            let (x, xs) = self.expansion(i);
            let shift = out.len() as u64;
            spells.extend(xs.into_iter().map(|(l, h, k)| (l + shift, h + shift, k)));
            out.extend(x);
            at = es[i].hi;
        }
        out.extend_from_slice(&bytes[at as usize..]);
        (out, spells)
    }

    fn expansion(&self, i: usize) -> (Vec<u8>, Vec<Landing>) {
        let mut out = Vec::new();
        let mut spells = Vec::new();
        for p in &self.set.edits[i].pieces {
            match p {
                Piece::Literal(b) => out.extend_from_slice(b),
                Piece::Spelled { key, text } | Piece::Identifier { key: Some(key), text } => {
                    spells.push((out.len() as u64, (out.len() + text.len()) as u64, *key));
                    out.extend_from_slice(text);
                }
                Piece::Identifier { key: None, text } | Piece::Dependent { text, .. } => {
                    out.extend_from_slice(text);
                }
                Piece::Copy(r) => {
                    let (t, ts) = self.text(r.file, r.lo, r.hi);
                    let shift = out.len() as u64;
                    spells.extend(ts.into_iter().map(|(l, h, k)| (l + shift, h + shift, k)));
                    out.extend(t);
                }
            }
        }
        (out, spells)
    }
}

/// A random accepted edit set: files of random bytes, a laminar family of
/// edits per file, pieces of every kind, copies of ranges no edit crosses.
/// Nested edits are often carried by a copy of the range around them.
fn generate(rng: &mut Rng) -> Option<(EditSet, Digest, Mem, Vec<Vec<u8>>)> {
    let nfiles = 1 + rng.below(3) as usize;
    let names = ["/t/a.cc", "/t/b.h", "/u/c.h"];
    let pre: Vec<Vec<u8>> = (0..nfiles).map(|_| rng.bytes_n(1, 24, b"ab\n\r\0\xff")).collect();
    let crosses = |a: (u64, u64), b: (u64, u64)| {
        a.0 < b.1 && b.0 < a.1 && !(b.0 <= a.0 && a.1 <= b.1) && !(a.0 <= b.0 && b.1 <= a.1)
    };
    let mut ranges: Vec<Vec<(u64, u64)>> = vec![Vec::new(); nfiles];
    for (f, bytes) in pre.iter().enumerate() {
        let n = bytes.len() as u64;
        for _ in 0..rng.below(6) {
            let lo = rng.below(n);
            let hi = lo + 1 + rng.below(n - lo);
            if ranges[f].iter().all(|&r| r != (lo, hi) && !crosses(r, (lo, hi))) {
                ranges[f].push((lo, hi));
            }
        }
    }
    let random_copy = |rng: &mut Rng| -> Option<Piece> {
        let f = rng.below(nfiles as u64) as usize;
        let n = pre[f].len() as u64;
        let lo = rng.below(n);
        let hi = lo + 1 + rng.below(n - lo);
        ranges[f].iter().all(|&r| !crosses(r, (lo, hi))).then(|| copy(f as u64, lo, hi))
    };
    let mut edits = Vec::new();
    for f in 0..nfiles {
        for &(lo, hi) in &ranges[f] {
            let mut pieces: Vec<Piece> = Vec::new();
            let has_inner = ranges[f].iter().any(|&r| r != (lo, hi) && lo <= r.0 && r.1 <= hi);
            for _ in 0..rng.below(4) {
                let p = match rng.below(5) {
                    0 => lit(&rng.bytes_n(1, 3, b"XY\n")),
                    1 => spell(1 + rng.below(3) as u8, &rng.bytes_n(1, 3, b"kq")),
                    2 if has_inner => copy(f as u64, lo, hi),
                    // WP-132: an identifier piece, with a key or not.
                    4 => Piece::Identifier {
                        text: rng.bytes_n(1, 3, b"kq"),
                        key: rng.chance(1, 2).then(|| key_id(1 + rng.below(3) as u8)),
                    },
                    _ => match random_copy(rng) {
                        Some(p) => p,
                        None => continue,
                    },
                };
                if matches!((&p, pieces.last()), (Piece::Literal(_), Some(Piece::Literal(_)))) {
                    continue;
                }
                pieces.push(p);
            }
            edits.push(edit(f as u64, lo, hi, pieces));
        }
    }
    // Every file must be named by a record (§6.1).
    let mut named = BTreeSet::new();
    for e in &edits {
        named.insert(e.file);
        for p in &e.pieces {
            if let Piece::Copy(r) = p {
                named.insert(r.file);
            }
        }
    }
    if edits.is_empty() || named.len() != nfiles {
        return None;
    }
    let files: Vec<(&str, &[u8])> = (0..nfiles).map(|f| (names[f], pre[f].as_slice())).collect();
    let (s, id, mem) = set(&files, edits);
    let _ = id_of(&s);
    Some((s, id, mem, pre))
}

// §7.1, the model: for generated sets (fixed seed), `plan` and `build`
// agree with the definition's own recursion: the same refusals (a cycle,
// then an edit that is not effective), the same expansion lengths, the
// same post-images and the same obligations.
#[test]
fn s7_1_model_agrees_with_build() {
    let mut rng = Rng(0x0063_c0de);
    let (mut ok, mut cyclic, mut buried, mut copies) = (0, 0, 0, 0);
    let mut cases = 0;
    while cases < 4000 {
        let Some((s, id, mem, pre)) = generate(&mut rng) else { continue };
        cases += 1;
        let m = Model { set: &s, pre: &pre };
        let got = build(&s, id, &mem);
        if m.cyclic() {
            cyclic += 1;
            assert!(
                matches!(&got, Err(ApplyError::Invalid(t)) if t.contains("draws on itself")),
                "{s:?} {got:?}"
            );
            continue;
        }
        if m.effective().iter().any(|&x| !x) {
            buried += 1;
            assert!(
                matches!(&got, Err(ApplyError::Invalid(t)) if t.contains("not effective")),
                "{s:?} {got:?}"
            );
            continue;
        }
        ok += 1;
        if s.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Copy(_)))) {
            copies += 1;
        }
        let b = got.unwrap_or_else(|e| panic!("{s:?}: {e:?}"));
        let lengths = plan(&s).unwrap();
        for i in 0..s.edits.len() {
            assert_eq!(lengths[i], m.expansion(i).0.len() as u64, "edit {i} of {s:?}");
        }
        let mut want_spells = Vec::new();
        let mut k = 0;
        for (f, file) in s.files.iter().enumerate() {
            if !s.edits.iter().any(|e| e.file == f as u64) {
                continue;
            }
            let (post, spells) = m.post_image(f as u64);
            assert_eq!(b.overlay.files[k].path, file.path);
            assert_eq!(b.blobs[k].1, post, "post-image of {:?} in {s:?}", file.path);
            want_spells.extend(spells.into_iter().map(|(lo, hi, key)| Obligation {
                file: k as u64,
                lo,
                hi,
                key,
            }));
            k += 1;
        }
        assert_eq!(b.overlay.files.len(), k);
        want_spells.sort();
        assert_eq!(b.overlay.spellings, want_spells, "{s:?}");
    }
    eprintln!("model: {ok} built ({copies} with copies), {cyclic} cyclic, {buried} buried");
    assert!(
        ok > 1000 && copies > 300 && cyclic > 50 && buried > 50,
        "{ok} {copies} {cyclic} {buried}"
    );
}

#[test]
fn wp188_ovly2_spans_are_piece_ranges_not_minimised_diff() {
    use slip_model::overlay::OverlaySpan;

    // Replacing `legacy::foo` with `legacy::bar` shares prefix `legacy::`, yet
    // the OVLY v2 span MUST be the piece's full range [4..15) -> [4..15), never
    // a minimised diff [12..15) -> [12..15).
    let pre = b"use(legacy::foo); del_me; tail;\n";
    let b = built(
        &[("/s/a.cc", pre)],
        vec![edit(0, 4, 15, vec![spell(0x21, b"legacy::bar")]), edit(0, 18, 26, vec![])],
    );
    assert!(b.overlay.has_spans());
    assert_eq!(b.blobs[0].1, b"use(legacy::bar); tail;\n");
    assert_eq!(
        b.overlay.files[0].spans,
        vec![
            OverlaySpan { pre_lo: 4, pre_hi: 15, post_lo: 4, post_hi: 15 },
            OverlaySpan { pre_lo: 18, pre_hi: 26, post_lo: 18, post_hi: 18 },
        ]
    );
    assert_eq!(b.overlay.spellings, vec![Obligation { file: 0, lo: 4, hi: 15, key: key_id(0x21) }]);
}

// §7.1 (WP-369): an edit that writes a line break into a preprocessing
// directive (here a `#define`'s replacement list, where a tier-2 edit
// lands) is refused, whatever piece writes it: spelled, literal,
// identifier, copy. The line break would end the directive and change the
// directive structure of the file. Without the line break, or outside the
// directive, the same edit is written.
#[test]
fn s7_1_line_break_in_a_define_is_refused() {
    let pre: &[u8] = b"#define F(x) old::f(x)\nint v = F(1);\n";
    let body = (13, 19);
    assert_eq!(&pre[body.0..body.1], b"old::f");
    let ident = |t: &[u8]| Piece::Identifier { text: t.to_vec(), key: None };
    let refused = |piece: Piece| {
        let (s, id, mem) = set(&[("/t/a.h", pre)], vec![edit(0, 13, 19, vec![piece])]);
        match build(&s, id, &mem) {
            Err(ApplyError::Invalid(m)) => m,
            other => panic!("expected Invalid, got {other:?}"),
        }
    };
    for piece in [
        spell(1, b"new::f\n"),
        spell(1, b"new::f\r\n"),
        lit(b"new::\nf"),
        lit(b"new::f\r"),
        copy(0, 23, 37),
    ] {
        let m = refused(piece.clone());
        assert!(
            m.contains("line break into a preprocessing directive"),
            "{piece:?} refused for the line break: {m}"
        );
    }
    // An identifier piece holding a line break is no valid set at all
    // (`spec/edits.md` §2.2: its text is one plain identifier).
    let mut s = set(&[("/t/a.h", pre)], vec![edit(0, 13, 19, vec![ident(b"g")])]).0;
    s.edits[0].pieces = vec![ident(b"g\n")];
    let m = s.validate().expect_err("an identifier piece with a line break is invalid");
    assert!(m.contains("not one plain identifier"), "{m}");
    // Without a line break: written.
    let b = built(&[("/t/a.h", pre)], vec![edit(0, 13, 19, vec![spell(1, b"new::f")])]);
    assert_eq!(b.blobs[0].1, b"#define F(x) new::f(x)\nint v = F(1);\n");
    // A line break outside the directive: written.
    let b = built(&[("/t/a.h", pre)], vec![edit(0, 27, 28, vec![lit(b"w\n")])]);
    assert_eq!(b.blobs[0].1, b"#define F(x) old::f(x)\nint w\n = F(1);\n");
    // A spliced directive line: its continuation is in the directive too.
    let spliced: &[u8] = b"#define G(x) \\\n  old::g(x)\nint u = G(1);\n";
    let at = spliced.windows(6).position(|w| w == b"old::g").expect("old::g") as u64;
    let (s, id, mem) = set(&[("/t/b.h", spliced)], vec![edit(0, at, at + 6, vec![lit(b"a\nb")])]);
    assert!(matches!(build(&s, id, &mem), Err(ApplyError::Invalid(m)) if m.contains("directive")));
    // A directive under one reading only (`??=` is `#` where trigraphs are
    // read): every reading is asked, as for an insertion.
    let tri: &[u8] = b"??=define H(x) old::h(x)\nint t = H(1);\n";
    let at = tri.windows(6).position(|w| w == b"old::h").expect("old::h") as u64;
    let (s, id, mem) = set(&[("/t/c.h", tri)], vec![edit(0, at, at + 6, vec![lit(b"a\nb")])]);
    assert!(matches!(build(&s, id, &mem), Err(ApplyError::Invalid(m)) if m.contains("directive")));
}

// §7.1 (WP-369): what the line-break check keeps. A line break written
// after a splice continues the directive's line, so the rest of the
// directive is still in it. An edit that holds a whole directive, from
// its first token to its line ending, rewrites it: what it writes there
// is its own, a directive or not.
#[test]
fn s7_1_line_break_kept_after_a_splice_or_over_a_whole_directive() {
    let pre: &[u8] = b"#define F(x) old::f(x)\nint v = F(1);\n";
    let b = built(&[("/t/a.h", pre)], vec![edit(0, 13, 19, vec![lit(b"new::\\\nf")])]);
    assert_eq!(b.blobs[0].1, b"#define F(x) new::\\\nf(x)\nint v = F(1);\n");
    let b = built(
        &[("/t/a.h", pre)],
        vec![edit(0, 0, 22, vec![lit(b"#define F(x) (x)\n#define G 1")])],
    );
    assert_eq!(b.blobs[0].1, b"#define F(x) (x)\n#define G 1\nint v = F(1);\n");
    let b = built(&[("/t/a.h", pre)], vec![edit(0, 0, 22, vec![lit(b"int f(int);\nint F(int)")])]);
    assert_eq!(b.blobs[0].1, b"int f(int);\nint F(int)\nint v = F(1);\n");
    // Inside the directive, without a splice: refused.
    let (s, id, mem) = set(&[("/t/a.h", pre)], vec![edit(0, 13, 19, vec![lit(b"new::\nf")])]);
    assert!(matches!(build(&s, id, &mem), Err(ApplyError::Invalid(m)) if m.contains("directive")));
}

// §7.1 (WP-369; review round 1, F5): a line break that only a nested
// edit writes, through a copy that carries it, is the outer edit's line
// break too. Whether an expansion holds one is kept as it is written, not
// scanned again at each level, so the copy must pass it on: here the
// define's body takes a copy of `b`'s `x y`, whose `x` an edit outside any
// directive replaces by a line break. Two levels deep, the same.
#[test]
fn s7_1_line_break_from_a_nested_edit_through_a_copy_is_refused() {
    let pre: &[u8] = b"#define F(x) old::f(x)\nint v = F(1);\n";
    let other: &[u8] = b"x y";
    let refused = |edits| {
        let (s, id, mem) = set(&[("/t/a.h", pre), ("/t/b.h", other)], edits);
        matches!(build(&s, id, &mem), Err(ApplyError::Invalid(m)) if m.contains("directive"))
    };
    assert!(refused(vec![edit(0, 13, 19, vec![copy(1, 0, 3)]), edit(1, 0, 1, vec![lit(b"\n")])]));
    assert!(refused(vec![
        edit(0, 13, 19, vec![copy(1, 0, 3)]),
        edit(1, 0, 3, vec![lit(b"("), copy(1, 0, 3), lit(b")")]),
        edit(1, 0, 1, vec![lit(b"\n")]),
    ]));
    // Without the nested line break: written.
    let b = built(
        &[("/t/a.h", pre), ("/t/b.h", other)],
        vec![edit(0, 13, 19, vec![copy(1, 0, 3)]), edit(1, 0, 1, vec![lit(b"z")])],
    );
    assert_eq!(b.blobs[0].1, b"#define F(x) z y(x)\nint v = F(1);\n");
}

// §7.1 (WP-369) with apply's fix round 13: where more than 16 readings of
// the file are live at once, an edit that writes a line break there is
// refused, as an insertion is. Sixteen `#include <R"dj(>` lines are each
// read as a header name and as a raw string literal running to a
// `// )dj"` line below. With fifteen, the same edit is written.
#[test]
fn s7_1_line_break_where_too_many_readings_are_live_is_refused() {
    let file = |n: usize| {
        let lines = (0..n).map(|j| format!("#include <R\"d{j}(>\n"));
        let closers = (0..n).map(|j| format!("// )d{j}\"\n"));
        lines.chain(closers).collect::<String>() + "int ins_t;\n"
    };
    let try_at = |pre: &str| {
        let at = pre.find("// )d0").expect("the first closer") as u64 + 3;
        let (s, id, mem) =
            set(&[("/t/a.cc", pre.as_bytes())], vec![edit(0, at, at + 1, vec![lit(b")\n")])]);
        build(&s, id, &mem)
    };
    assert!(
        matches!(try_at(&file(16)), Err(ApplyError::Invalid(m)) if m.contains("line break into a preprocessing directive"))
    );
    assert!(try_at(&file(15)).is_ok());
}
