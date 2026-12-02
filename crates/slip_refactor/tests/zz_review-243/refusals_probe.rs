// Review 243 probes (zz): a map-level refusal (`inline_mismatch`, blocks.rs) is no
// fold refusal, so `round_refuses` is false and Pass 5b reads that round's sides.
// Included at the end of relocate_refusals.rs.

const ZZ243_DEP: &str = "#pragma once\ninline namespace acme {\nint x;\n}\n";

/// The round 1 fold reads a collision (block 1's copy stays beside `S`, block 2's moves
/// with `f`), although the map refuses `inline_mismatch` at block 2 pinning `f()`; in
/// the `--on-refusal pin` loop's round 2 both copies stay and nothing collides.
#[test]
fn zz_review243_map_refusal_round_reads_collision() {
    let a = "#include \"dep/acme.h\"\n\
             namespace legacy {\nstruct S { int s; };\nstatic_assert(sizeof(int) >= 2);\n}\n\
             namespace legacy {\nstatic_assert(sizeof(int) >= 2);\ninline int f() { return 1; }\n}\n";
    let files = [("dep/acme.h", ZZ243_DEP), ("a.cpp", a)];
    let lp = pin_loop("zz243-map-collision", &rule(), "stay legacy::S\n", &files, None);
    eprintln!("zz243 map: {:?} rounds={} {:?}", lp.end, lp.rounds, lp.refusals);
    // The control: the pin the map would add, given by hand: converges.
    let lp2 = pin_loop(
        "zz243-map-collision-pinned",
        &rule(),
        "stay legacy::S\nstay legacy::f()\n",
        &files,
        None,
    );
    eprintln!("zz243 map pinned: {:?} rounds={} {:?}", lp2.end, lp2.rounds, lp2.refusals);
    // Control 2: no copy beside `S`: round 1 refuses `inline_mismatch` at the map.
    let a3 = "#include \"dep/acme.h\"\n\
              namespace legacy {\nstruct S { int s; };\n}\n\
              namespace legacy {\nstatic_assert(sizeof(int) >= 2);\ninline int f() { return 1; }\n}\n";
    let files3 = [("dep/acme.h", ZZ243_DEP), ("a.cpp", a3)];
    let lp3 = pin_loop("zz243-map-nocopy", &rule(), "stay legacy::S\n", &files3, None);
    eprintln!("zz243 map nocopy: {:?} rounds={} {:?}", lp3.end, lp3.rounds, lp3.refusals);
    assert_converged("zz243-map-collision-pinned", &lp2, None);
    assert_converged("zz243-map-nocopy", &lp3, None);
    assert!(
        matches!(&lp.end, End::FoldError(e) if e.contains("content_key_split")),
        "{:?}",
        lp.end
    );
    assert_eq!(lp.rounds, 1);
}
