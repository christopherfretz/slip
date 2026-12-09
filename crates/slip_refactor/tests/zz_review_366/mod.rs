//! Review probes for WP-366 (tier-1 names in macro arguments), at the
//! requalifier's claims.
use super::*;

/// `names.def`'s `dep_anchor` has two landings: in `legacy::stays` (P0 keeps)
/// the parameter is also a `##` operand (`n##_tag`); in the moving
/// `legacy::local_mover` P0 spells `legacy::dep_anchor`. Rule 3 raises the
/// keeping landing to rung 3 without reading its chain: the site is a
/// `replace` (`::legacy::dep_anchor`, votes 2) where design A1 wants
/// `refuse(pasted)`. The rendered twin is `zz_review_366/render.rs`.
#[test]
fn zz_rq366_claim_rung3_keep_landing_reads_its_chain() {
    let files = [
        ("names.def", "NAME(dep_anchor)\n"),
        (
            "m.cpp",
            "namespace legacy {\nint dep_anchor();\nint dep_anchor_tag = 7;\n#define NAME(n) inline int stays(int dep_anchor_tag) { return n() + n##_tag; }\n#include \"names.def\"\n#undef NAME\n}\nnamespace legacy {\ninline int local_mover() { return 0\n#define NAME(n) + n()\n#include \"names.def\"\n; }\n}\nint legacy::dep_anchor() { return 1; }\nint main() { return legacy::stays(1) + legacy::local_mover() - 3; }\n",
        ),
    ];
    let s = one(
        "zz-rq366-paste-keep",
        &files,
        None,
        "stay legacy::dep_anchor\nstay legacy::dep_anchor_tag\nstay legacy::stays\n",
    );
    let c = s.claim("names.def", "dep_anchor");
    assert_eq!((c.stance, c.reason), (Stance::Refuse, Reason::Pasted), "{c:?}\n{}", dump(&s));
}
