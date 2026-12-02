// Review 243 probes (zz, not for landing as is). Included at the end of relocate_render.rs.

/// [`fold_rounds_std`] with a round cap of `cap`; returns the rounds and whether the
/// last one converged (no refusal), failed `ContentKeySplit`, or hit the cap.
fn zz243_rounds(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
    cap: usize,
) -> (Vec<Round>, &'static str) {
    let fx = Fixture::build_std(tag, files, obs, "c++20");
    let rel = |p: &[u8]| {
        String::from_utf8_lossy(p)
            .strip_prefix(&format!("{}/", fx.tree.root().to_string_lossy()))
            .unwrap_or_default()
            .to_owned()
    };
    let mut pins: Vec<Digest> = Vec::new();
    let mut rounds = Vec::new();
    for _ in 0..cap {
        let mut opts = FoldOptions::new(rule(), fx.ownership.clone());
        opts.policy = Policy::parse(policy).unwrap();
        opts.pins.clone_from(&pins);
        match fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts) {
            Err(FoldError::ContentKeySplit { staying, moving, .. }) => {
                rounds.push(Round::Split((rel(&staying.0), staying.1), (rel(&moving.0), moving.1)));
                eprintln!("zz243 {tag}: {rounds:?}");
                return (rounds, "split");
            }
            Err(e) => panic!("{tag}: fold: {e} (after {rounds:?})"),
            Ok(out) => {
                let refusals: Vec<_> = out
                    .file_parts
                    .values()
                    .flat_map(|p| &p.blocks)
                    .flat_map(|b| &b.refusals)
                    .collect();
                rounds.push(Round::Refused(refusals.iter().map(|r| r.kind).collect()));
                if refusals.is_empty() {
                    eprintln!("zz243 {tag}: {rounds:?}");
                    return (rounds, "converged");
                }
                let fresh: BTreeSet<Digest> = refusals
                    .iter()
                    .flat_map(|r| r.pins.iter().copied())
                    .filter(|k| !pins.contains(k))
                    .collect();
                assert!(!fresh.is_empty(), "{tag}: refusals that pin nothing new: {rounds:?}");
                pins.extend(fresh);
            }
        }
    }
    eprintln!("zz243 {tag}: cap {cap}: {rounds:?}");
    (rounds, "cap")
}

/// Variant A: a true collision whose two copies both sit in a refused block
/// (`pq.inc`'s included mixed opening, `include_split`, N2), with a third copy in a
/// moving block. Round 1 refuses; round 2 keeps the included block whole (both copies
/// stay) and the third copy moves: the fold must fail naming a pq.inc copy and the
/// x.h copy.
#[test]
fn zz_review243_both_copies_in_refused_block_true_collision() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); struct P { int p; }; \
               static_assert(sizeof(int) >= 2); struct Q { int q; }; }\n";
    let x = "#pragma once\n\
             namespace legacy { namespace inner { struct S { int s; }; } }\n\
             namespace legacy {\n#include \"pq.inc\"\n}\n\
             namespace legacy { namespace inner { static_assert(sizeof(int) >= 2); \
             constexpr int k2() { return 1; } } }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::inner::S){1}.s + $(legacy::inner::P){2}.p \
             + $(legacy::inner::Q){3}.q + $(legacy::inner::k2)() + $(legacy::k)(); }\n";
    let files = [("pq.inc", inc), ("x.h", x), ("m.cpp", m)];
    let (rounds, end) = zz243_rounds(
        "zz243_both_in_refused",
        &files,
        &one("m.cpp"),
        "stay legacy::inner::S\nstay legacy::inner::P\n",
        6,
    );
    assert_eq!(end, "split", "{rounds:?}");
    assert!(matches!(&rounds[0], Round::Refused(k) if k.iter().all(|k| *k == IS)), "{rounds:?}");
    let Round::Split(st, mv) = rounds.last().unwrap() else { unreachable!() };
    assert_eq!(st.0, "pq.inc", "{rounds:?}");
    assert_eq!(mv, &("x.h".to_owned(), nth_offset(x, "static_assert(", 0)), "{rounds:?}");
}

/// Variant A control: without the moving copy, both copies stay and it converges.
#[test]
fn zz_review243_both_copies_in_refused_block_control() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); struct P { int p; }; \
               static_assert(sizeof(int) >= 2); struct Q { int q; }; }\n";
    let x = "#pragma once\n\
             namespace legacy { namespace inner { struct S { int s; }; } }\n\
             namespace legacy {\n#include \"pq.inc\"\n}\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::inner::S){1}.s + $(legacy::inner::P){2}.p \
             + $(legacy::inner::Q){3}.q + $(legacy::k)(); }\n";
    let files = [("pq.inc", inc), ("x.h", x), ("m.cpp", m)];
    let r = run(
        "zz243_both_in_refused_ctl",
        &files,
        &one("m.cpp"),
        "stay legacy::inner::S\nstay legacy::inner::P\n",
    );
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.stays("legacy::inner::Q"), "{}", r.summary());
}

