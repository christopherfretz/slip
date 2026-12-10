//! Review probes for WP-374 round 2 (the site's fates guard beside a
//! landing's guard).

use super::*;

/// The sibling of `rq_t1_claim_site_guard_beside_own_refusal` on the
/// written-through arm: `v` is a paste edge through `P` (the site's fates
/// refuse, cause `paste_edge`) and the other landing, through `V`'s
/// `__VA_OPT__`, wants the same edit but is guarded (cause `va_opt`). The
/// landings combine to a replace written through the guarded landing
/// (`By::Through`). A refusal names every cause: both notes, both counters.
#[test]
fn zz_wp374_site_guard_beside_through() {
    let src = "namespace legacy { inline int v = 1; inline int v_t = 3; }\n#define P(e) (e + e##_t)\n#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n#define BOTH(x) inline int f1() { return P(x); } inline int f2() { return V(x); }\nBOTH(legacy::v)\nint main() { return f1() * 10 + f2() == 41 ? 0 : 1; }\n";
    let s = one("zz374-site-through", &[("m.cpp", src)], None, "");
    let c = s.claim("m.cpp", "legacy::v").clone();
    let counters = s.claim_counters();
    eprintln!("{c:?}\n{counters:?}");
    assert_eq!((c.stance, c.votes), (Stance::Refuse, 2), "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause va_opt"), "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause paste_edge"), "{c:?}");
    assert_eq!(counters.get("m4.rq.t1.paste_edge"), Some(&1), "{counters:?}");
}

/// The F1 shape (an own refusal beside the site's guard), counted: the site's
/// cause is counted once and the landing's once.
#[test]
fn zz_wp374_site_guard_beside_own_counted_once() {
    let src = "namespace legacy { inline int v = 1; inline int v_t = 3; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\n#define P(e) (e + e##_t)\n#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n#define BOTH(x) inline int f1() { return P(x); } namespace other { inline int f2() { return V(x); } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 42 ? 0 : 1; }\n";
    let s = one("zz374-site-own", &[("m.cpp", src)], None, "");
    let c = s.claim("m.cpp", "legacy::v").clone();
    let counters = s.claim_counters();
    eprintln!("{c:?}\n{counters:?}");
    assert_eq!(c.pins, ["legacy::inner::v", "legacy::v"], "{c:?}");
    assert_eq!(counters.get("m4.rq.t1.paste_edge"), Some(&1), "{counters:?}");
    assert_eq!(counters.get("m4.rq.t1.va_opt"), Some(&1), "{counters:?}");
}

/// A keep raised by rule 3 written through a guarded landing (`By::Through`):
/// the keeping landing's chain passes `__VA_OPT__` (its own guard, cause
/// `va_opt`) and its argument's last token is a `##` operand (`n##_tag`, the
/// site's fates: cause `paste_edge`). A refusal names every cause: both notes,
/// both counters (as the `By::Own` arm now does).
#[test]
fn zz_wp374_site_guard_beside_raised_through() {
    let s = rq_t1_raised(
        "zz374-raised-through",
        "#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n",
        "inline int stays(int dep_anchor_tag) { return V(n()) + n##_tag; }",
        "stay legacy::dep_anchor\nstay legacy::dep_anchor_tag\nstay legacy::stays\n",
    );
    let c = s.claim("names.def", "dep_anchor").clone();
    let counters = s.claim_counters();
    eprintln!("{c:?}\n{counters:?}\n{}", dump(&s));
    assert_eq!(c.stance, Stance::Refuse, "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause va_opt"), "{c:?}");
    assert!(c.notes.iter().any(|n| n == "cause paste_edge"), "{c:?}");
    assert_eq!(counters.get("m4.rq.t1.paste_edge"), Some(&1), "{counters:?}");
}
