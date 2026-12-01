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

/// review-220 SF4: the `kept` lines come from the policy's `stay` lines too, not from
/// the planner's stay set alone. A stayer the policy names that the post-image moved,
/// with no key from the planner, is stale (`slip declare` binds `kept @<key>` in the
/// pre-images, WP-220 fix round 2), not accepted.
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
    let kept: Vec<&str> = declared.lines().filter_map(|l| l.strip_prefix("kept @")).collect();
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
    assert!(!declared.contains("kept"), "{declared}");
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
    let o = verify_cli::verify_image(&work, &image(&p, &q, stays));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&root);
    (o, declared)
}

/// Re-check c MF1 (`zz_review220c_stay_target_partly_bound`): `stay legacy::f` binds
/// `legacy::f(int)` by its display name and not the template `legacy::f(T *)`
/// (`template <class> int legacy::f(type-parameter-0-0)`). The image moves the template
/// to `acme`; clang 19: a dependency's `legacy::f(&i)` no longer compiles ("cannot
/// initialize a parameter of type 'int' with an rvalue of type 'int *'"). A target with
/// no parameter list that binds some but not all of the units of its simple name, in any
/// scope (`slip units --key-fields`, the `Key`'s records; coarse on purpose, the
/// coordinator's ruling), is `unbound partial`.
#[test]
fn policy_stay_target_bound_in_part_is_unbound() {
    let pre = "namespace legacy { int f(int) { return 0; } template <class T> int f(T *) { return 1; }\n\
               int m() { return 2; } }\n\
               int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } }\n\
                namespace acme { template <class T> int f(T *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; return legacy::f(1) + acme::f(&i) + acme::m(); }\n";
    let (o, declared) = stay_image("mf1-partial", pre, post, &["legacy::f"]);
    let r = rejected(o);
    assert_eq!(
        r.lines,
        ["observers verified=1", "unbound partial legacy::f"],
        "{}\n{declared}",
        r.text
    );
    // The image that keeps the whole set is still not accepted: the template is in no
    // `kept` line (no display name binds it until KQ2, Kiln WP-3872), so it is `left`
    // and the target `partial`. Fail closed, never accepted by a part.
    let whole = "namespace legacy { int f(int) { return 0; } template <class T> int f(T *) { return 1; } }\n\
                 namespace acme { int m() { return 2; } }\n\
                 int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + acme::m(); }\n";
    let (o, declared) = stay_image("mf1-partial-whole", pre, whole, &["legacy::f"]);
    let r = rejected(o);
    assert!(r.lines.contains(&"unbound partial legacy::f".to_owned()), "{}\n{declared}", r.text);
    // A target with a parameter list binds what it names, and is not `partial`.
    let (o, declared) = stay_image("mf1-partial-exact", pre, whole, &["legacy::f(int)"]);
    let r = rejected(o);
    assert!(!r.lines.iter().any(|l| l.starts_with("unbound")), "{}\n{declared}", r.text);
}

