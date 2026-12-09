//! Review probes for WP-366, rendered and judged (clang 19, `slip verify` in the
//! verify target).
use super::*;

/// One written argument (`names.def`'s `dep_anchor`) with two landings: in
/// `legacy::stays` (kept by P0) the parameter is also a `##` operand
/// (`n##_tag`); in the moving `legacy::local_mover` P0 spells
/// `legacy::dep_anchor`. Rule 3 raises the keeping landing to rung 3 without
/// reading its chain, so the paste hop is never seen: the site is edited to
/// `::legacy::dep_anchor`, and the pasted token becomes
/// `::legacy::dep_anchor_tag`, which no longer names `stays`' parameter.
const PASTE_KEEP_DEF: &str = "NAME(dep_anchor)\n";
const PASTE_KEEP_CPP: &str = "namespace legacy {\nint dep_anchor();\nint dep_anchor_tag = 7;\n#define NAME(n) inline int stays(int dep_anchor_tag) { return n() + n##_tag; }\n#include \"names.def\"\n#undef NAME\n}\nnamespace legacy {\ninline int local_mover() { return 0\n#define NAME(n) + n()\n#include \"names.def\"\n; }\n}\nint legacy::dep_anchor() { return 1; }\nint main() { return legacy::stays(1) + legacy::local_mover() - 3; }\n";
const PASTE_KEEP_POLICY: &str =
    "stay legacy::dep_anchor\nstay legacy::dep_anchor_tag\nstay legacy::stays\n";

/// What the engine, clang and verify say (diagnostic, never fails).
#[test]
fn zz_rq366_paste_keep_landing_report() {
    let files = [("names.def", PASTE_KEEP_DEF), ("m.cpp", PASTE_KEEP_CPP)];
    let done = converge("zz_rq366_paste_keep_r", &files, &one("m.cpp"), PASTE_KEEP_POLICY);
    let e = engine(&done);
    let (pre, post) =
        if e.accepted && e.edited { case_exits(&done, &["m.cpp"]) } else { (None, None) };
    eprintln!(
        "ZZREPORT accepted={} edited={} clang_ok={} verified={:?} exits pre={pre:?} post={post:?} refusals={:?} rung3={} paste_hop={}\n{}",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.verified,
        e.refusals,
        t1_count(&done, "m4.rq.t1.rung3"),
        t1_count(&done, "m4.rq.t1.paste_hop"),
        t1_images(&done)
    );
}

/// The expected behaviour: the landing that rule 3 would edit passes through a
/// `##` use, so the site is refused `pasted` (design macro-sites §6 A1), never
/// edited.
#[test]
fn zz_rq366_paste_keep_landing_refuses_pasted() {
    let files = [("names.def", PASTE_KEEP_DEF), ("m.cpp", PASTE_KEEP_CPP)];
    let done = converge("zz_rq366_paste_keep", &files, &one("m.cpp"), PASTE_KEEP_POLICY);
    assert_t1_refused("zz_rq366_paste_keep", &done, "pasted");
    assert_eq!(engine_text(&done, "names.def"), PASTE_KEEP_DEF);
}
