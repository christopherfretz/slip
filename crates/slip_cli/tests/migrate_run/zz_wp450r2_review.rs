//! Round 2 review probes for the guarded stringized-argument respelling
//! (`spec/landed/migrate/WP-450.md`): a Verify mismatch at a planned
//! stringized respelling pins that argument for the next fold. Each probe
//! prints what the run did and asserts the outcome the guard promises:
//! the run converges (no `pin_none`, image not withheld), the image
//! verifies, and every program behaves as before.
use super::*;

pub(super) const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";

// The MOVE prefix of `wp218_split_lookup.rs`.
pub(super) const MOVE: &str = "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
";

pub(super) const UNRELATED: &str = "namespace legacy { int unrelated() { return 0; } }\n";

#[derive(Debug)]
pub(super) struct Outcome {
    pub(super) code: i32,
    pub(super) stop: Option<String>,
    pub(super) plan_state: Option<String>,
    pub(super) patch: String,
    pub(super) verdict: Option<String>,
    pub(super) summary: Value,
}

/// `migrate run` (default judge rounds unless `extra` sets them) on `files`,
/// then `verify` of the edited units. Does not assert the exit status.
pub(super) fn drive(tag: &str, files: &[(&str, &str)], tus: &[&str], extra: &[&str]) -> Outcome {
    let root = test_root(&format!("zz450r2-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &migrate_store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(os(extra));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    let summary = fs::read(&summary).ok().and_then(|b| json::parse(&b).ok()).unwrap_or(Value::Null);
    let stop = get_str(&summary, "stop_reason").map(str::to_owned);
    let plan_state = get_str(&summary, "plan_state").map(str::to_owned);
    eprintln!(
        "{tag}: code={code} stop={stop:?} plan_state={plan_state:?} pins={:?}\n{patch_text}\n--- stderr tail:\n{}",
        get_u64(&summary, "pins_added"),
        err.lines().rev().take(6).collect::<Vec<_>>().join("\n"),
    );
    let _ = out;
    let mut outcome =
        Outcome { code, stop, plan_state, patch: patch_text.clone(), verdict: None, summary };
    let Some(ov_hex) = get_str(&outcome.summary, "overlay").map(str::to_owned) else {
        return outcome;
    };
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--store", &verify_store),
        ("--owned", &src),
        ("--readonly", &dep),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let ov_id = Digest::from_hex(&ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&outcome.summary, "units") else {
        return outcome;
    };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap().to_owned())
        .collect();
    if ids.is_empty() {
        return outcome;
    }
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store.as_path()),
        ("--declared", &decl),
        ("--harness-selection", &selection),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    let report = json::parse(&fs::read(&report).unwrap()).unwrap();
    outcome.verdict = get_str(&report, "verdict").map(str::to_owned);
    eprintln!("{tag}: verdict={:?}", outcome.verdict);
    // Every TU's program exits as before.
    for tu in tus {
        let pre = clang_runs_fixture(&src.join(tu), &root.join(format!("{tu}.pre")), None);
        let post = clang_runs_fixture(&src.join(tu), &root.join(format!("{tu}.img")), Some(&vfs));
        assert_eq!(pre, post, "{tag}: {tu} behaves differently\n{}", outcome.patch);
    }
    outcome
}

pub(super) fn converged(tag: &str, o: &Outcome) {
    assert_eq!(o.code, 0, "{tag}: {o:?}");
    assert_eq!(o.stop.as_deref(), Some("refusal_free"), "{tag}: {:?}", o.summary);
    assert!(o.verdict.as_deref().is_none_or(|v| v == "verified"), "{tag}: verdict {:?}", o.verdict);
}

pub(super) fn pinned_stringized(s: &Value) -> Option<u64> {
    get_field(get_field(s, "stayer_census")?, "pinned_by_class")
        .and_then(|c| get_u64(c, "stringized_argument_mismatch"))
}

