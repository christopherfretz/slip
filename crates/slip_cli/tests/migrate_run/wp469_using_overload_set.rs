//! WP-469 (`spec/migrate.md` §11.5): a using-declarator that names an
//! overload set is respelled with no key. Which members the set has depends
//! on what each reader included, so a key (the target one reader saw) would
//! fail its spelling obligation in another reader; the digest comparison
//! carries what the set denotes instead. A using-declaration whose set really
//! changes is still refused and pinned, and the final verify holds.
use super::*;

struct HarnessRun {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
    report: Value,
}

impl HarnessRun {
    fn rounds(&self) -> &[Value] {
        get_field(&self.summary, "rounds").and_then(Value::as_array).unwrap()
    }

    fn pins_added(&self) -> u64 {
        self.rounds().iter().filter_map(|r| get_u64(r, "pins_added")).sum()
    }

    /// The final verify verified every observer, nothing failed the run and
    /// no spelling obligation failed.
    fn assert_final_verified(&self, tag: &str) {
        wp343_verified(tag, &self.report, &self.patch);
        assert_eq!(get_field(&self.report, "run_wide_failure"), Some(&Value::Bool(false)));
        let spellings = get_field(&self.report, "spellings").unwrap();
        let failed = get_field(spellings, "failed").and_then(Value::as_array);
        assert!(failed.is_none_or(<[Value]>::is_empty), "{tag}: {spellings:?}");
    }

    /// The spelling obligations of the published overlay that fall in the
    /// first occurrence of `line` in the post-image of `file`, and the line's
    /// offset there.
    fn obligations_in(&self, file: &str, line: &str) -> usize {
        let overlay = Digest::from_hex(get_str(&self.summary, "overlay").unwrap()).unwrap();
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let bytes = store.read_object(Object::Overlay, &overlay).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        let suffix = format!("/{file}");
        let index = overlay.files.iter().position(|f| f.path.ends_with(suffix.as_bytes())).unwrap();
        let post = store.read_blob(&overlay.files[index].post.content).unwrap().unwrap();
        let post = String::from_utf8(post).unwrap();
        let lo = post.find(line).unwrap_or_else(|| panic!("no `{line}` in {file}:\n{post}"));
        let hi = lo + line.len();
        overlay
            .spellings
            .iter()
            .filter(|o| o.file == index as u64 && o.lo as usize >= lo && o.hi as usize <= hi)
            .count()
    }
}

/// [`ONE_PASS`] of a run that names `--closed-world` itself.
const SEARCH: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];

/// `slip migrate run` over `files` (`readonly` read-only, the rest owned),
/// then the final verify of its image as the harness runs it. A run that
/// publishes nothing has no final verify: its report is null.
fn harness_run(
    tag: &str,
    files: &[(&str, &str)],
    readonly: &[&str],
    units: &[&str],
    options: &[&str],
) -> HarnessRun {
    let root = test_root(tag);
    let mut scope = Vec::new();
    for (name, text) in files {
        fs::write(root.join(name), text).unwrap();
        let flag = if readonly.contains(name) { "--readonly" } else { "--owned" };
        scope.extend([OsString::from(flag), root.join(name).into()]);
    }
    let policy = root.join("policy");
    fs::write(&policy, "").unwrap();
    let cdb = write_cdb(&root, oracle::oracle().as_command_word(), units);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(&["--closed-world", "--placement-assumptions"]));
    args.extend(scope.iter().cloned());
    for (flag, path) in [
        ("--db", cdb.clone()),
        ("--policy", policy),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared.decl")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    args.extend(one_pass(options));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    if get_str(&summary, "overlay").is_none() {
        return HarnessRun { root, summary, patch, report: Value::Null };
    }

    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    args.extend([OsString::from("--db"), cdb.into()]);
    args.extend([OsString::from("--store"), verify_store.clone().into()]);
    args.extend(scope);
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let overlay = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    wp343_publish_overlay(&root.join("store"), &verify_store, &overlay);
    let Some(Value::Array(observers)) = get_field(&summary, "units") else {
        panic!("{tag}: units")
    };
    let ids: Vec<_> = observers.iter().map(|u| get_str(u, "observer").unwrap()).collect();
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let report_path = root.join("verify-report.json");
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), overlay.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store),
        ("--declared", root.join("declared.decl")),
        ("--harness-selection", selection),
        ("--report", report_path.clone()),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    let report = json::parse(&fs::read(&report_path).unwrap()).unwrap();
    HarnessRun { root, summary, patch, report }
}

/// The `Hashing.h` shape: a function template's `using ::legacy::hash_value;`
/// names an overload set (a template here, a non-template overload for
/// `APInt` in `apint.h`), and the call after it finds the overload by the
/// argument's type. A reader that does not include `apint.h` sees one target
/// of the set, the template.
const HASHING: &str = "#pragma once\nnamespace legacy {\n\
    class hash_code {\npublic:\n  unsigned long v;\n  hash_code(unsigned long x) : v(x) {}\n};\n\
    template <typename T> hash_code hash_value(const T *ptr);\n\
    namespace detail {\n\
    template <typename T> unsigned long get_hashable_data(const T &value) {\n\
      using ::legacy::hash_value;\n  return hash_value(value).v;\n}\n\
    } // namespace detail\n\
    template <typename T> unsigned long hash_combine(const T &v) {\n\
      return detail::get_hashable_data(v);\n}\n\
    template <typename T> hash_code hash_value(const T *ptr) {\n\
      return hash_code(static_cast<unsigned long>(sizeof(ptr)));\n}\n\
    } // namespace legacy\n";

