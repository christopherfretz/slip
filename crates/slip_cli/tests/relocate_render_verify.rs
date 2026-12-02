//! The cases of `slip_refactor`'s `relocate_render.rs`, with `slip verify` run on every
//! converged image (`docs/wp/WP-220.md`, part 2). A plan the fold converges on that
//! verify does not accept fails its case, unless `relocate_render.p1` pins it with the
//! signature of its rejection: class `I` (verify cannot decide), `P1` (verify rejects
//! the prediction), `H` (the harness or tooling) or `K` (a right image rejected through
//! a Kiln defect). The gate runs this target and not `slip_refactor`'s
//! `relocate_render` (`xtask/src/ci.rs`, `NOT_IN_GATE`): every case is here.
//!
//! The target lives in `slip_cli` (WP-220 fix round 2, design 220r §6) so that the
//! `slip` it runs is `CARGO_BIN_EXE_slip`: Cargo builds it for this package's
//! integration tests under its own fingerprints, so a stale executable cannot be run.
//!
//! Below the cases, the tests of the hook itself (`common/verify_cli.rs`): the findings
//! of review-220 (MF2, SF1, SF4) and of its re-checks (MF1, MF2, m9, Q4) as permanent
//! tests.

#[path = "../../slip_refactor/tests/relocate_render.rs"]
mod cases;

use std::path::{Path, PathBuf};

use cases::common::{self, verify_cli};
use slip_model::json;
use verify_cli::{Class, Image, Outcome, Pin, Rejection};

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

/// Writes `files` under `<work root>/verify-hook/<name>/{pre,post}`.
fn trees(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)]) -> PathBuf {
    let root = common::work_root().join("verify-hook").join(name);
    let _ = std::fs::remove_dir_all(&root);
    for (side, files) in [("pre", pre), ("post", post)] {
        for (rel, text) in files {
            let p = root.join(side).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }
    root
}

/// Verifies the trees of [`trees`] under `declared`.
fn verify(root: &Path, obs: &[(&str, &[&str])], declared: &str) -> Outcome {
    let img = Image {
        pre: &root.join("pre"),
        post: &root.join("post"),
        observers: obs,
        declared,
        kept_keys: &[],
        stays: &[],
        std: "c++20",
    };
    verify_cli::verify_image(&root.join("work"), &img)
}

fn rejected(o: Outcome) -> Rejection {
    match o {
        Outcome::Rejected(r) => r,
        o => panic!("not a rejection: {o:?}"),
    }
}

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

fn pin(class: Class, lines: &str) -> Pin {
    Pin {
        tag: "t".to_owned(),
        class,
        why: "a pin of the test",
        lines: Pin::parse_expect(lines).unwrap(),
    }
}

/// Whether `SLIP_P1_LIST=1` (a survey, never the gate): `assert_verifies` then prints
/// instead of panicking, so the tests that assert its panic do not apply (re-check c N1).
fn list_mode() -> bool {
    std::env::var_os("SLIP_P1_LIST").is_some_and(|v| v == "1")
}

/// A rejection of these signature lines.
fn sig(lines: &[&str]) -> Rejection {
    let mut lines: Vec<String> = lines.iter().map(|&l| l.to_owned()).collect();
    lines.sort();
    Rejection { lines, text: String::new() }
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
        matches!(&o, Outcome::Rejected(r) if r.lines.iter().any(|l| l == "finding changed 1 legacy::f()")),
        "{o:?}"
    );
}

/// The signature of [`POST_WRONG`].
const WRONG: &str = "verdict not_verified | observers mismatch=1 | finding changed 1 legacy::f()";

