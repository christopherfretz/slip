//! Review probes for WP-436 round 2: the unread-chain guard of the fold.
//! Each case is planned with the given observers, then the final image is
//! compiled under every listed configuration, including ones no observer read.

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

use wraps_driver::{Variant, clang_check, rule, run_checked};

fn probe(
    name: &str,
    policy: &str,
    src: &str,
    views: &[(&str, &[&str])],
    configs: &[&[&str]],
) -> usize {
    let files = [("a.cpp", src)];
    let v = Variant {
        class: "w1",
        name,
        policy,
        files: &files,
        views: Some(views),
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    };
    let c = run_checked(&v, &rule());
    eprintln!("[{name}] rounds={} refusals={:?}", c.rounds.len(), c.refusals(0));
    eprintln!("---- {name} a.cpp ----\n{}----", c.post_of("a.cpp"));
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
    for flags in configs {
        let tag = format!("{name}-{}", flags.join("_"));
        let got = clang_check(&tag, &c.post, flags, "#include \"a.cpp\"\n");
        eprintln!("[{name}] config {flags:?}: {got}");
        assert_eq!(got, "ok", "{name} {flags:?}");
    }
    c.rounds.len()
}

/// A stayer right before an unread chain of movers: the run ends at the
/// chain's opener and does not intersect it, so the wrap should still be kept
/// (one round), and the unread twin of the mover moves with it.
#[test]
fn zz_r2_stayer_touching_unread_mover_chain_keeps_wrap() {
    let src = "namespace legacy {
inline int keep1() { return 1; }
#ifndef ALT
inline int mv() { return 2; }
#else
inline int mv() { return 3; }
#endif
inline int other() { return 0; }
}
inline int use() { return legacy::keep1() + legacy::mv() + legacy::other(); }
";
    let rounds = probe("zz-r2-touch-before", "stay legacy::keep1\n", src, &[("a.cpp", &[])], &[
        &[],
        &["-DALT"],
    ]);
    assert_eq!(rounds, 1, "guard wider than its case: a run that only touches the chain");
}

/// The mirror boundary: the stayer run starts right at the chain's `#endif`.
#[test]
fn zz_r2_stayer_after_unread_mover_chain_keeps_wrap() {
    let src = "namespace legacy {
inline int first() { return 9; }
#ifndef ALT
inline int mv() { return 2; }
#else
inline int mv() { return 3; }
#endif
inline int keep1() { return 1; }
inline int other() { return 0; }
}
inline int use() { return legacy::first() + legacy::keep1() + legacy::mv() + legacy::other(); }
";
    let rounds = probe("zz-r2-touch-after", "stay legacy::keep1\n", src, &[("a.cpp", &[])], &[
        &[],
        &["-DALT"],
    ]);
    assert_eq!(rounds, 1, "guard wider than its case: a run that only touches the chain");
}

/// Two observers read the first and last arms of a three-arm chain; the
/// middle arm is read by nobody. The union of read witnesses must not cover it.
#[test]
fn zz_r2_two_observers_middle_arm_unread() {
    let src = "namespace legacy {
int lead() { return 0; }
#if defined(FIRST)
int keep() { return 1; }
#elif defined(ALT)
int keep() { return 2; }
#else
int keep() { return 3; }
#endif
int tail() { return 4; }
}
int use() { return legacy::lead() + legacy::keep() + legacy::tail(); }
";
    probe(
        "zz-r2-two-obs-middle",
        "stay legacy::keep\n",
        src,
        &[("a.cpp", &["-DFIRST"]), ("a.cpp", &[])],
        &[&[], &["-DFIRST"], &["-DALT"]],
    );
}

/// Every arm read by some observer: the guard must let the per-branch wraps
/// through (the gain the package is for), and every configuration compiles.
#[test]
fn zz_r2_two_observers_all_arms_read_wraps() {
    let src = "namespace legacy {
inline int keep1() { return 1; }
#ifndef ALT
inline int keep2() { return 2; }
#else
inline int keep2() { return 3; }
#endif
inline int other() { return 0; }
}
inline int use() { return legacy::keep1() + legacy::keep2() + legacy::other(); }
";
    let rounds = probe(
        "zz-r2-all-read",
        "stay legacy::keep1\nstay legacy::keep2\n",
        src,
        &[("a.cpp", &[]), ("a.cpp", &["-DALT"])],
        &[&[], &["-DALT"]],
    );
    assert_eq!(rounds, 1);
}

/// An `#if 0` block with no alternative between two stayers, one observer.
#[test]
fn zz_r2_if0_between_stayers() {
    let src = "namespace legacy {
inline int keep1() { return 1; }
#if 0
inline int dead() { return 7; }
#endif
inline int keep2() { return 2; }
inline int other() { return 0; }
}
inline int use() { return legacy::keep1() + legacy::keep2() + legacy::other(); }
";
    probe("zz-r2-if0", "stay legacy::keep1\nstay legacy::keep2\n", src, &[("a.cpp", &[])], &[&[]]);
}

/// D-skip: an unread one-arm group between two stayers. The bytes around it
/// stay, so it must stay in `legacy`; compiled under the configuration no
/// observer read, a caller of the unread definition must still resolve.
#[test]
fn zz_r2_unread_single_arm_between_stayers() {
    let src = "namespace legacy {
inline int keep1() { return 1; }
#ifdef ALT
inline int keep3() { return 3; }
#endif
inline int keep2() { return 2; }
inline int other() { return 0; }
}
#ifdef ALT
inline int alt_use() { return legacy::keep3(); }
#endif
inline int use() { return legacy::keep1() + legacy::keep2() + legacy::other(); }
";
    probe(
        "zz-r2-unread-one-arm",
        "stay legacy::keep1\nstay legacy::keep2\n",
        src,
        &[("a.cpp", &[])],
        &[&[], &["-DALT"]],
    );
}

/// The same with the unread alternative in the `#else` of an empty taken arm.
#[test]
fn zz_r2_unread_else_between_stayers() {
    let src = "namespace legacy {
inline int keep1() { return 1; }
#ifndef ALT
#else
inline int keep3() { return 3; }
#endif
inline int keep2() { return 2; }
inline int other() { return 0; }
}
#ifdef ALT
inline int alt_use() { return legacy::keep3(); }
#endif
inline int use() { return legacy::keep1() + legacy::keep2() + legacy::other(); }
";
    probe(
        "zz-r2-unread-else-empty",
        "stay legacy::keep1\nstay legacy::keep2\n",
        src,
        &[("a.cpp", &[])],
        &[&[], &["-DALT"]],
    );
}