/// Variant B: a true collision across two TUs, only one TU's file refusing. `x.h`
/// (TU m) keeps a copy beside `S`; `y.h` (TU n) refuses `macro_body` at `SM` and holds a
/// moving copy in a separate, unrefused block. Round 1 refuses (y.h), round 2 must fail
/// with the x.h staying copy and the y.h moving copy.
#[test]
fn zz_review243_two_tus_true_collision_one_refuses() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n";
    let y = "#pragma once\n\
             #define SM struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { SM }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); constexpr int k() { return 1; } }\n";
    let mc = "#include \"x.h\"\nint use() { return $(legacy::S){1}.s; }\n";
    let nc = "#include \"y.h\"\n\
              int use2() { return $(legacy::P){2}.p + $(legacy::Q){3}.q + $(legacy::k)(); }\n";
    let files = [("x.h", x), ("y.h", y), ("m.cpp", mc), ("n.cpp", nc)];
    let obs: [(&str, &[&str]); 2] = [("m.cpp", &[]), ("n.cpp", &[])];
    let (rounds, end) =
        zz243_rounds("zz243_two_tus", &files, &obs, "stay legacy::S\nstay legacy::P\n", 6);
    assert_eq!(end, "split", "{rounds:?}");
    assert_eq!(
        rounds,
        [
            Round::Refused(vec![BlockRefusalKind::MacroBody]),
            Round::Split(
                ("x.h".to_owned(), nth_offset(x, "static_assert(", 0)),
                ("y.h".to_owned(), nth_offset(y, "static_assert(", 0)),
            ),
        ]
    );
}

/// Variant C: a refusal chain longer than the drivers' 4 rounds, with a true collision
/// behind it. Each pin keeps the next specialisation by S7, whose macro then mixes.
/// With cap 4 the run ends at the cap (no collision read, nothing applied); with cap 8
/// the collision is read in the first refusal-free round.
#[test]
fn zz_review243_chain_beyond_cap() {
    let x = "#pragma once\n\
             #define SM struct P { int p; }; template <class T> struct Q { T q; };\n\
             #define TM template <> struct Q<int> { int z; }; template <class T> struct R { T r; };\n\
             #define UM template <> struct R<int> { int z; }; template <class T> struct T1 { T t; };\n\
             #define VM template <> struct T1<int> { int z; }; template <class T> struct U { T u; };\n\
             #define WM template <> struct U<int> { int z; }; struct W { int w; };\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { SM }\nnamespace legacy { TM }\nnamespace legacy { UM }\n\
             namespace legacy { VM }\nnamespace legacy { WM }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::P){2}.p \
             + $(legacy::Q)<char>{3}.q + $(legacy::Q|legacy::Q<int>)<int>{4}.z \
             + $(legacy::R)<char>{5}.r + $(legacy::R|legacy::R<int>)<int>{6}.z \
             + $(legacy::T1)<char>{7}.t + $(legacy::T1|legacy::T1<int>)<int>{8}.z \
             + $(legacy::U)<char>{9}.u + $(legacy::U|legacy::U<int>)<int>{10}.z \
             + $(legacy::W){11}.w + $(legacy::k)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let pol = "stay legacy::S\nstay legacy::P\n";
    let (r4, e4) = zz243_rounds("zz243_chain4", &files, &one("m.cpp"), pol, 4);
    let (r8, e8) = zz243_rounds("zz243_chain8", &files, &one("m.cpp"), pol, 8);
    eprintln!("cap4 {e4} {r4:?}\ncap8 {e8} {r8:?}");
    assert_eq!(e4, "cap");
    assert_eq!(e8, "split");
    assert_eq!(
        r8.last().unwrap(),
        &Round::Split(
            ("x.h".to_owned(), nth_offset(x, "static_assert(", 0)),
            ("x.h".to_owned(), nth_offset(x, "static_assert(", 1)),
        )
    );
}

/// Q1: a `moves` policy line on the key a refusal pins. `moves` overrides S2 only, so
/// the pin keeps `Q` and the refusal is met (M3b's argument): round 2 converges.
#[test]
fn zz_review243_moves_on_pinned_key() {
    let files = [("x.h", WP232_N1_MACRO_X), ("m.cpp", WP232_N1_MACRO_M)];
    let (rounds, end) = zz243_rounds(
        "zz243_moves_pinned",
        &files,
        &one("m.cpp"),
        "stay legacy::S\nstay legacy::P\nmoves legacy::Q\n",
        6,
    );
    assert_eq!(end, "converged", "{rounds:?}");
    assert_eq!(rounds.len(), 2, "{rounds:?}");
}

/// Q3: variant 3 and 3b re-run through this loop (both offsets checked).
#[test]
fn zz_review243_v3_offsets() {
    let x = "#pragma once\n\
             #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { struct S { int s; }; }\n\
             namespace legacy { SM }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); constexpr int k() { return 1; } }\n";
    let files = [("x.h", x), ("m.cpp", WP232_N1_MACRO_M)];
    let (rounds, end) =
        zz243_rounds("zz243_v3", &files, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n", 6);
    assert_eq!(end, "split");
    assert_eq!(
        rounds[1],
        Round::Split(
            ("x.h".to_owned(), nth_offset(x, "SM }", 0)),
            ("x.h".to_owned(), nth_offset(x, "static_assert(", 1)),
        )
    );
}
