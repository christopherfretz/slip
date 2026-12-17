//! Review probes for WP-253 (curable refusals pin only their cure). Each run
//! must end without `pin_none`/`stuck`, and any image it publishes must compile
//! (a published image clang rejects is a wrong answer).

use super::wp438_judge::run_with_options;
use super::*;

fn rounds(summary: &Value) -> &[Value] {
    get_field(summary, "rounds").and_then(Value::as_array).unwrap()
}

fn site_reasons(root: &Path, round: usize) -> Vec<String> {
    fs::read_to_string(root.join(format!("store/pins-explain.{round}")))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.strip_prefix("site\t"))
        .filter_map(|line| line.split('\t').nth(1))
        .map(str::to_owned)
        .collect()
}

/// Prints the run, then checks the invariants. Returns the final patch.
fn checked(tag: &str, root: &Path, summary: &Value, tus: &[&str]) -> String {
    let stop = get_str(summary, "stop_reason").unwrap_or("?").to_owned();
    eprintln!("{tag}: stop={stop} plan_state={:?}", get_str(summary, "plan_state"));
    for (i, r) in rounds(summary).iter().enumerate() {
        eprintln!(
            "{tag}: round {} stop={:?} pins_added={:?} lookup_retries={:?} reasons={:?}",
            i + 1,
            get_str(r, "stop_reason"),
            get_u64(r, "pins_added"),
            get_u64(r, "lookup_retries"),
            site_reasons(root, i + 1)
        );
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    eprintln!("{tag}: patch:\n{patch}");
    assert!(stop != "pin_none" && stop != "stuck", "{tag}: {summary:?}");
    if !patch.is_empty() {
        wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), tus, &patch);
    }
    patch
}

const BITMASK_OPS: &str = "#define ENABLE(acme) \\\n  using ::legacy::detail::operator~; \\\n  \
                           using ::legacy::detail::operator&;\n\
                           namespace legacy {\nnamespace detail {\n\
                           template<class E> E operator&(E a, E b) { return E(int(a) & int(b)); }\n\
                           template<class E> E operator~(E a) { return E(~int(a)); }\n}\n\
                           ENABLE(x)\nenum class Flags { A = 1, B = 2 };\n\
                           template<class T> struct Map {\n  T v;\n  \
                           bool has(Flags a, Flags b) const { Flags r = a & b; return int(r) != 0; }\n};\n}\n";

const BITMASK_MAIN: &str = "int main() { legacy::Map<int> m{1}; \
                            return m.has(legacy::Flags::A, legacy::Flags::B); }\n";

/// Partial move: the enum stays, the template holding `a & b` moves. ADL for
/// `legacy::Flags` must still reach the operators.
#[test]
fn zz_review_253_retry_partial_stay_flags() {
    let tag = "zz253-stay-flags";
    let root = test_root(tag);
    let src = format!("{BITMASK_OPS}{BITMASK_MAIN}");
    let summary = run_with_options(&root, "4", &src, "stay legacy::Flags\n", &[], &[]);
    checked(tag, &root, &summary, &["m.cpp"]);
}

/// Partial move: the template stays, the enum (and the namespace around the
/// using-declarations) moves.
#[test]
fn zz_review_253_retry_partial_stay_map() {
    let tag = "zz253-stay-map";
    let root = test_root(tag);
    let src = format!("{BITMASK_OPS}{BITMASK_MAIN}");
    let summary = run_with_options(&root, "4", &src, "stay legacy::Map\n", &[], &[]);
    checked(tag, &root, &summary, &["m.cpp"]);
}

/// The real `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE` shape: a parameterless
/// macro spelling the rooted target in its body, expanded in the root and in
/// a namespace outside it that keeps its own enum.
#[test]
fn zz_review_253_parameterless_macro_expanded_outside_the_root() {
    let tag = "zz253-llvm-shape";
    let root = test_root(tag);
    let src = "#define ENABLE() \\\n  using ::legacy::detail::operator~; \\\n  \
               using ::legacy::detail::operator&;\n\
               namespace legacy {\nnamespace detail {\n\
               template<class E> E operator&(E a, E b) { return E(int(a) & int(b)); }\n\
               template<class E> E operator~(E a) { return E(~int(a)); }\n}\n\
               ENABLE()\nenum class Flags { A = 1, B = 2 };\n\
               template<class T> struct Map {\n  T v;\n  \
               bool has(Flags a, Flags b) const { Flags r = a & b; return int(r) != 0; }\n};\n}\n\
               namespace other {\nENABLE()\nenum class G { X = 1 };\n\
               inline bool g(G a) { G r = a & ~a; return int(r) == 0; }\n}\n\
               int main() { legacy::Map<int> m{1}; \
               return m.has(legacy::Flags::A, legacy::Flags::B) + other::g(other::G::X); }\n";
    let summary = run_with_options(&root, "4", src, "", &[], &[]);
    checked(tag, &root, &summary, &["m.cpp"]);
}