/// Fix round 3, variants of MF1's class ("a declared line verify does not observe",
/// through a `stay` target bound by display name), each checked with clang 19.
#[test]
fn policy_stay_partial_variants() {
    // A class and a function template of the class's name (`struct T`, `int T(int)`,
    // `template <class X> int T(X *)`): the class and `T(int)` bind by name, the
    // template does not; it moves. One parent, one name: `partial`.
    let pre = "namespace legacy { struct T { int v; }; int T(int) { return 0; }\n\
               template <class X> int T(X *) { return 1; } int m() { return 2; } }\n\
               int u() { int i = 0; struct legacy::T t{3}; return legacy::T(1) + legacy::T(&i) + t.v + legacy::m(); }\n";
    let post = "namespace legacy { struct T { int v; }; int T(int) { return 0; } }\n\
                namespace acme { template <class X> int T(X *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; struct legacy::T t{3}; return legacy::T(1) + acme::T(&i) + t.v + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-class-fn", pre, post, &["legacy::T"]);
    let r = rejected(o);
    assert_eq!(
        r.lines,
        ["observers verified=1", "unbound partial legacy::T"],
        "{}\n{declared}",
        r.text
    );
    // The class and the function alone, both staying: every unit of the name is bound.
    let pre = "namespace legacy { struct T { int v; }; int T(int) { return 0; } int m() { return 2; } }\n\
               int u() { struct legacy::T t{3}; return legacy::T(1) + t.v + legacy::m(); }\n";
    let post = "namespace legacy { struct T { int v; }; int T(int) { return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { struct legacy::T t{3}; return legacy::T(1) + t.v + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-class-fn-right", pre, post, &["legacy::T"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // An operator's overload set with a template: the template moves; `partial`.
    let pre = "namespace legacy { struct A {}; int operator+(A, int) { return 0; }\n\
               template <class X> int operator+(A, X *) { return 1; } int m() { return 2; } }\n\
               int u() { int i = 0; legacy::A a; return (a + 1) + (a + &i) + legacy::m(); }\n";
    let post = "namespace legacy { struct A {}; int operator+(A, int) { return 0; } }\n\
                namespace acme { template <class X> int operator+(legacy::A, X *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; legacy::A a; return (a + 1) + acme::operator+(a, &i) + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-operator", pre, post, &["legacy::operator+", "legacy::A"]);
    let r = rejected(o);
    assert!(
        r.lines.contains(&"unbound partial legacy::operator+".to_owned()),
        "{}\n{declared}",
        r.text
    );
    // Two plain overloads of an operator, both staying: no `partial`.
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
    // (its target scope), name `f`, display name `f(double)`, which no target binds:
    // `stay legacy::f` is `partial` even on the image that moves nothing of it.
    let pre = "namespace legacy { int f(int) { return 0; } inline int g() { extern int f(double); return 0; }\n\
               int m() { return 2; } }\n\
               int u() { return legacy::f(1) + legacy::g() + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } inline int g() { extern int f(double); return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { return legacy::f(1) + legacy::g() + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-block-extern", pre, post, &["legacy::f", "legacy::g"]);
    let r = rejected(o);
    assert!(r.lines.contains(&"unbound partial legacy::f".to_owned()), "{}\n{declared}", r.text);
}

