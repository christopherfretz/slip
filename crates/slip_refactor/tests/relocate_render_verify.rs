//! The cases of `relocate_render.rs`, with `slip verify` run on every converged image
//! (`docs/wp/WP-220.md`, part 2). A plan the fold converges on that verify does not
//! accept fails its case, unless `relocate_render.p1` pins it with the shape of its
//! rejection: class `I` (verify cannot decide), `P1` (verify rejects the prediction) or
//! `H` (the harness or tooling). The gate runs this target and not `relocate_render`
//! (`xtask/src/ci.rs`, `NOT_IN_GATE`): every case is here.
//!
//! Below the cases, the tests of the hook itself (`common/verify_cli.rs`): the findings
//! of review-220 (MF2, SF1, SF4) as permanent tests.

#[path = "relocate_render.rs"]
mod cases;

use std::path::{Path, PathBuf};

use cases::common::{self, verify_cli};
use verify_cli::{Class, Expect, Image, Outcome, Pin, Rejection};

/// A tree `pre/a.cpp`, `post/a.cpp` under the work root.
fn tree(name: &str, pre: &str, post: &str) -> PathBuf {
    let root = common::work_root().join("verify-hook").join(name);
    let _ = std::fs::remove_dir_all(&root);
    for (d, t) in [("pre", pre), ("post", post)] {
        std::fs::create_dir_all(root.join(d)).unwrap();
        std::fs::write(root.join(d).join("a.cpp"), t).unwrap();
    }
    root
}

const PRE: &str = "namespace legacy { constexpr int f() { return 1; } }\n\
                   constexpr int g() { return legacy::f(); }\n";
/// `f` moves and its body changes: a mismatch at `legacy::f()`, nothing indeterminate.
const POST_WRONG: &str = "namespace acme { constexpr int f() { return 2; } }\n\
                          constexpr int g() { return acme::f(); }\n";