/// A relative declarator whose holder moves away from the target: the first
/// round pins the target and retries the name; the declarator refuses again
/// (its holder `legacy::first` lands in `acme`, where `detail::` names
/// `acme::detail`), pins its using-declaration, and the name pins by §11.9.
#[test]
fn zz_review_253_relative_declarator_refuses_again_after_retry() {
    let tag = "zz253-relative";
    let root = test_root(tag);
    let src = "#define ENABLE(acme) using detail::operator&;\n\
               namespace legacy {\nnamespace detail {\n\
               template<class E> E operator&(E a, E b) { return E(int(a) & int(b)); }\n\
               inline int other() { return 0; }\n}\n\
               namespace first {\nENABLE(x)\nenum class Flags { A = 1, B = 2 };\n\
               template<class T> struct Map {\n  T v;\n  \
               bool has(Flags a, Flags b) const { Flags r = a & b; return int(r) != 0; }\n};\n}\n}\n\
               namespace stays {\nnamespace detail {\n\
               template<class E> E operator&(E a, E) { return a; }\n}\n\
               ENABLE(x)\nenum class G { X = 1 };\n\
               inline bool g(G a) { G r = a & a; return int(r) == 1; }\n}\n\
               int main() { legacy::first::Map<int> m{1}; \
               return m.has(legacy::first::Flags::A, legacy::first::Flags::B) \
               + stays::g(stays::G::X) + legacy::detail::other(); }\n";
    let summary = run_with_options(&root, "6", src, "", &[], &[]);
    checked(tag, &root, &summary, &["m.cpp"]);
}

/// Spec check (§11.4 A-applied): the same `a & b`, written through a macro
/// argument. The spec says a `shadow_declined` name whose declarators all
/// refuse for editability is retried once when every blocker pins fresh;
/// this prints whether round 1 retries it or pins its holder.
#[test]
fn zz_review_253_shadow_name_in_a_macro_expansion() {
    let tag = "zz253-macro-use";
    let root = test_root(tag);
    let src = BITMASK_OPS.replace("Flags r = a & b;", "Flags r = AND(a, b);");
    let src = format!("#define AND(x, y) ((x) & (y))\n{src}{BITMASK_MAIN}");
    let summary = run_with_options(&root, "4", &src, "", &[], &[]);
    let first = &rounds(&summary)[0];
    let retries = get_u64(first, "lookup_retries");
    checked(tag, &root, &summary, &["m.cpp"]);
    eprintln!("{tag}: round 1 lookup_retries={retries:?}");
    assert_eq!(retries, Some(1), "{tag}: the macro-written name was not retried: {summary:?}");
}

/// `migrate run` as WP-343 runs it, then `slip verify` on the edited
/// observers, then clang on the image. Returns (verify verdict, clang ok).
fn zz_verify(tag: &str, text: &str) -> (String, bool) {
    let root = test_root(&format!("zz253v-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(src.join("m.cpp"), text).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp"]);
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
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    eprintln!("{tag}: patch:\n{patch_text}");
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    eprintln!(
        "{tag}: stop={:?} plan_state={:?} rounds={:?}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        get_u64(&summary, "rounds_run")
    );
    let Some(ov_hex) = get_str(&summary, "overlay") else {
        eprintln!("{tag}: no image published");
        return ("no-image".to_owned(), true);
    };
    let clang_ok = fs::read_to_string(&patch).is_ok() && {
        let output = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(&vfs)
            .arg(src.join("m.cpp"))
            .output()
            .unwrap();
        eprintln!("{tag}: clang: {}", String::from_utf8_lossy(&output.stderr));
        output.status.success()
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
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary, "units") else { panic!("{tag}: units") };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    if ids.is_empty() {
        return ("no-edited-unit".to_owned(), clang_ok);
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
    let verdict = get_str(&report, "verdict").unwrap_or("?").to_owned();
    eprintln!("{tag}: verify verdict={verdict} clang_ok={clang_ok} report={report:?}");
    (verdict, clang_ok)
}

/// A wrong answer: verify accepts an image clang rejects.
fn zz_no_wrong(tag: &str, text: &str) {
    let (verdict, clang_ok) = zz_verify(tag, text);
    assert!(clang_ok || verdict != "verified", "{tag}: WRONG: verify {verdict}, clang rejects");
}

#[test]
fn zz_review_253_wrong_conflicting_operator_verify() {
    let src = format!(
        "namespace acme {{ template<class E> E operator&(E a, E) {{ return a; }} }}\n\
         {BITMASK_OPS}{BITMASK_MAIN}"
    );
    zz_no_wrong("conflict", &src);
}

#[test]
fn zz_review_253_wrong_constrained_operator_verify() {
    let src = format!(
        "namespace acme {{ template<class E> requires (sizeof(E) > 0) \
         int operator&(E, E) {{ return 7; }} }}\n{BITMASK_OPS}{BITMASK_MAIN}"
    );
    zz_no_wrong("constrained", &src);
}

/// Control, no macro and so no retry: the same conflict with the
/// using-declarations written in place.
#[test]
fn zz_review_253_control_conflicting_operator_without_macro() {
    let ops = BITMASK_OPS
        .replace("ENABLE(x)\n", "using ::legacy::detail::operator~; using ::legacy::detail::operator&;\n");
    let src = format!(
        "namespace acme {{ template<class E> E operator&(E a, E) {{ return a; }} }}\n{ops}{BITMASK_MAIN}"
    );
    zz_no_wrong("control-conflict", &src);
}

/// Control, no macro: the constrained destination overload.
#[test]
fn zz_review_253_control_constrained_operator_without_macro() {
    let ops = BITMASK_OPS
        .replace("ENABLE(x)\n", "using ::legacy::detail::operator~; using ::legacy::detail::operator&;\n");
    let src = format!(
        "namespace acme {{ template<class E> requires (sizeof(E) > 0) \
         int operator&(E, E) {{ return 7; }} }}\n{ops}{BITMASK_MAIN}"
    );
    zz_no_wrong("control-constrained", &src);
}