/// review-220 MF2 (`zz_r220_class_i_pin_does_not_hide_a_mismatch`): a case pinned as
/// class I whose image has a plain mismatch fails: a pin states its signature, and any
/// rejection no longer satisfies any pin.
#[test]
fn class_i_pin_does_not_hide_a_mismatch() {
    if list_mode() {
        return;
    }
    let root = tree("pin", PRE, POST_WRONG);
    let (pre, post, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let pins = [pin(Class::I, "")];
    let r = std::panic::catch_unwind(|| {
        verify_cli::assert_verifies("t", &work, &image(&pre, &post, &[]), &pins, &String::new);
    });
    assert!(r.is_err(), "a class-I pin passed an image whose rejection is a plain mismatch");
    // The pin of the exact signature takes it.
    let pins = [pin(Class::P1, WRONG)];
    verify_cli::assert_verifies("t", &work, &image(&pre, &post, &[]), &pins, &String::new);
}

/// review-220 MF2 (`zz_r220_pin_does_not_hide_a_failed_run`): a pinned case whose run
/// failed (the post-image tree is missing) fails.
#[test]
fn pin_does_not_hide_a_failed_run() {
    if list_mode() {
        return;
    }
    let root = tree("pinfail", PRE, POST_WRONG);
    let (pre, missing, work) = (root.join("pre"), root.join("no-such-post"), root.join("work"));
    let o = verify_cli::verify_image(&work, &image(&pre, &missing, &[]));
    assert!(matches!(o, Outcome::Failed(_)), "{o:?}");
    for p in [pin(Class::P1, WRONG), pin(Class::I, "")] {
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

/// Re-check b MF1, MF2 and m9 (fix round 2, design-220r §4): a pin matches iff the
/// signatures are equal as sorted line sets, its class fits its lines (class I: only
/// `verdict`, `observers`, indeterminate findings and keyless `stale … left -` lines;
/// P1, H, K: at least one other line), and no observer is in a state that is not a
/// comparison's.
#[test]
fn pin_shapes() {
    let io = "verdict not_verified | observers mismatch=1 indeterminate_only=1";
    let ind = "finding indeterminate 1 legacy::rf()";
    let keyless = "stale 0 m.cpp left - legacy::rf()";
    let i = pin(Class::I, &format!("{io} | {ind} | {keyless}"));
    let base = [
        "verdict not_verified",
        "observers mismatch=1 indeterminate_only=1",
        "finding indeterminate 1 legacy::rf()",
        "stale 0 m.cpp left - legacy::rf()",
    ];
    assert_eq!(i.check_class(), Ok(()));
    assert_eq!(i.matches(&sig(&base)), Ok(()));
    // Equal sets only: a line more, a line fewer, or a line twice is another rejection.
    for extra in [
        "finding indeterminate 1 legacy::other()",
        "stale 0 m.cpp left - legacy::rf()",
        "stale 0 m.cpp left 0123456789abcdef legacy::g()",
        "ownership split legacy::hook(int)",
    ] {
        let mut more = base.to_vec();
        more.push(extra);
        let e = i.matches(&sig(&more)).unwrap_err();
        assert!(e.contains(extra), "{extra}: {e}");
    }
    let e = i.matches(&sig(&base[..3])).unwrap_err();
    assert!(e.contains(base[3]), "{e}");
    // m9: a class I pin holding a definite line is refused, whatever it is matched with.
    for definite in [
        "finding changed 1 legacy::g()",
        "finding derived_changed 1 legacy::g()",
        "stale 0 m.cpp left 0123456789abcdef legacy::g()",
        "stale 0 m.cpp moved 0123456789abcdef acme::g()",
        "kept unheld 0123456789abcdef -",
        "kept unfit 0123456789abcdef legacy::S::m()",
        "ownership split legacy::hook(int)",
        "ownership unkeyable function legacy::hook(int)",
        "ownership pending u0.cpp key",
        "declare refused kept @0123456789abcdef",
        "unbound no_unit legacy::aa",
        "names_changed legacy::n",
        "unmarked_invalid observers=1 declarations=1",
    ] {
        let p = pin(Class::I, &format!("{io} | {definite}"));
        let e = p.check_class().unwrap_err();
        assert!(e.contains(definite), "{definite}: {e}");
        let mut lines = base[..2].to_vec();
        lines.push(definite);
        assert!(p.matches(&sig(&lines)).is_err(), "{definite}");
        // The same lines pinned P1, H or K match.
        for class in [Class::P1, Class::H, Class::K] {
            let p = pin(class, &format!("{io} | {definite}"));
            assert_eq!(p.matches(&sig(&lines)), Ok(()), "{definite}");
        }
    }
    // A P1, H or K pin names a definite line.
    for class in [Class::P1, Class::H, Class::K] {
        let p = pin(class, &format!("{io} | {ind} | {keyless}"));
        assert!(p.check_class().is_err(), "{class:?}");
        assert!(p.matches(&sig(&base)).is_err(), "{class:?}");
    }
    // An observer that was not compared satisfies no pin, even one stating it.
    for state in ["not_parsed", "unverifiable", "never_parsed", "failed"] {
        let lines = [&format!("observers {state}=1") as &str, "finding changed 1 legacy::g()"];
        let p = pin(Class::P1, &lines.join(" | "));
        assert!(p.matches(&sig(&lines)).is_err(), "{state}");
    }
    // The lines of a pin are read sorted; a word no signature has is refused.
    assert_eq!(
        Pin::parse_expect("verdict incomplete | finding changed 1 a b | declare refused kept x"),
        Ok(vec![
            "declare refused kept x".to_owned(),
            "finding changed 1 a b".to_owned(),
            "verdict incomplete".to_owned(),
        ])
    );
    assert!(Pin::parse_expect("stale? legacy::rf()").is_err());
    assert!(Pin::parse_expect("kept_via legacy::g()").is_err());
}

/// The template of re-check b's Q2 shape: `rf` (a requires-clause holding a lambda, no
/// key) stays in `legacy`; `g` moves.
const RF: &str = "template <class T> requires ([] { return true; }()) int rf(T) { return 3; }\n";

/// Re-check b Q2: the right image (`g` moves, `rf` stays, keyless), or the wrong one
/// (`g`, keyed, is left in `legacy` too).
fn kl(name: &str, g_moves: bool) -> Rejection {
    let x = format!("namespace legacy {{\n{RF}inline int g() {{ return 1; }}\n}}\n");
    let m =
        "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && legacy::g() == 1 ? 0 : 1; }\n";
    let (xp, mp) = if g_moves {
        (
            format!(
                "namespace legacy {{\n{RF}}}\nnamespace acme {{\ninline int g() {{ return 1; }}\n}}\n"
            ),
            "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && acme::g() == 1 ? 0 : 1; }\n"
                .to_owned(),
        )
    } else {
        (x.clone(), m.to_owned())
    };
    let root = trees(name, &[("x.h", &x), ("m.cpp", m)], &[("x.h", &xp), ("m.cpp", &mp)]);
    rejected(verify(&root, &[("m.cpp", &[])], "relocate legacy => :: acme\n"))
}

/// The class I pin of the right image of [`kl`] (as `fr10_kl_alone`'s).
const KL_PIN: &str = "verdict not_verified | observers mismatch=1 indeterminate_only=1 | \
                      finding derived_indeterminate 1 legacy::rf<int>(int) | \
                      finding derived_indeterminate 1 legacy::rf<int>(int)::<definition> | \
                      finding indeterminate 1 main() | \
                      finding indeterminate 1 template <class> requires (...()) int legacy::rf(type-parameter-0-0) | \
                      stale 0 m.cpp left - legacy::rf";

/// Re-check b Q2 (`zz_r220b_q2_i_pin_takes_its_image`): the class I pin takes the right
/// image it was written for.
#[test]
fn pin_takes_its_image() {
    let r = kl("q2ir", true);
    let p = pin(Class::I, KL_PIN);
    assert_eq!(p.check_class(), Ok(()));
    assert_eq!(p.matches(&r), Ok(()), "{}", r.text);
}

/// Re-check b MF1 (`zz_r220b_q2_i_pin_hides_a_keyed_unit_left_behind`): the wrong image
/// also leaves the keyed `legacy::g()` in `legacy`. Its signature has the line `stale …
/// left <key> legacy::g()`, which the pin does not hold: no count's slack hides it.
#[test]
fn pin_does_not_hide_a_keyed_unit_left_behind() {
    let r = kl("q2iw", false);
    let e = pin(Class::I, KL_PIN).matches(&r).unwrap_err();
    let left = r
        .lines
        .iter()
        .find(|l| l.starts_with("stale 0 m.cpp left ") && l.ends_with(" legacy::g()"))
        .unwrap_or_else(|| panic!("no keyed `left legacy::g()` line: {}", r.text));
    assert!(!left.contains(" left - "), "{left}");
    assert!(e.contains(left.as_str()), "{e}");
}

/// Re-check b MF2 (`zz_r220b_q2_pin_hides_an_ownership_conflict`): an ownership split
/// (WP-150: `legacy::hook(int)` declared in a read-only header, defined in an owned
/// file the rule moves) is a line of the signature, which no pin that does not state it
/// takes: neither a class I pin (no definite line) nor a pin of the rest.
#[test]
fn pin_does_not_hide_an_ownership_conflict() {
    let d = "namespace legacy { int hook(int); }\n";
    let u0 = "#include \"dep/d.h\"\nint r = legacy::hook(1);\n";
    let root = trees(
        "q2own",
        &[
            ("dep/d.h", d),
            ("u1.cpp", "namespace legacy { int hook(int x) { return x; } }\n"),
            ("u0.cpp", u0),
        ],
        &[
            ("dep/d.h", d),
            ("u1.cpp", "namespace acme { int hook(int x) { return x; } }\n"),
            ("u0.cpp", u0),
        ],
    );
    let r = rejected(verify(
        &root,
        &[("u0.cpp", &[]), ("u1.cpp", &[])],
        "relocate legacy => :: acme\n",
    ));
    let own = r
        .lines
        .iter()
        .find(|l| l.starts_with("ownership "))
        .unwrap_or_else(|| panic!("no ownership line: {}", r.text));
    let e = pin(Class::I, "").matches(&r).unwrap_err();
    assert!(e.contains(own.as_str()), "{e}");
    let rest: Vec<&str> =
        r.lines.iter().filter(|l| !l.starts_with("ownership ")).map(String::as_str).collect();
    let e = pin(Class::P1, &format!("{} | unbound no_unit x", rest.join(" | ")))
        .matches(&r)
        .unwrap_err();
    assert!(e.contains(own.as_str()), "{e}");
    assert_eq!(pin(Class::P1, &r.lines.join(" | ")).matches(&r), Ok(()));
}

/// A report of these members (`spec/verify.md` §7.1), every other one as a run that is
/// not verified writes it.
fn report(extra_top: &str, findings: &str, agreement: &str) -> json::Value {
    let text = format!(
        r#"{{"report":"slip.verify.v1","plan":"01","round":1,"declared":"02","rules":"03","image":[],"limit":64,"locate":16,"verdict":"not_verified","observers":{{"plan":1,"selected":1,"verified":0,"mismatch":1,"indeterminate_only":0}},"findings":{findings},"not_verified":[],"exemptions":[],"agreement":{agreement}{extra_top},"run":"/s/r"}}"#
    );
    json::parse(text.as_bytes()).unwrap()
}

const FINDINGS: &str = r#"{"total":1,"listed":1,"groups":[{"kind":"changed","key":"aa","name":"legacy::f()","observers":1,"first":"/r/a.cpp","file":"/r/a.cpp","pre":null,"post":null,"where":null}]}"#;
const AGREEMENT: &str = r#"{"rules":1,"stale":[{"rule":0,"observer":"0b","main":"/r/a.cpp","direct":1,"kept_via":0,"entities":[{"how":"direct","key":"0123456789abcdef0123","keyed":true,"name":"legacy::g()"}],"entities_more":0}],"unused":[]}"#;

/// Re-check b MF2's class (design-220r §4, "consumed, not sampled"; "exact or
/// nothing"): the signature reads every member of the report. A member it does not
/// read, at the top or inside `agreement`, a stale entry or a finding group, makes the
/// outcome `Failed`, never a match; so does a list with a remainder (findings not all
/// listed, a stale pair's `entities_more`, a stale pair listing fewer entities than its
/// counts).
#[test]
fn signature_refuses_an_unknown_report_member() {
    let ok = verify_cli::signature(&report("", FINDINGS, AGREEMENT), "/r").unwrap();
    assert_eq!(
        ok,
        [
            "finding changed 1 legacy::f()",
            "observers mismatch=1",
            "stale 0 a.cpp left 0123456789abcdef legacy::g()",
            "verdict not_verified",
        ]
    );
    let refused = |r: json::Value, why: &str| {
        let e = verify_cli::signature(&r, "/r").unwrap_err();
        assert!(e.contains(why), "{why}: {e}");
    };
    refused(report(r#","zz_new":{"n":1}"#, FINDINGS, AGREEMENT), "does not read: zz_new");
    refused(
        report("", FINDINGS, &AGREEMENT.replace(r#""unused":[]"#, r#""unused":[],"zz_new":[]"#)),
        "does not read: agreement.zz_new",
    );
    refused(
        report(
            "",
            FINDINGS,
            &AGREEMENT.replace(r#""entities_more":0"#, r#""entities_more":0,"zz":1"#),
        ),
        "does not read: agreement.stale[].zz",
    );
    refused(
        report("", &FINDINGS.replace(r#""where":null"#, r#""where":null,"zz":1"#), AGREEMENT),
        "does not read: findings.groups[].zz",
    );
    refused(report("", &FINDINGS.replace(r#""total":1"#, r#""total":2"#), AGREEMENT), "not exact");
    refused(
        report("", FINDINGS, &AGREEMENT.replace(r#""entities_more":0"#, r#""entities_more":1"#)),
        "not exact",
    );
    refused(
        report("", FINDINGS, &AGREEMENT.replace(r#""direct":1"#, r#""direct":2"#)),
        "lists 1 entities of 2",
    );
}

/// Re-check b Q4 (`zz_r220b_q4_c1v_friend_spec_right_image_verifies`), the right image
/// of `c1v_friend_spec_stay_a` (`A`, `MB` stay; `fs`, `Other` move). clang 19 and gcc:
/// `struct MB` in `friend int ::acme::fs<>(struct MB *);` inside `legacy::A` is
/// `legacy::MB`. Kiln declares a class `acme::MB` there, so verify finds the kept
/// `legacy::MB` moved: a false rejection from a Kiln defect (class K).
#[test]
#[ignore = "Kiln: WP-3868 (a friend's elaborated type declared in the wrong scope)"]
fn c1v_friend_spec_right_image_verifies() {
    let pre_h = "namespace legacy {\ntemplate <class T> int fs(T *) { return 1; }\n\
                 struct A { friend struct MB; friend int fs<>(struct MB *); };\n\
                 struct MB { int v = 5; };\nstruct Other {};\n}\n";
    let pre_c = "#include \"h.h\"\nlegacy::A ga;\nlegacy::Other go;\nlegacy::MB gm;\nint r = legacy::fs(&gm);\n";
    let post_h = "namespace acme {\ntemplate <class T> int fs(T *) { return 1; }\n}\n\
                  namespace legacy {\nstruct A { friend struct MB; friend int ::acme::fs<>(struct MB *); };\n\
                  struct MB { int v = 5; };\n}\nnamespace acme {\nstruct Other {};\n}\n";
    let post_c = "#include \"h.h\"\nlegacy::A ga;\nacme::Other go;\nlegacy::MB gm;\nint r = acme::fs(&gm);\n";
    let root =
        trees("q4", &[("h.h", pre_h), ("c.cpp", pre_c)], &[("h.h", post_h), ("c.cpp", post_c)]);
    let o = verify(
        &root,
        &[("c.cpp", &[])],
        "relocate legacy => :: acme\nkept [class] legacy::A\nkept [class] legacy::MB\n",
    );
    assert_eq!(o, Outcome::Verified);
}

/// review-220 SF4: the stayer lines come from the policy's `stay` lines too, not from
/// the planner's stay set alone. A stayer the policy names that the post-image moved,
/// with no key from the planner, is stale (`slip declare` binds `stayer @<key>` in the
/// pre-images, WP-220 fix rounds 2 and 4), not accepted.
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
    let r = rejected(verify_cli::verify_image(&work, &image(&p, &q, &["legacy::s"])));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap();
    let kept: Vec<&str> = declared.lines().filter_map(|l| l.strip_prefix("stayer @")).collect();
    assert_eq!(kept.len(), 1, "{declared}");
    let key = kept[0];
    assert_eq!(key.len(), 16, "{declared}");
    assert!(r.lines.contains(&format!("stale 0 a.cpp moved {key} acme::s()")), "{}", r.text);
    assert!(r.lines.contains(&format!("kept unheld {key} acme::s()")), "{}", r.text);
    // A stay target no pre-image unit is named by is not written, and is a rejection of
    // its own, with the rest of the image verified: never dropped.
    let r = rejected(verify_cli::verify_image(&work, &image(&p, &q, &["legacy::nothing"])));
    assert_eq!(r.lines, ["observers verified=1", "unbound no_unit legacy::nothing"], "{}", r.text);
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap();
    assert!(!declared.contains("stayer"), "{declared}");
    // Only a pin that names the target takes it.
    assert!(pin(Class::H, "observers verified=1").matches(&r).is_err());
    pin(Class::H, "observers verified=1 | unbound no_unit legacy::nothing").matches(&r).unwrap();
    // A stay target naming a unit a line already names writes no second line.
    let r = rejected(verify_cli::verify_image(&work, &image(&p, &q, &["legacy::s", "legacy::s"])));
    assert!(!r.lines.iter().any(|l| l.starts_with("declare ")), "{}", r.text);
    // A stay target of a post-image unit only (`acme::s`): the pre-image has none; the
    // harness does not read the post-image's units (design-220r §5).
    let r = rejected(verify_cli::verify_image(&work, &image(&p, &q, &["acme::s"])));
    assert!(r.lines.contains(&"unbound no_unit acme::s".to_owned()), "{}", r.text);
    let _ = std::fs::remove_dir_all(&root);
}

// ----- WP-220 fix round 3 -----------------------------------------------------------------

/// Verifies `pre` → `post` (one file `a.cpp`) under `legacy => acme` with the policy
/// `stay` targets `stays`; the outcome and the declared text the harness wrote.
fn stay_image(name: &str, pre: &str, post: &str, stays: &[&str]) -> (Outcome, String) {
    let root = tree(name, pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &image(&p, &q, stays))
        .unwrap_or_else(|e| Outcome::Failed(format!("the run failed: {e}")));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&root);
    (o, declared)
}

/// Whether `r` has a `stale <rule> <observer> moved <key16> <name>` line naming `name`
/// (verify names the entity it finds moved by its post-image name, `spec/verify.md` §9.2).
fn moved(r: &Rejection, name: &str) -> bool {
    r.lines.iter().any(|l| {
        l.starts_with("stale ")
            && l.split_once(" moved ")
                .and_then(|(_, t)| t.split_once(' '))
                .is_some_and(|(_, n)| n == name)
    })
}

/// Re-check c MF1 (`zz_review220c_stay_target_partly_bound`): `stay legacy::f` binds
/// `legacy::f(int)` by its display name and not the template `legacy::f(T *)`
/// (`template <class> int legacy::f(type-parameter-0-0)`). The image moves the template
/// to `acme`; clang 19: a dependency's `legacy::f(&i)` no longer compiles ("cannot
/// initialize a parameter of type 'int' with an rvalue of type 'int *'"). Since fix
/// round 4 (design 220r2 §5) a target with no parameter list claims every unit of the
/// `Key` name of a unit it binds, whatever its parent (ledger row 83), each as a
/// `stayer` line: the template is claimed and verify finds it moved.
#[test]
fn policy_stay_target_bound_in_part_is_rejected() {
    let pre = "namespace legacy { int f(int) { return 0; } template <class T> int f(T *) { return 1; }\n\
               int m() { return 2; } }\n\
               int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } }\n\
                namespace acme { template <class T> int f(T *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; return legacy::f(1) + acme::f(&i) + acme::m(); }\n";
    let (o, declared) = stay_image("mf1-partial", pre, post, &["legacy::f"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::f"), "{}\n{declared}", r.text);
    assert!(!r.lines.iter().any(|l| l.starts_with("unbound")), "{}\n{declared}", r.text);
    // `f(int)`, the template and its implicit specialisation `f<int>` (Key name `f`).
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 3, "{declared}");
    // The image that keeps the whole set is a right image, and is accepted: every claim
    // is held (fix round 3 over-rejected it as `partial`).
    let whole = "namespace legacy { int f(int) { return 0; } template <class T> int f(T *) { return 1; } }\n\
                 namespace acme { int m() { return 2; } }\n\
                 int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + acme::m(); }\n";
    let (o, declared) = stay_image("mf1-partial-whole", pre, whole, &["legacy::f"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // A target with a parameter list claims what it names only: the template has no
    // line, and left in `legacy` with nothing to keep it, it is stale, not accepted.
    let (o, declared) = stay_image("mf1-partial-exact", pre, whole, &["legacy::f(int)"]);
    let r = rejected(o);
    assert!(!r.lines.iter().any(|l| l.starts_with("unbound")), "{}\n{declared}", r.text);
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 1, "{declared}");
}

/// Fix round 3's variants of MF1's class, each checked with clang 19, under fix round
/// 4's binder (ledger row 83): a moved claim is named `moved`; a right image verifies.
#[test]
fn policy_stay_partial_variants() {
    // A class and a function template of the class's name (`struct T`, `int T(int)`,
    // `template <class X> int T(X *)`): `stay legacy::T` claims all three, the template
    // moves.
    let pre = "namespace legacy { struct T { int v; }; int T(int) { return 0; }\n\
               template <class X> int T(X *) { return 1; } int m() { return 2; } }\n\
               int u() { int i = 0; struct legacy::T t{3}; return legacy::T(1) + legacy::T(&i) + t.v + legacy::m(); }\n";
    let post = "namespace legacy { struct T { int v; }; int T(int) { return 0; } }\n\
                namespace acme { template <class X> int T(X *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; struct legacy::T t{3}; return legacy::T(1) + acme::T(&i) + t.v + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-class-fn", pre, post, &["legacy::T"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::T"), "{}\n{declared}", r.text);
    // The class and the function alone, both staying.
    let pre = "namespace legacy { struct T { int v; }; int T(int) { return 0; } int m() { return 2; } }\n\
               int u() { struct legacy::T t{3}; return legacy::T(1) + t.v + legacy::m(); }\n";
    let post = "namespace legacy { struct T { int v; }; int T(int) { return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { struct legacy::T t{3}; return legacy::T(1) + t.v + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-class-fn-right", pre, post, &["legacy::T"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // An operator's overload set with a template: the template moves.
    let pre = "namespace legacy { struct A {}; int operator+(A, int) { return 0; }\n\
               template <class X> int operator+(A, X *) { return 1; } int m() { return 2; } }\n\
               int u() { int i = 0; legacy::A a; return (a + 1) + (a + &i) + legacy::m(); }\n";
    let post = "namespace legacy { struct A {}; int operator+(A, int) { return 0; } }\n\
                namespace acme { template <class X> int operator+(legacy::A, X *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; legacy::A a; return (a + 1) + acme::operator+(a, &i) + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-operator", pre, post, &["legacy::operator+", "legacy::A"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::operator+"), "{}\n{declared}", r.text);
    // Two plain overloads of an operator, both staying.
    let pre = "namespace legacy { struct A {}; int operator+(A, int) { return 0; }\n\
               int operator+(A, double) { return 1; } int m() { return 2; } }\n\
               int u() { legacy::A a; return (a + 1) + (a + 1.5) + legacy::m(); }\n";
    let post = "namespace legacy { struct A {}; int operator+(A, int) { return 0; }\n\
                int operator+(A, double) { return 1; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { legacy::A a; return (a + 1) + (a + 1.5) + acme::m(); }\n";
    let (o, declared) =
        stay_image("fr3-operator-right", pre, post, &["legacy::operator+", "legacy::A"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // A block-scope `extern int f(double);` in `legacy::g`: Kiln keys it under `legacy`
    // (its target scope), name `f`. `stay legacy::f` claims it; the image moves nothing
    // of it: a right image, accepted (fix round 3 over-rejected it as `partial`).
    let pre = "namespace legacy { int f(int) { return 0; } inline int g() { extern int f(double); return 0; }\n\
               int m() { return 2; } }\n\
               int u() { return legacy::f(1) + legacy::g() + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } inline int g() { extern int f(double); return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { return legacy::f(1) + legacy::g() + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-block-extern", pre, post, &["legacy::f", "legacy::g"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
}

/// Fix round 3, MF1's variant in another scope: `stay legacy::f` with a member
/// `f(double)` of the inline namespace `legacy::v1` ([namespace.def]/7: the qualified
/// name `legacy::f` designates it too). The image moves it to `acme`; clang 19: a
/// dependency's `legacy::f(1.5)` then calls `f(int)`. The binder claims every unit of
/// the `Key` name `f` whatever its parent (ledger row 83; coarse on purpose, no lookup):
/// `legacy::v1::f(double)` is claimed, and verify finds it moved. Binding the target to
/// what it designates is KQ2 (Kiln WP-3872) / design 224r.
#[test]
fn policy_stay_inline_namespace_member_moved_is_rejected() {
    let pre = "namespace legacy { int f(int) { return 0; } inline namespace v1 { int f(double) { return 1; } }\n\
               int m() { return 2; } }\n\
               int u() { return legacy::f(1) + legacy::f(1.5) + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } }\n\
                namespace acme { inline namespace v1 { int f(double) { return 1; } } int m() { return 2; } }\n\
                int u() { return legacy::f(1) + acme::f(1.5) + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-inline-ns", pre, post, &["legacy::f"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::f(double)"), "{}\n{declared}", r.text);
}

/// WP-220 fix round 4 (design 220r2 §3, "claim, not refusal"): a unit of the target's
/// name in a namespace no rule touches (`other::f`) is claimed too, and it stays: held,
/// and the right image is accepted (fix round 3 rejected it as `partial`).
#[test]
fn policy_stay_unrelated_same_name_staying_verifies() {
    let pre = "namespace other { int f(char) { return 3; } }\n\
               namespace legacy { int f(int) { return 0; } int m() { return 2; } }\n\
               int u() { return legacy::f(1) + other::f('c') + legacy::m(); }\n";
    let post = "namespace other { int f(char) { return 3; } }\n\
                namespace legacy { int f(int) { return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { return legacy::f(1) + other::f('c') + acme::m(); }\n";
    let (o, declared) = stay_image("fr4-other-ns", pre, post, &["legacy::f"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 2, "{declared}");
}

/// WP-220 fix round 4 (design 220r2 §3, kept-key relief): the policy binds `f(int)` by
/// its parameter list, the planner keeps the template `f(T *)` by its key; the right
/// image keeps both: each has a line, each is held, the image is accepted.
#[test]
fn policy_stay_other_overload_kept_by_planner_verifies() {
    let pre = "namespace legacy {\nint f(int) { return 0; }\ntemplate <class T> int f(T *) { return 1; }\n\
               int m() { return 2; }\n}\n\
               int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + legacy::m(); }\n";
    let kept = cases::planner_kept(
        "fr4_kept_relief",
        &[("a.cpp", pre)],
        &[("a.cpp", &[])],
        "stay legacy::f\n",
    );
    assert_eq!(kept.len(), 2, "the planner keeps both: {kept:?}");
    let post = "namespace legacy {\nint f(int) { return 0; }\ntemplate <class T> int f(T *) { return 1; }\n}\n\
                namespace acme {\nint m() { return 2; }\n}\n\
                int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + acme::m(); }\n";
    let root = tree("fr4-kept-relief", pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let stays = ["legacy::f(int)"];
    let img = Image { kept_keys: &kept, ..image(&p, &q, &stays) };
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &img)
        .unwrap_or_else(Outcome::Failed);
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    assert_eq!(o, Outcome::Verified, "{declared}");
    // The target's line names a unit a planner line already names: not written twice.
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 2, "{declared}");
    let _ = std::fs::remove_dir_all(&root);
}

/// WP-220 fix round 4 (design 220r2 §3, owner relief; step 0 (c)): `stay legacy::TM`
/// over an instantiated class template claims `TM` and the implicit specialisation
/// `legacy::TM<int>` (Key name `TM`, parent `TM`'s unit); the specialisation's cover is
/// `TM`. The right image (TM stays, `m` moves) is accepted (fix round 3: `partial`).
#[test]
fn policy_stay_instantiated_template_verifies() {
    let pre = "namespace legacy { template <class T> struct TM { T v; }; int m() { return 2; } }\n\
               int u() { legacy::TM<int> t{1}; return t.v + legacy::m(); }\n";
    let post = "namespace legacy { template <class T> struct TM { T v; }; }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { legacy::TM<int> t{1}; return t.v + acme::m(); }\n";
    let (o, declared) = stay_image("fr4-tm", pre, post, &["legacy::TM"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // `TM` and the implicit specialisation `TM<int>` (Key name `TM`).
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 2, "{declared}");
}

/// Re-check d MF2 m1 and m2 (WP-220 fix round 4): `stay legacy::g` over a
/// using-declaration of `g` and a `g(int)`; the image moves the using-declaration to
/// `acme`. clang 19 (re-check d `probes/clang.txt`): a dependency's `legacy::g(1.5)`
/// silently becomes 0 (it called `g(double)` through the using-declaration). The
/// binder claims the using-declaration and its shadow (`Key` name `g`), and verify
/// names them moved. m1: the target is a dependency's (`dep/`, read-only); m2: the
/// target is owned, `legacy::detail::g`, and a second `stay` keeps it.
#[test]
fn policy_stay_using_declaration_moved_is_rejected() {
    let dep = ("dep/d.h", "namespace dep { inline int g(double) { return 1; } }\n");
    let pre = "#include \"dep/d.h\"\n\
               namespace legacy { using dep::g; int g(int) { return 0; } int m() { return 2; } }\n\
               int u() { return legacy::g(1) + legacy::g(1.5) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\n\
                namespace legacy { int g(int) { return 0; } }\n\
                namespace acme { using dep::g; int m() { return 2; } }\n\
                int u() { return legacy::g(1) + acme::g(1.5) + acme::m(); }\n";
    let root = trees("fr4-m1", &[dep, ("a.cpp", pre)], &[dep, ("a.cpp", post)]);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let o = verify_cli::verify_image(&work, &image(&p, &q, &["legacy::g"]));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    let r = rejected(o);
    assert!(moved(&r, "acme::g"), "m1: {}\n{declared}", r.text);
    assert!(!moved(&r, "acme::g(int)"), "m1: {}\n{declared}", r.text);
    let _ = std::fs::remove_dir_all(&root);
    let pre = "namespace legacy { namespace detail { int g(double) { return 1; } }\n\
               using detail::g; int g(int) { return 0; } int m() { return 2; } }\n\
               int u() { return legacy::g(1) + legacy::g(1.5) + legacy::m(); }\n";
    let post = "namespace legacy { namespace detail { int g(double) { return 1; } } int g(int) { return 0; } }\n\
                namespace acme { using ::legacy::detail::g; int m() { return 2; } }\n\
                int u() { return legacy::g(1) + acme::g(1.5) + acme::m(); }\n";
    let (o, declared) = stay_image("fr4-m2", pre, post, &["legacy::g", "legacy::detail::g"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::g"), "m2: {}\n{declared}", r.text);
}

/// Re-check d Q1 o3 through the policy path: `stay legacy::C::g` claims the member
/// `C::g`, whose cover is its owner `C`; the image drops `g` from `C` and adds `acme::g`.
/// clang 19: a dependency's `legacy::C::g()` no longer compiles ("no member named
/// 'g'"). Verify reports the removal under the held owner.
#[test]
fn policy_stay_owned_member_removed_is_rejected() {
    let pre = "namespace legacy { struct C { static int g() { return 1; } }; int m() { return 2; } }\n\
               int u() { return legacy::C::g() + legacy::m(); }\n";
    let post = "namespace legacy { struct C { }; }\n\
                namespace acme { int g() { return 1; } int m() { return 2; } }\n\
                int u() { return acme::g() + acme::m(); }\n";
    let (o, declared) = stay_image("fr4-o3-policy", pre, post, &["legacy::C::g"]);
    let r = rejected(o);
    assert!(
        r.lines.iter().any(|l| l.starts_with("finding removed") && l.contains("legacy::C::g")),
        "{}\n{declared}",
        r.text
    );
}

/// A unit of `slip units --key-fields` for [`stayer_lines_are_verbatim`]: key `[k; 32]`.
fn unit(k: u8, kind: &str, parent: &str, simple: &str, name: &str) -> verify_cli::Unit {
    let key = slip_model::Digest([k; 32]).to_string()[..16].to_owned();
    verify_cli::Unit {
        key,
        kind: kind.to_owned(),
        flags: "-".to_owned(),
        parent: parent.to_owned(),
        simple: simple.to_owned(),
        name: name.to_owned(),
    }
}

/// WP-220 fix round 4 (re-check d V1; design 220r2 §2), the bug class "a stayer for
/// which some writer decides no line is needed": the harness writes one `stayer @<key>`
/// line per planner key, in order and verbatim, whatever the key's unit is (fit, owned,
/// C language linkage, or no unit at all); it decides nothing (`slip declare` covers
/// each key, verify proves it or rejects). Replaces fix round 3's `kept_lines_owner_ruling`,
/// whose C-linkage arm wrote nothing.
#[test]
fn stayer_lines_are_verbatim() {
    let d = |k: u8| slip_model::Digest([k; 32]);
    let hex = |k: u8| d(k).to_string();
    let h16 = |k: u8| hex(k)[..16].to_owned();
    let units = [
        unit(0x11, "namespace", "root", "legacy", "legacy"),
        unit(0x22, "class_template", &h16(0x11), "T", "legacy::T"),
        unit(0x33, "specialisation", &h16(0x22), "T", "legacy::T<int>"),
        unit(0x44, "function", "c_linkage", "w", "legacy::w()"),
    ];
    // A fit key, an owned key, a C-linkage key and a key no unit has: four lines.
    let (lines, unbound) =
        verify_cli::stayer_lines(&[d(0x22), d(0x33), d(0x44), d(0x99)], &[], &units);
    let lines: Vec<String> = lines.into_iter().map(|(l, _)| l).collect();
    let want: Vec<String> =
        [0x22, 0x33, 0x44, 0x99].iter().map(|&k| format!("stayer @{}", hex(k))).collect();
    assert_eq!(lines, want);
    assert!(unbound.is_empty(), "{unbound:?}");
    // The unit list is not read for the planner's keys: none at all gives the same lines.
    let (lines, _) = verify_cli::stayer_lines(&[d(0x22), d(0x33), d(0x44), d(0x99)], &[], &[]);
    assert_eq!(lines.into_iter().map(|(l, _)| l).collect::<Vec<_>>(), want);
    // The policy path: a target claims its units (ledger row 83), each a `stayer @<key16>`
    // line, after the planner's and never twice; a C-linkage target is written as any.
    let (lines, unbound) =
        verify_cli::stayer_lines(&[d(0x22)], &["legacy::w", "legacy::T"], &units);
    let lines: Vec<String> = lines.into_iter().map(|(l, _)| l).collect();
    assert_eq!(
        lines,
        [
            format!("stayer @{}", hex(0x22)),
            format!("stayer @{}", h16(0x44)),
            format!("stayer @{}", h16(0x33))
        ]
    );
    assert!(unbound.is_empty(), "{unbound:?}");
    // A target that binds nothing is `unbound no_unit`, once.
    let (lines, unbound) = verify_cli::stayer_lines(&[], &["legacy::x", "::legacy::x"], &units);
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(unbound, ["unbound no_unit legacy::x"]);
}

/// WP-220 fix round 4, check 2 of design 220r2 §2: a planner key that has neither a
/// `stayer` line in `slip declare`'s output nor an `unbound no_unit @<key16>` line is a
/// harness failure (`Outcome::Failed`), never a verdict. The check reads `slip declare`'s
/// standard output (`spec/exec.md` §8.8), so it holds whatever writer dropped the key.
#[test]
fn a_planner_key_without_a_line_fails() {
    let d = |k: u8| slip_model::Digest([k; 32]);
    let h16 = |k: u8| d(k).to_string()[..16].to_owned();
    let out = format!(
        "relocate legacy => :: acme\nstayer {} [class] legacy::A pre => {} own\n",
        h16(0x22),
        h16(0x22)
    );
    verify_cli::planner_keys_lined(&[d(0x22)], &out, &[]).unwrap();
    // A key with no line: `Err`, naming it.
    let e = verify_cli::planner_keys_lined(&[d(0x22), d(0x33)], &out, &[]).unwrap_err();
    assert_eq!(e, format!("a planner key has no line: {}", h16(0x33)));
    // A key `slip declare` found no unit for, recorded `unbound no_unit @<key16>`: lined.
    let un = [format!("unbound no_unit @{}", h16(0x33))];
    verify_cli::planner_keys_lined(&[d(0x22), d(0x33)], &out, &un).unwrap();
    // A key that is only another line's cover is not lined: covers are not lines.
    let out =
        format!("stayer {} [function] legacy::A::g() pre => {} owner\n", h16(0x44), h16(0x22));
    assert!(verify_cli::planner_keys_lined(&[d(0x22), d(0x44)], &out, &[]).is_err());
    // An `unbound` line of another reason does not line it.
    let un = [format!("unbound uncheckable @{}", h16(0x33))];
    assert!(verify_cli::planner_keys_lined(&[d(0x33)], "", &un).is_err());
}

/// The source of re-check d's V1 c1: `legacy::f(int)` and `extern "C" int f(double)`,
/// both used through `legacy::`.
const C1_PRE: &str = "namespace legacy {\nint f(int) { return 0; }\nextern \"C\" int f(double) { return 1; }\n\
                      int m() { return 2; }\n}\n\
                      int u() { return legacy::f(1) + legacy::f(1.5) + legacy::m(); }\n";

/// WP-220 fix round 4, re-check d V1 c1 (the bug class "a stayer for which some writer
/// decides no line is needed"): the planner keeps `legacy::f(int)` and the C-linkage
/// `f(double)` (policy `stay legacy::f`); a hand-made image moves the C-linkage overload
/// into `acme`. clang 19: a dependency's `legacy::f(1.5)` returns 1 before and 0 after
/// (`probes/clang.txt` of re-check d), nothing diagnosed. Fix round 3 wrote no line for
/// the C-linkage key and verify accepted it. Now the harness writes `stayer @<key>` for
/// it, `slip declare` covers it with itself and verify finds it `unfit`: rejected, with
/// the planner's own keys (no policy line is given to the hook).
#[test]
fn planner_c_linkage_stayer_is_rejected() {
    let kept = cases::planner_kept(
        "fr4_c1_planner",
        &[("a.cpp", C1_PRE)],
        &[("a.cpp", &[])],
        "stay legacy::f\n",
    );
    assert_eq!(kept.len(), 2, "the planner keeps both overloads: {kept:?}");
    let post = "namespace legacy {\nint f(int) { return 0; }\n}\n\
                namespace acme {\nextern \"C\" int f(double) { return 1; }\nint m() { return 2; }\n}\n\
                int u() { return legacy::f(1) + acme::f(1.5) + acme::m(); }\n";
    let root = tree("fr4-c1", C1_PRE, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let img = Image { kept_keys: &kept, ..image(&p, &q, &[]) };
    let r = rejected(verify_cli::verify_image(&work, &img));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap();
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 2, "{declared}");
    let unfit: Vec<&String> = r.lines.iter().filter(|l| l.starts_with("kept unfit ")).collect();
    assert_eq!(unfit.len(), 1, "{}\n{declared}", r.text);
    let key = &unfit[0]["kept unfit ".len()..][..16];
    assert_eq!(
        r.lines,
        [
            format!("kept unfit {key} acme::f(double)"),
            format!("kept unheld {key} acme::f(double)"),
            "observers verified=1".to_owned(),
            "verdict not_verified".to_owned(),
        ],
        "{}",
        r.text
    );
    // The right image (both stay, `m` moves) is rejected the same way: a known
    // over-rejection until the C-linkage package (design 220r2 §1, O1), never accepted.
    let right = "namespace legacy {\nint f(int) { return 0; }\nextern \"C\" int f(double) { return 1; }\n}\n\
                 namespace acme {\nint m() { return 2; }\n}\n\
                 int u() { return legacy::f(1) + legacy::f(1.5) + acme::m(); }\n";
    let root2 = tree("fr4-c1-right", C1_PRE, right);
    let (p2, q2, work2) = (root2.join("pre"), root2.join("post"), root2.join("work"));
    let img = Image { kept_keys: &kept, ..image(&p2, &q2, &[]) };
    let r2 = rejected(verify_cli::verify_image(&work2, &img));
    assert_eq!(
        r2.lines,
        [
            format!("kept unfit {key} legacy::f(double)"),
            format!("kept unheld {key} legacy::f(double)"),
            "observers verified=1".to_owned(),
            "verdict not_verified".to_owned(),
        ],
        "{}",
        r2.text
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&root2);
}

/// WP-220 re-check c N2 (fix round 3), the property design 220r §6 (H1) states, tested
/// rather than grepped: the hook runs Cargo's `slip` and nothing it finds on `PATH` or in
/// `$SLIP_BIN`. This test runs its own binary again on `hook_sees_a_mismatch` with a
/// `slip` that records being run first on `PATH` and named by `SLIP_BIN`: the case
/// passes, and the decoy never ran.
#[test]
fn slip_is_never_taken_from_path() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = common::work_root().join("verify-hook").join("decoy");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (decoy, marker) = (root.join("slip"), root.join("ran"));
    std::fs::write(&decoy, format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display())).unwrap();
    std::fs::set_permissions(&decoy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![root.clone()];
    dirs.extend(std::env::split_paths(&path));
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "hook_sees_a_mismatch", "--test-threads", "1"])
        .env("PATH", std::env::join_paths(dirs).unwrap())
        .env("SLIP_BIN", &decoy)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("1 passed"), "the case did not run: {text}");
    assert!(!marker.exists(), "the hook ran the `slip` it found on PATH or in SLIP_BIN");
    let _ = std::fs::remove_dir_all(&root);
}

fn wp232_verify_with_kept(
    name: &str,
    pre: &str,
    post: &str,
    kept: &[slip_model::Digest],
    stays: &[&str],
) -> Outcome {
    let root = tree(name, pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let img = Image { kept_keys: kept, ..image(&p, &q, stays) };
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &img)
        .unwrap_or_else(Outcome::Failed);
    let _ = std::fs::remove_dir_all(&root);
    o
}

/// WP-232 FR1 (port of review-232 probe `zz232_anon_union_wrong_images`): hand-made
/// right and wrong images of a staying anonymous union verified under the planner's
/// own kept export (`cases::planner_kept`). Right verifies; moving the union, changing
/// its field type, naming the union object, or adding an extra anonymous union are all
/// rejected.
#[test]
fn wp232_anon_union_wrong_images() {
    const PRE: &str = "namespace legacy { static union { int au; float af; }; inline int mv() { return 7; } }\n\
                       int u() { return legacy::au + legacy::mv(); }\n";
    let kept =
        cases::planner_kept("wp232_au", &[("a.cpp", PRE)], &[("a.cpp", &[])], "stay legacy::au\n");
    let right = "namespace legacy { static union { int au; float af; }; }\n\
                 namespace acme { inline int mv() { return 7; } }\n\
                 int u() { return legacy::au + acme::mv(); }\n";
    let wrong_moved = "namespace acme { static union { int au; float af; }; inline int mv() { return 7; } }\n\
                       int u() { return acme::au + acme::mv(); }\n";
    let wrong_type = "namespace legacy { static union { int au; double af; }; }\n\
                      namespace acme { inline int mv() { return 7; } }\n\
                      int u() { return legacy::au + acme::mv(); }\n";
    let wrong_named = "namespace legacy { static union { int au; float af; } obj; }\n\
                       namespace acme { inline int mv() { return 7; } }\n\
                       int u() { return legacy::obj.au + acme::mv(); }\n";
    let wrong_extra = "namespace legacy { static union { int au; float af; }; static union { int au2; float af2; }; }\n\
                       namespace acme { inline int mv() { return 7; } }\n\
                       int u() { return legacy::au + acme::mv(); }\n";
    assert_eq!(
        wp232_verify_with_kept("wp232-au-right", PRE, right, &kept, &["legacy::au"]),
        Outcome::Verified
    );
    for (n, post) in [
        ("moved", wrong_moved),
        ("type", wrong_type),
        ("named", wrong_named),
        ("extra", wrong_extra),
    ] {
        let o = wp232_verify_with_kept(&format!("wp232-au-{n}"), PRE, post, &kept, &["legacy::au"]);
        assert_ne!(o, Outcome::Verified, "wrong anonymous-union image `{n}` unexpectedly VERIFIED");
    }
}

/// WP-232 FR1 (R6 — port of review-232 probe `zz232_udir_wrong_images`, with verify
/// multiplicity pinned): hand-made right and wrong images of a staying using-directive
/// verified under the planner's own kept export (`cases::planner_kept`).
///
/// Note on multiplicity (`twice`): writing `using namespace ::ext;` twice in `legacy`
/// is accepted (`Outcome::Verified`) by `slip verify`. Content-keyed units are keyed by
/// `(kind, parent, content hash)` as a set, not a multiset, and repeating an identical
/// using-directive in the same namespace is semantically idempotent in C++.
#[test]
fn wp232_udir_wrong_images() {
    const PRE: &str = "namespace ext { struct E { int e; }; }\n\
                       namespace ext2 { struct E { int e; }; }\n\
                       namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
                       namespace legacy { inline int mv() { return 1; } }\n\
                       int u() { return legacy::S{{1}}.x.e + legacy::mv(); }\n";
    let kept =
        cases::planner_kept("wp232_ud", &[("a.cpp", PRE)], &[("a.cpp", &[])], "stay legacy::S\n");
    let head = "namespace ext { struct E { int e; }; }\nnamespace ext2 { struct E { int e; }; }\n";
    let tail = "namespace acme { inline int mv() { return 1; } }\n\
                int u() { return legacy::S{{1}}.x.e + acme::mv(); }\n";
    let right =
        format!("{head}namespace legacy {{ using namespace ::ext; struct S {{ E x; }}; }}\n{tail}");
    let removed = format!("{head}namespace legacy {{ struct S {{ ::ext::E x; }}; }}\n{tail}");
    let moved = format!(
        "{head}namespace acme {{ using namespace ::ext; }}\nnamespace legacy {{ struct S {{ ::ext::E x; }}; }}\n{tail}"
    );
    let retarget = format!(
        "{head}namespace legacy {{ using namespace ::ext2; struct S {{ ::ext::E x; }}; }}\n{tail}"
    );
    let semantic = format!(
        "{head}namespace legacy {{ using namespace ::ext2; struct S {{ E x; }}; }}\n{tail}"
    );
    let dup = format!(
        "{head}namespace legacy {{ using namespace ::ext; struct S {{ E x; }}; }}\n\
         namespace acme {{ using namespace ::ext; }}\n{tail}"
    );
    // Verify multiplicity pin (WP-232 FR1 R6): repeating `using namespace ::ext;` in
    // `legacy` has the exact same content key `(UsingDirective, legacy, ::ext)` and is
    // semantically idempotent in C++, so verify's key-set comparison accepts it.
    let twice = format!(
        "{head}namespace legacy {{ using namespace ::ext; using namespace ::ext; struct S {{ E x; }}; }}\n{tail}"
    );
    assert_eq!(
        wp232_verify_with_kept("wp232-ud-right", PRE, &right, &kept, &["legacy::S"]),
        Outcome::Verified
    );
    assert_eq!(
        wp232_verify_with_kept("wp232-ud-twice", PRE, &twice, &kept, &["legacy::S"]),
        Outcome::Verified,
        "duplicate identical using-directive in `legacy` is pinned accepted (set-keyed, idempotent)"
    );
    for (n, post) in [
        ("removed", &removed),
        ("moved", &moved),
        ("retarget", &retarget),
        ("semantic", &semantic),
        ("dup", &dup),
    ] {
        let o = wp232_verify_with_kept(&format!("wp232-ud-{n}"), PRE, post, &kept, &["legacy::S"]);
        assert_ne!(o, Outcome::Verified, "wrong using-directive image `{n}` unexpectedly VERIFIED");
    }
}