/// Fix round 3, MF1's variant in another scope: `stay legacy::f` with a member
/// `f(double)` of the inline namespace `legacy::v1` ([namespace.def]/7: the qualified
/// name `legacy::f` designates it too). The image moves it to `acme`; clang 19: a
/// dependency's `legacy::f(1.5)` then calls `f(int)`. The `partial` check counts every
/// unit of the simple name `f` whatever its parent (the coordinator's ruling: coarse,
/// no lookup), so the target is `partial` and the image is not accepted. Binding the
/// target to what it designates is KQ2 (Kiln WP-3872) / design 224r.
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
    assert!(r.lines.contains(&"unbound partial legacy::f".to_owned()), "{}\n{declared}", r.text);
    // A unit of the name in an unrelated namespace counts too: the harness over-rejects
    // (until KQ2) rather than read a lookup.
    let pre = "namespace other { int f(char) { return 3; } }\n\
               namespace legacy { int f(int) { return 0; } int m() { return 2; } }\n\
               int u() { return legacy::f(1) + other::f('c') + legacy::m(); }\n";
    let post = "namespace other { int f(char) { return 3; } }\n\
                namespace legacy { int f(int) { return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { return legacy::f(1) + other::f('c') + acme::m(); }\n";
    let (o, declared) = stay_image("fr3-other-ns", pre, post, &["legacy::f"]);
    let r = rejected(o);
    assert_eq!(
        r.lines,
        ["observers verified=1", "unbound partial legacy::f"],
        "{}\n{declared}",
        r.text
    );
    // Unless another policy line binds it.
    let (o, declared) = stay_image("fr3-other-ns-bound", pre, post, &["legacy::f", "other::f"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
}

/// A unit of `slip units --key-fields` for [`kept_lines_owner_ruling`]: key `[k; 32]`.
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

/// WP-220 fix round 3, the owner ruling (re-check c Q4, addition 3), from hand-made kept
/// lists, since no corpus case reaches `unfit_stay_owner_moves`: a kept key that follows
/// an owner is written as the owner's key when the owner stays, is `unbound
/// unfit_stay_owner_moves` when it does not, C language linkage writes nothing, a chain
/// with no unit for a link is `uncheckable`; the same mapping on the policy `stay` path.
#[test]
fn kept_lines_owner_ruling() {
    let d = |k: u8| slip_model::Digest([k; 32]);
    let hex = |k: u8| d(k).to_string();
    let h16 = |k: u8| hex(k)[..16].to_owned();
    let units = [
        unit(0x11, "namespace", "root", "legacy", "legacy"),
        unit(0x22, "class_template", &h16(0x11), "T", "legacy::T"),
        unit(0x33, "specialisation", &h16(0x22), "#x:01", "legacy::T<int>"),
        unit(0x55, "function", &h16(0x33), "g", "legacy::T<int>::g()"),
        unit(0x44, "function", "c_linkage", "w", "legacy::w()"),
        unit(0x66, "function", "7777777777777777", "o", "legacy::o()"),
        unit(0x88, "function", "builtin", "b", "__b()"),
    ];
    let run = |kept: &[slip_model::Digest], stays: &[&str]| {
        let (lines, unbound) = verify_cli::kept_lines(kept, stays, &units);
        (lines.into_iter().map(|(l, _)| l).collect::<Vec<_>>(), unbound)
    };
    let none: Vec<String> = Vec::new();
    // The owner stays: its key, once, for the specialisation and its member.
    assert_eq!(
        run(&[d(0x22), d(0x33), d(0x55)], &[]),
        (vec![format!("kept @{}", hex(0x22))], none.clone())
    );
    // The owner is not a stayer: the stay set contradicts itself.
    assert_eq!(
        run(&[d(0x33), d(0x55)], &[]),
        (
            none.clone(),
            vec![
                format!("unbound unfit_stay_owner_moves @{}", h16(0x33)),
                format!("unbound unfit_stay_owner_moves @{}", h16(0x55))
            ]
        )
    );
    // C language linkage: nothing.
    assert_eq!(run(&[d(0x44)], &[]), (none.clone(), none.clone()));
    // A link with no unit, or a builtin parent: fail closed.
    assert_eq!(
        run(&[d(0x66)], &[]),
        (none.clone(), vec![format!("unbound uncheckable @{}", h16(0x66))])
    );
    assert_eq!(
        run(&[d(0x88)], &[]),
        (none.clone(), vec![format!("unbound uncheckable @{}", h16(0x88))])
    );
    // A key no unit has is written: `slip declare` says why.
    assert_eq!(run(&[d(0x99)], &[]), (vec![format!("kept @{}", hex(0x99))], none.clone()));
    // The policy path: a target binding a specialisation is its owner's key when the
    // owner stays (by the plan or by another target), else `unfit_stay_owner_moves`.
    assert_eq!(
        run(&[], &["legacy::T<int>"]),
        (none.clone(), vec!["unbound unfit_stay_owner_moves legacy::T<int>".to_owned()])
    );
    assert_eq!(
        run(&[d(0x22)], &["legacy::T<int>"]),
        (vec![format!("kept @{}", hex(0x22))], none.clone())
    );
    assert_eq!(
        run(&[], &["legacy::T<int>", "legacy::T"]),
        (vec![format!("kept @{}", h16(0x22))], none.clone())
    );
    // A C-linkage target is written as it is (`slip declare` refuses it: uncheckable).
    assert_eq!(run(&[], &["legacy::w"]), (vec![format!("kept @{}", h16(0x44))], none.clone()));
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
