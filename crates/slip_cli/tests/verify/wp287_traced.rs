//! WP-287 review round 1 (`spec/verify.md` §4 step 5 "Blame", §6.1 the
//! traced keys): a pair finding past the first `--locate` findings still
//! gets its field, so the classes table has no `untraced` row. Both images
//! trace the same keys: the pre-image's `take` in `pre_image` as well as
//! step 6's.

use super::*;

/// `u0.cpp` has two calls whose argument changes type (`h(1)` to `h('1')`
/// in `f0`, `h(3)` to `h('3')` in `f9`): two `changed` pair findings. With
/// `--locate 1` only the first is located, yet both are traced, so the
/// `changed` classes count 2 findings and none is `changed untraced`.
#[test]
fn wp287_a_pair_past_locate_is_traced_on_both_sides() {
    let f = Fixture::new_in(Fixture::scratch("wp287-traced"));
    let pre = "#include \"a.h\"\nint f0(old::S *s) { return old::g(s) + h(1); }\n\
               int f9() { return h(3); }\n";
    f.both("a.h", HEADER);
    f.both("u0.cpp", pre);
    f.both("u1.cpp", U1);
    f.db(&["u0.cpp", "u1.cpp"]);
    let plan = f.parse();
    f.write("post/u0.cpp", &pre.replace("h(1)", "h('1')").replace("h(3)", "h('3')"));
    let mut s = Vec::new();
    let mut args = image(&f, &mut s);
    args.extend(["--locate", "1"]);
    let (out, report) = f.verify_report(&plan, &args);
    assert_verdict(&out, &report, "not_verified");
    let classes = get(&report, "classes").as_array().unwrap();
    let changed: Vec<(String, u64)> = classes
        .iter()
        .map(|c| (str_at(c, "class").to_owned(), u64_at(c, "keys")))
        .filter(|(c, _)| c.starts_with("changed "))
        .collect();
    assert_eq!(changed.iter().map(|(_, k)| k).sum::<u64>(), 2, "{changed:?}");
    assert!(changed.iter().all(|(c, _)| c != "changed untraced"), "{changed:?}");
}
