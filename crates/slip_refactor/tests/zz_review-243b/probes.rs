// Review 243b probes (zz, not for landing as is). Included at the end of relocate_render.rs.

const ZZ243B_SA: &str = "static_assert(sizeof(int) >= 2);";
const ZZ243B_SB: &str = "static_assert(sizeof(long) >= 4);";

/// One fold round (no pins) of `files`, `m.cpp` the observer.
fn zz243b_fold1(tag: &str, files: &[(&str, &str)], policy: &str) -> Result<FoldOutput, FoldError> {
    let fx = Fixture::build_std(tag, files, &one("m.cpp"), "c++20");
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone());
    opts.policy = Policy::parse(policy).unwrap();
    fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts)
}

fn zz243b_rel(p: &[u8]) -> String {
    let s = String::from_utf8_lossy(p).into_owned();
    s.rsplit('/').next().unwrap().to_owned()
}

/// The error of a refusal-free round: (id, staying, moving), files by basename.
fn zz243b_split(tag: &str, x: &str) -> (Digest, (String, u64), (String, u64)) {
    let m = "#include \"x.h\"\nint use() { return $(legacy::S){1}.s + $(legacy::M){2}.y; }\n";
    match zz243b_fold1(tag, &[("x.h", x), ("m.cpp", m)], "stay legacy::S\n") {
        Err(FoldError::ContentKeySplit { id, staying, moving }) => {
            (id, (zz243b_rel(&staying.0), staying.1), (zz243b_rel(&moving.0), moving.1))
        }
        Err(e) => panic!("{tag}: {e}"),
        Ok(out) => panic!("{tag}: Ok, provisional {:?}", out.provisional_collisions),
    }
}

/// Q1: a refusal-free round with two collisions names the smallest id, in either text
/// order, with that id's own offsets; the id comes from one-collision trees (an oracle
/// independent of the two-collision path).
#[test]
fn zz_review243b_two_collisions_error_is_smallest_id() {
    let one_x = |sa: &str| {
        format!(
            "#pragma once\nnamespace legacy {{ struct S {{ int s; }}; {sa} }}\n\
             namespace legacy {{ {sa} struct M {{ int y; }}; }}\n"
        )
    };
    let (ida, _, _) = zz243b_split("zz243b_a", &one_x(ZZ243B_SA));
    let (idb, _, _) = zz243b_split("zz243b_b", &one_x(ZZ243B_SB));
    assert_ne!(ida, idb);
    let (min_id, min_sa) = if ida < idb { (ida, ZZ243B_SA) } else { (idb, ZZ243B_SB) };
    for (n, (f1, f2, s1, s2)) in [
        (ZZ243B_SA, ZZ243B_SB, ZZ243B_SA, ZZ243B_SB),
        (ZZ243B_SB, ZZ243B_SA, ZZ243B_SB, ZZ243B_SA),
        (ZZ243B_SA, ZZ243B_SB, ZZ243B_SB, ZZ243B_SA),
        (ZZ243B_SB, ZZ243B_SA, ZZ243B_SA, ZZ243B_SB),
    ]
    .into_iter()
    .enumerate()
    {
        let x = format!(
            "#pragma once\nnamespace legacy {{ struct S {{ int s; }}; {f1} {f2} }}\n\
             namespace legacy {{ {s1} {s2} struct M {{ int y; }}; }}\n"
        );
        let (id, st, mv) = zz243b_split(&format!("zz243b_ab{n}"), &x);
        assert_eq!(id, min_id, "order {n}");
        assert_eq!(st, ("x.h".to_owned(), nth_offset(&x, min_sa, 0)), "order {n}");
        assert_eq!(mv, ("x.h".to_owned(), nth_offset(&x, min_sa, 1)), "order {n}");
        eprintln!("zz243b order {n}: {id} {st:?} {mv:?}");
    }
}

/// Q2: the refused round's provisional set is every collision (both ids, id order, each
/// with its own offsets), and its first is what the refusal-free tree errors on.
#[test]
fn zz_review243b_refused_round_records_both() {
    let x = format!(
        "#pragma once\n#define SM struct P {{ int p; }}; struct Q {{ int q; }};\n\
         namespace legacy {{ struct S {{ int s; }}; {ZZ243B_SB} {ZZ243B_SA} }}\n\
         namespace legacy {{ SM }}\n\
         namespace legacy {{ {ZZ243B_SA} {ZZ243B_SB} struct M {{ int y; }}; }}\n"
    );
    let m = "#include \"x.h\"\nint use() { return $(legacy::S){1}.s + $(legacy::M){2}.y \
             + $(legacy::P){3}.p + $(legacy::Q){4}.q; }\n";
    let out = zz243b_fold1("zz243b_refused", &[("x.h", &x), ("m.cpp", m)], "stay legacy::S\nstay legacy::P\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let kinds: Vec<_> = out
        .file_parts
        .values()
        .flat_map(|p| &p.blocks)
        .flat_map(|b| &b.refusals)
        .map(|r| r.kind)
        .collect();
    assert_eq!(kinds, [BlockRefusalKind::MacroBody]);
    let all = &out.provisional_collisions;
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[0].id < all[1].id);
    for c in all {
        // Which assert is this? Find by staying offset.
        let sa = if (c.staying.1 as usize) == x.find(ZZ243B_SA).unwrap() { ZZ243B_SA } else { ZZ243B_SB };
        assert_eq!(c.staying.1, nth_offset(&x, sa, 0), "{c:?}");
        assert_eq!(c.moving.1, nth_offset(&x, sa, 1), "{c:?}");
    }
    // The refusal-free twin (no SM block) errors on all[0].
    let x2 = format!(
        "#pragma once\nnamespace legacy {{ struct S {{ int s; }}; {ZZ243B_SB} {ZZ243B_SA} }}\n\
         namespace legacy {{ {ZZ243B_SA} {ZZ243B_SB} struct M {{ int y; }}; }}\n"
    );
    let (id, _, _) = zz243b_split("zz243b_refused_twin", &x2);
    assert_eq!(id, all[0].id);
}