pub(super) const SIZEOF: &str = "#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n";
pub(super) const SIZEOF_MAIN: &str = "int main() { return EXPECT(detail::f(S{})) - 16 + marker_8; }\n";

/// The mismatch lands in the last round (`--max-rounds 1`): no next fold
/// can take the pin. The run must not stop with `pin_none`.
#[test]
fn zz_wp450r2_stringized_mismatch_in_the_last_round() {
    let source = format!("{MOVE}{SIZEOF}{SIZEOF_MAIN}{UNRELATED}");
    let o = drive(
        "last-round",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &["--max-rounds", "1"],
    );
    eprintln!("last-round: pinned_stringized={:?}", pinned_stringized(&o.summary));
    assert_ne!(o.stop.as_deref(), Some("pin_none"), "{:?}", o.summary);
    // Main 6030658ba also ends max_rounds with no image here (it refuses the
    // argument and the pin needs a next fold), so an empty image is not a loss.
    eprintln!("last-round: unrelated moved={}", o.patch.contains("+namespace acme { int unrelated()"));
}

/// Two stringized arguments of one macro: one feeds `sizeof`, the other is a
/// diagnostic only. The run converges and the image verifies and behaves.
#[test]
fn zz_wp450r2_two_stringized_arguments_in_one_macro() {
    let source = format!(
        "{MOVE}int check(int value, const char *) {{ return value; }}\n\
         #define EXPECT2(a, b) ((a) + (b) + int(sizeof(#a)) + check(0, #b))\n\
         int main() {{ return EXPECT2(detail::f(S{{}}), detail::f(S{{}})) - 17 + marker_8; }}\n\
         {UNRELATED}",
    );
    let o = drive("two-args", &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], &[]);
    eprintln!("two-args: pinned_stringized={:?}", pinned_stringized(&o.summary));
    converged("two-args", &o);
}

/// Two invocations in one TU: the length-sensitive one is in a header, the
/// diagnostic-only one in the main file. The mismatch is the header's; the
/// main file's literal is not its cause.
#[test]
fn zz_wp450r2_mismatch_caused_by_another_files_literal() {
    let header = "#pragma once\n#define EXPECT(expr) ((expr) + int(sizeof(#expr)))\n\
                  inline int in_header() { return EXPECT(detail::f(S{})) - 16; }\n";
    let source = format!(
        "{MOVE}int check(int value, const char *) {{ return value; }}\n\
         #define DIAG(expr) check((expr), #expr)\n\
         #include \"h.h\"\n\
         int main() {{ return in_header() + DIAG(detail::f(S{{}})) - 1 + marker_8; }}\n\
         {UNRELATED}",
    );
    let o = drive(
        "other-cause",
        &[("m.cpp", &source), ("h.h", header), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &[],
    );
    eprintln!("other-cause: pinned_stringized={:?}", pinned_stringized(&o.summary));
    converged("other-cause", &o);
}

/// The pin keeps the argument; a second TU reads the same entity through a
/// plain (non-stringized) lookup. The pinned subject must not leave that
/// reader with a changed lookup that only Verify would see.
#[test]
fn zz_wp450r2_pin_with_a_plain_reader_in_another_tu() {
    let source = format!("{MOVE}{SIZEOF}{SIZEOF_MAIN}{UNRELATED}");
    let other = "#include \"dep/lookup.h\"\nnamespace legacy::detail { struct S {}; int f(S) { return 1; } }\n\
                 int g() { return detail::f(detail::S{}); }\nint main() { return g() - 1; }\n";
    let o = drive(
        "plain-reader",
        &[("m.cpp", &source), ("other.cpp", other), ("dep/lookup.h", LOOKUP)],
        &["m.cpp", "other.cpp"],
        &[],
    );
    eprintln!("plain-reader: pinned_stringized={:?}", pinned_stringized(&o.summary));
    converged("plain-reader", &o);
}

/// The changed literal makes the image ill-formed (a static_assert on its
/// length). Verify cannot reparse the reader: the guard must still pin the
/// argument (not stop with `pin_none` or withhold the image). Main 6030658ba
/// refuses the argument and converges (refusal_free, verified). FAILS at this
/// head: stop_reason pin_none, overlay null, nothing moves.
#[test]
fn zz_wp450r2_length_checked_by_static_assert() {
    let prelude = "template <unsigned long N> constexpr int len_is_15() { static_assert(N == 15); return 0; }\n\
                   #define EXPECT(expr) ((expr) + len_is_15<sizeof(#expr)>())\n";
    let source = format!(
        "{MOVE}{prelude}int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}\n{UNRELATED}"
    );
    let o = drive("static-assert", &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], &[]);
    eprintln!("static-assert: pinned_stringized={:?}", pinned_stringized(&o.summary));
    converged("static-assert", &o);
    assert!(o.patch.contains("+namespace acme { int unrelated()"), "{}", o.patch);
}