const APINT: &str = "#pragma once\nnamespace legacy {\nclass hash_code;\n\
    class APInt {\npublic:\n  int v;\n};\nhash_code hash_value(const APInt &);\n\
    } // namespace legacy\n";

const HASHING_B: &str = "#include \"hashing.h\"\nunsigned long use_b() {\n  int i = 0;\n\
    const int *p = &i;\n  return legacy::hash_combine(p);\n}\n";

/// Every overload moves (the `APInt` one is defined in an owned file), but
/// the readers see different sets at the using-declaration (b.cpp the
/// template alone, a.cpp both). The declaration names the set, so its anchor
/// takes no key: the run writes `using ::acme::hash_value;` with no
/// obligation on it, and the final verify verifies with no failed obligation.
/// Keyed by the target each reader saw, the site carried two obligations on
/// one range, each failed by the other reader (`denotes_other`), and the
/// final verify failed the run.
#[test]
fn wp469_a_using_declaration_of_an_overload_set_is_spelled_without_a_key() {
    let a = "#include \"apint.h\"\n#include \"hashing.h\"\nnamespace legacy {\n\
             hash_code hash_value(const APInt &a) { return hash_code(static_cast<unsigned long>(a.v)); }\n\
             } // namespace legacy\nunsigned long use_a() {\n  legacy::APInt x{1};\n\
             return legacy::hash_combine(x);\n}\n";
    let files = [("apint.h", APINT), ("hashing.h", HASHING), ("a.cpp", a), ("b.cpp", HASHING_B)];
    let tag = "wp469-overload-set";
    let run = harness_run(tag, &files, &[], &["a.cpp", "b.cpp"], &SEARCH);
    let moved = run
        .patch
        .lines()
        .any(|l| l.strip_prefix('+').map(str::trim) == Some("using ::acme::hash_value;"));
    assert!(moved, "{tag}: {}", run.patch);
    assert_eq!(run.obligations_in("hashing.h", "using ::acme::hash_value;"), 0, "{tag}");
    run.assert_final_verified(tag);
}

/// The twin whose set really changes: the `APInt` overload is declared in a
/// read-only header, so it stays in `legacy` while the template moves. The
/// using-declarator's found declarations are on two sides (a split), so the
/// site is refused and its movers pinned (`found_split`),
/// `using ::legacy::hash_value;` is never respelled to the new root, and the
/// final image verifies.
#[test]
fn wp469_a_using_declaration_whose_set_changes_is_still_refused() {
    let a = "#include \"apint.h\"\n#include \"hashing.h\"\nunsigned long use_a() {\n\
             legacy::APInt x{1};\n  return legacy::hash_combine(x);\n}\n";
    let files = [("apint.h", APINT), ("hashing.h", HASHING), ("a.cpp", a), ("b.cpp", HASHING_B)];
    let tag = "wp469-set-changes";
    let run = harness_run(tag, &files, &["apint.h"], &["a.cpp", "b.cpp"], &[ORDINARY]);
    assert!(run.pins_added() > 0, "{tag}: {:?}", run.summary);
    let census = get_field(&run.summary, "stayer_census").unwrap();
    let split = get_field(census, "pinned_by_class").and_then(|m| get_u64(m, "found_split"));
    assert!(split.is_some_and(|n| n >= 1), "{tag}: {census:?}");
    assert!(!run.patch.contains("using ::acme::hash_value;"), "{tag}: {}", run.patch);
    if run.report != Value::Null {
        run.assert_final_verified(tag);
    }
}

/// A using-declaration of one class keeps its keyed anchor: the respelled
/// `using ::acme::Code;` carries a spelling obligation, which passes.
#[test]
fn wp469_a_using_declaration_of_one_class_keeps_its_key() {
    let h = "#pragma once\nnamespace legacy {\nstruct Code {\n  int v = 1;\n};\n\
             namespace detail {\nusing ::legacy::Code;\ninline int read() {\n  Code c;\n\
             return c.v;\n}\n} // namespace detail\n} // namespace legacy\n";
    let a = "#include \"code.h\"\nint use_a() { return legacy::detail::read(); }\n";
    let files = [("code.h", h), ("a.cpp", a)];
    let tag = "wp469-one-class";
    let run = harness_run(tag, &files, &[], &["a.cpp"], &SEARCH);
    assert!(run.patch.contains("\n+using ::acme::Code;\n"), "{tag}: {}", run.patch);
    assert_eq!(run.obligations_in("code.h", "using ::acme::Code;"), 1, "{tag}");
    run.assert_final_verified(tag);
}