fn image<'a>(root: &'a Path, post: &'a Path, stays: &'a [&'a str]) -> Image<'a> {
    Image {
        pre: root,
        post,
        observers: &[("a.cpp", &[])],
        declared: "relocate legacy => :: acme\n",
        kept_keys: &[],
        stays,
        std: "c++20",
    }
}

fn pin(class: Class, expect: &str) -> Pin {
    Pin {
        tag: "t".to_owned(),
        class,
        why: "a pin of the test",
        expect: Pin::parse_expect(expect).unwrap(),
    }
}

/// The hook sees a plain mismatch.
#[test]
fn hook_sees_a_mismatch() {
    let root = tree("mm", PRE, POST_WRONG);
    let o = verify_cli::verify_image(
        &root.join("work"),
        &image(&root.join("pre"), &root.join("post"), &[]),
    );
    assert!(
        matches!(&o, Outcome::Rejected(r) if r.groups.iter().any(|(k, n)| k == "changed" && n == "legacy::f()")),
        "{o:?}"
    );
}

/// review-220 MF2 (`zz_r220_class_i_pin_does_not_hide_a_mismatch`): a case pinned as
/// class I whose image has a plain mismatch fails: a pin states its shape, and any
/// rejection no longer satisfies any pin.
#[test]
fn class_i_pin_does_not_hide_a_mismatch() {
    let root = tree("pin", PRE, POST_WRONG);
    let (pre, post, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let pins = [pin(Class::I, "")];
    let r = std::panic::catch_unwind(|| {
        verify_cli::assert_verifies("t", &work, &image(&pre, &post, &[]), &pins, &String::new);
    });
    assert!(r.is_err(), "a class-I pin passed an image whose rejection is a plain mismatch");
    // The pin that names the finding takes it.
    let pins = [pin(Class::P1, "finding changed legacy::f()")];
    verify_cli::assert_verifies("t", &work, &image(&pre, &post, &[]), &pins, &String::new);
}

/// review-220 MF2 (`zz_r220_pin_does_not_hide_a_failed_run`): a pinned case whose run
/// failed (the post-image tree is missing) fails.
#[test]
fn pin_does_not_hide_a_failed_run() {
    let root = tree("pinfail", PRE, POST_WRONG);
    let (pre, missing, work) = (root.join("pre"), root.join("no-such-post"), root.join("work"));
    let o = verify_cli::verify_image(&work, &image(&pre, &missing, &[]));
    assert!(matches!(o, Outcome::Failed(_)), "{o:?}");
    for p in [pin(Class::P1, "finding changed legacy::f()"), pin(Class::I, "")] {
        let r = std::panic::catch_unwind(|| {
            verify_cli::assert_verifies(
                "t",
                &work,
                &image(&pre, &missing, &[]),
                std::slice::from_ref(&p),
                &String::new,
            );
        });
        assert!(r.is_err(), "a pinned case passed although its run failed: {p:?}");
    }
}

fn rejection(
    observers: &[(&str, u64)],
    groups: &[(&str, &str)],
    stale: &[(u64, u64)],
) -> Rejection {
    Rejection {
        declare: None,
        observers: observers.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect(),
        groups: groups.iter().map(|(k, n)| ((*k).to_owned(), (*n).to_owned())).collect(),
        stale: stale.to_vec(),
        pre_units: vec![
            ("f".to_owned(), "legacy::rf()".to_owned()),
            ("-".to_owned(), "legacy::g()".to_owned()),
            // Two units of one name (two keys): the keyless one counts.
            ("-".to_owned(), "legacy::ri()".to_owned()),
            ("i".to_owned(), "legacy::ri()".to_owned()),
        ],
        unnamed: Vec::new(),
        text: String::new(),
    }
}

/// review-220 MF2 and SF2: the shapes a pin states. Class I: every observer in mismatch
/// is indeterminate only, every group indeterminate, and a stale observer only by
/// `direct`, at most once per keyless unit the pin names. P1 and H: the named group,
/// every other indeterminate; the named `declare` line, and no other.
#[test]
fn pin_shapes() {
    let io = [("mismatch", 2), ("indeterminate_only", 2)];
    let ind = [("indeterminate", "legacy::rf()")];
    let i = pin(Class::I, "");
    assert_eq!(i.matches(&rejection(&io, &ind, &[])), Ok(()));
    // One observer whose findings are not all indeterminate.
    let mixed = [("mismatch", 2), ("indeterminate_only", 1)];
    assert!(i.matches(&rejection(&mixed, &ind, &[])).is_err());
    assert!(i.matches(&rejection(&io, &[("changed", "legacy::g()")], &[])).is_err());
    assert!(i.matches(&rejection(&[("not_parsed", 1)], &[], &[])).is_err());
    // Stale: only with the keyless unit named, by `direct`, at most once per name.
    assert!(i.matches(&rejection(&io, &ind, &[(1, 0)])).is_err());
    let is = pin(Class::I, "stale legacy::rf()");
    assert_eq!(is.matches(&rejection(&io, &ind, &[(1, 0), (1, 0)])), Ok(()));
    assert!(is.matches(&rejection(&io, &ind, &[(2, 0)])).is_err());
    assert!(is.matches(&rejection(&io, &ind, &[(0, 1)])).is_err());
    // A moved kept unit (`kept_via`): P1 and H only, by name, at most once per name.
    let kv = pin(Class::H, "kept_via legacy::g()");
    assert_eq!(kv.matches(&rejection(&[], &[], &[(0, 1)])), Ok(()));
    assert!(kv.matches(&rejection(&[], &[], &[(0, 2)])).is_err());
    assert!(kv.matches(&rejection(&[], &[], &[(1, 1)])).is_err());
    assert!(
        pin(Class::H, "kept_via legacy::nope()").matches(&rejection(&[], &[], &[(0, 1)])).is_err()
    );
    assert!(
        pin(Class::I, "kept_via legacy::g()").matches(&rejection(&io, &ind, &[(0, 1)])).is_err()
    );
    // A class I pin's stale unit is keyless; a P1 pin's need not be.
    assert!(pin(Class::I, "stale legacy::g()").matches(&rejection(&io, &ind, &[(1, 0)])).is_err());
    assert_eq!(
        pin(Class::P1, "stale legacy::g()").matches(&rejection(&[], &[], &[(1, 0)])),
        Ok(())
    );
    assert!(pin(Class::I, "stale legacy::h()").matches(&rejection(&io, &ind, &[(1, 0)])).is_err());
    // An indeterminate unit (flag `i`) is keyless too; either must be indeterminate in the
    // report, not merely keyless.
    let ri = [("indeterminate", "legacy::ri()")];
    let si = pin(Class::I, "stale legacy::ri()");
    assert_eq!(si.matches(&rejection(&io, &ri, &[(1, 0)])), Ok(()));
    assert!(si.matches(&rejection(&io, &ind, &[(1, 0)])).is_err());
    let derived = [("derived_indeterminate", "legacy::rf()")];
    assert!(is.matches(&rejection(&io, &derived, &[(1, 0)])).is_err());
    // P1: the named group, every other indeterminate.
    let mm = [("mismatch", 1)];
    let p = pin(Class::P1, "finding changed legacy::L");
    assert_eq!(p.matches(&rejection(&mm, &[("changed", "legacy::L")], &[])), Ok(()));
    assert_eq!(
        p.matches(&rejection(&mm, &[("changed", "legacy::L"), ("indeterminate", "x")], &[])),
        Ok(())
    );
    assert!(p.matches(&rejection(&mm, &[("changed", "legacy::g()")], &[])).is_err());
    assert!(
        p.matches(&rejection(&mm, &[("changed", "legacy::L"), ("added", "acme::g()")], &[]))
            .is_err()
    );
    assert!(pin(Class::P1, "").matches(&rejection(&mm, &[], &[])).is_err());
    // H with a `declare` line: that refusal and no other.
    let h = pin(Class::H, "declare kept [variable] x");
    let refused = |l: &str| Rejection { declare: Some(l.to_owned()), ..Rejection::default() };
    assert_eq!(h.matches(&refused("kept [variable] x")), Ok(()));
    assert!(h.matches(&refused("kept [function] legacy::g()")).is_err());
    assert!(h.matches(&rejection(&mm, &[("changed", "legacy::L")], &[])).is_err());
    assert!(p.matches(&refused("kept [variable] x")).is_err());
    // An unnamed stay target: named by the pin, no more and no fewer, whatever else.
    let un = |t: &[&str], groups: &[(&str, &str)]| Rejection {
        unnamed: t.iter().map(|&t| t.to_owned()).collect(),
        ..rejection(&mm, groups, &[])
    };
    let hu = pin(Class::H, "unnamed legacy::aa");
    assert_eq!(hu.matches(&un(&["legacy::aa"], &[])), Ok(()));
    assert!(hu.matches(&un(&["legacy::aa", "legacy::bb"], &[])).is_err());
    assert!(hu.matches(&un(&[], &[])).is_err());
    assert!(hu.matches(&un(&["legacy::aa"], &[("changed", "legacy::g()")])).is_err());
    assert!(p.matches(&un(&["legacy::aa"], &[("changed", "legacy::L")])).is_err());
    assert_eq!(
        pin(Class::P1, "finding changed legacy::L | unnamed legacy::aa")
            .matches(&un(&["legacy::aa"], &[("changed", "legacy::L")])),
        Ok(())
    );
    assert_eq!(
        Pin::parse_expect(
            "finding changed a b | declare kept x | stale legacy::rf() | unnamed legacy::aa"
        ),
        Ok(vec![
            Expect::Finding("changed".into(), "a b".into()),
            Expect::Declare("kept x".into()),
            Expect::Stale("legacy::rf()".into()),
            Expect::Unnamed("legacy::aa".into()),
        ])
    );
}

/// review-220 SF1: no executable, or one older than the sources, is an error, not a
/// skip.
#[test]
fn missing_or_stale_executable_fails() {
    let dir = common::work_root().join("verify-hook").join("bin");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let missing = dir.join("no-such-slip");
    let e = verify_cli::locate_bin(Some(missing.clone().into_os_string())).unwrap_err();
    assert!(e.contains("no slip executable"), "{e}");
    let old = dir.join("slip");
    std::fs::write(&old, b"").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
    let e = verify_cli::locate_bin(Some(old.into_os_string())).unwrap_err();
    assert!(e.contains("is older than"), "{e}");
    // The executable this target runs is there and fresh.
    verify_cli::slip_bin();
    let _ = std::fs::remove_dir_all(&dir);
}

/// review-220 SF4: the `kept` lines come from the policy's `stay` lines too, not from
/// the planner's stay set alone. A stayer the policy names that the post-image moved,
/// with no key from the planner, is stale (`slip declare` resolves the line in the
/// pre-images, WP-220 ruling 6), not accepted.
#[test]
fn policy_stay_is_kept_when_the_plan_drops_it() {
    let pre = "namespace legacy { inline int s() { return 0; } inline int m() { return 1; } }\n\
               int u() { return legacy::s() + legacy::m(); }\n";
    let post = "namespace acme { inline int s() { return 0; } inline int m() { return 1; } }\n\
                int u() { return acme::s() + acme::m(); }\n";
    let root = tree("stay", pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    // Without the policy's line, verify's comparison alone accepts the moved stayer.
    assert_eq!(verify_cli::verify_image(&work, &image(&p, &q, &[])), Outcome::Verified);
    let o = verify_cli::verify_image(&work, &image(&p, &q, &["legacy::s"]));
    let Outcome::Rejected(r) = &o else { panic!("the moved stayer is accepted: {o:?}") };
    assert_eq!(r.declare, None, "{o:?}");
    assert!(r.stale.iter().any(|&(_, kept_via)| kept_via > 0), "{o:?}");
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap();
    assert!(declared.contains("kept [function] legacy::s()"), "{declared}");
    // A stay target no unit is named by is not written, and is a rejection of its own,
    // with the rest of the image verified: never dropped.
    let o = verify_cli::verify_image(&work, &image(&p, &q, &["legacy::nothing"]));
    let Outcome::Rejected(r) = &o else { panic!("an unnamed stay target is accepted: {o:?}") };
    assert_eq!((r.declare.as_deref(), &r.unnamed[..]), (None, &["legacy::nothing".to_owned()][..]));
    assert!(r.groups.is_empty() && r.stale.is_empty(), "{o:?}");
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap();
    assert!(!declared.contains("nothing"), "{declared}");
    // Only a pin that names the target takes it, and such a pin needs it there.
    assert!(pin(Class::H, "").matches(r).is_err());
    pin(Class::H, "unnamed legacy::nothing").matches(r).unwrap();
    // A stay target naming a unit a key already names writes no second line.
    let o = verify_cli::verify_image(&work, &image(&p, &q, &["legacy::s", "legacy::s"]));
    assert!(matches!(&o, Outcome::Rejected(r) if r.declare.is_none()), "{o:?}");
    let _ = std::fs::remove_dir_all(&root);
}