/// The length-sensitive argument inside a function template body.
#[test]
fn zz_wp450r2_length_selected_inside_a_template() {
    let source = format!(
        "{MOVE}{SIZEOF}template <class T> int g(T t) {{ return EXPECT(detail::f(S{{}})) + int(t); }}\n\
         int main() {{ return g(0) - 16 + marker_8; }}\n{UNRELATED}"
    );
    let o = drive("template", &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], &[]);
    eprintln!("template: pinned_stringized={:?}", pinned_stringized(&o.summary));
    converged("template", &o);
}

pub(super) const DIAG_PRELUDE: &str = "int check(int value, const char *) { return value; }\n\
     #define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)\n\
     #define EXPECT(expr) EXPECT_IMPL(expr, #expr)\n";
pub(super) const DIAG_MAIN: &str = "int main() { return EXPECT(detail::f(S{})) - 1 + marker_8; }\n";

/// The run-wide judge budget is spent before the stringized split can be
/// checked (`--judge-rounds 1`, the first pass refutes the dependent call of
/// WP-438). The guard must pin the argument, not stop with `pin_none`.
#[test]
fn zz_wp450r2_stringized_split_after_the_judge_budget_is_spent() {
    let source = format!(
        "{MOVE}{DIAG_PRELUDE}{DIAG_MAIN}{UNRELATED}\
         namespace legacy {{\ntemplate<class T> int pick(T t) {{ return int(t); }}\nint pick(int t) {{ return t; }}\n}}\n\
         template<class T> int call(T t) {{ return legacy::pick(t); }}\nint instantiate() {{ return call(42); }}\n"
    );
    let o = drive(
        "budget-spent",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &["--judge-rounds", "1"],
    );
    assert_ne!(o.stop.as_deref(), Some("pin_none"), "{:?}", o.summary);
    converged("budget-spent", &o);
}

/// Control: with the judge budget available, the diagnostic-only argument
/// follows the edit and verifies (as `wp218_certifies_a_stringized_argument_in_the_exact_split`).
#[test]
fn zz_wp450r2_control_diagnostic_argument_verifies() {
    let source = format!("{MOVE}{DIAG_PRELUDE}{DIAG_MAIN}{UNRELATED}");
    let o = drive("control", &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], &[]);
    converged("control", &o);
}

/// With judging disabled the claim writer must take the ordinary lookup
/// refusal (spec WP-450). Kills the mutant that plans the stringized split
/// whatever `judge_enabled` says (the run then stops with `pin_none`).
#[test]
fn zz_wp450r2_judge_disabled_stringized_takes_the_ordinary_refusal() {
    let source = format!("{MOVE}{DIAG_PRELUDE}{DIAG_MAIN}{UNRELATED}");
    let o = drive(
        "judge-off",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &["--judge-rounds", "0"],
    );
    converged("judge-off", &o);
    assert!(o.patch.contains("+namespace acme { int unrelated()"), "{}", o.patch);
    assert!(!o.patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{}", o.patch);
}
