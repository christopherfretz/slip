//! Review probes (review-307): the unkeyed using-declarator anchor, end to end.
#![allow(dead_code)]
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
        // No obligation at all: the report has no `spellings`.
        let Some(spellings) = get_field(&self.report, "spellings") else { return };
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

/// `slip migrate run` over `files` (`readonly` read-only, the rest owned),
/// then the final verify of its image as the harness runs it. A run that
/// publishes nothing has no final verify: its report is null.
fn harness_run(tag: &str, files: &[(&str, &str)], readonly: &[&str], units: &[&str]) -> HarnessRun {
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

/// A respelled `using ::acme::<name>;` in the post-image.
fn respelled(run: &HarnessRun, line: &str) -> bool {
    run.patch.lines().any(|l| l.strip_prefix('+').map(str::trim) == Some(line))
}

fn found_split(run: &HarnessRun) -> u64 {
    get_field(&run.summary, "stayer_census")
        .and_then(|c| get_field(c, "pinned_by_class"))
        .and_then(|m| get_u64(m, "found_split"))
        .unwrap_or(0)
}

fn verdict(run: &HarnessRun) -> String {
    if run.report == Value::Null {
        return "no final verify (nothing published)".to_owned();
    }
    format!(
        "run_wide_failure={:?} verdict={:?}",
        get_field(&run.report, "run_wide_failure"),
        get_field(&run.report, "verdict")
    )
}

/// The split twin of the PR, with its final verify required to have run:
/// the PR's test checks the final verify only when one ran.
#[test]
fn zz_review307_split_twin_publishes_and_final_verify_runs() {
    let a = "#include \"apint.h\"\n#include \"hashing.h\"\nunsigned long use_a() {\n\
             legacy::APInt x{1};\n  return legacy::hash_combine(x);\n}\n";
    let files = [("apint.h", APINT), ("hashing.h", HASHING), ("a.cpp", a), ("b.cpp", HASHING_B)];
    let tag = "zz307-split-final";
    let run = harness_run(tag, &files, &["apint.h"], &["a.cpp", "b.cpp"]);
    eprintln!("{tag}: pins {} split {} {}", run.pins_added(), found_split(&run), verdict(&run));
    eprintln!(
        "{tag}: stop {:?} rounds {:?}",
        get_field(&run.summary, "stop_reason"),
        run.rounds()
            .iter()
            .map(|r| (
                get_field(r, "sites_by_reason"),
                get_field(r, "pins_added"),
                get_field(r, "stop")
            ))
            .collect::<Vec<_>>()
    );
    eprintln!("{tag}: patch:\n{}", run.patch);
    assert!(run.report != Value::Null, "{tag}: nothing published: {:?}", run.summary);
    run.assert_final_verified(tag);
}

/// A function template and a function of one name: the template moves, the
/// function is declared in a read-only header and stays. The
/// using-declaration cannot name the same set under the new root.
#[test]
fn zz_review307_template_vs_function_split_is_not_respelled() {
    let h = "#pragma once\nnamespace legacy {\ninline int f(int) { return 2; }\n}\n";
    let t = "#pragma once\n#include \"f.h\"\nnamespace legacy {\ntemplate <class T> int f(T) { return 1; }\n}\n\
             namespace client {\nusing legacy::f;\ninline int g() { return f(1); }\n}\n";
    let a = "#include \"t.h\"\nint use_a() { return client::g(); }\n";
    let files = [("f.h", h), ("t.h", t), ("a.cpp", a)];
    let tag = "zz307-tmpl-fn";
    let run = harness_run(tag, &files, &["f.h"], &["a.cpp"]);
    eprintln!("{tag}: pins {} split {} {}", run.pins_added(), found_split(&run), verdict(&run));
    eprintln!(
        "{tag}: stop {:?} rounds {:?}",
        get_field(&run.summary, "stop_reason"),
        run.rounds()
            .iter()
            .map(|r| (
                get_field(r, "sites_by_reason"),
                get_field(r, "pins_added"),
                get_field(r, "stop")
            ))
            .collect::<Vec<_>>()
    );
    eprintln!("{tag}: patch:\n{}", run.patch);
    assert!(!respelled(&run, "using ::acme::f;"), "{tag}: {}", run.patch);
    if run.report != Value::Null {
        run.assert_final_verified(tag);
    }
}

/// A class and a function of one name: the class is declared in a read-only
/// header and stays, the function moves. The type side keeps its
/// comparison: the using-declaration is not respelled.
#[test]
fn zz_review307_type_and_function_split_is_not_respelled() {
    let h = "#pragma once\nnamespace legacy {\nstruct N { int k = 6; };\n}\n";
    let t = "#pragma once\n#include \"n.h\"\nnamespace legacy {\ninline int N(int) { return 7; }\n}\n\
             namespace client {\nusing legacy::N;\ninline int g() { struct N n; return N(1) + n.k; }\n}\n";
    let a = "#include \"t.h\"\nint use_a() { return client::g(); }\n";
    let files = [("n.h", h), ("t.h", t), ("a.cpp", a)];
    let tag = "zz307-type-fn";
    let run = harness_run(tag, &files, &["n.h"], &["a.cpp"]);
    eprintln!("{tag}: pins {} split {} {}", run.pins_added(), found_split(&run), verdict(&run));
    eprintln!(
        "{tag}: stop {:?} rounds {:?}",
        get_field(&run.summary, "stop_reason"),
        run.rounds()
            .iter()
            .map(|r| (
                get_field(r, "sites_by_reason"),
                get_field(r, "pins_added"),
                get_field(r, "stop")
            ))
            .collect::<Vec<_>>()
    );
    eprintln!("{tag}: patch:\n{}", run.patch);
    assert!(!respelled(&run, "using ::acme::N;"), "{tag}: {}", run.patch);
    if run.report != Value::Null {
        run.assert_final_verified(tag);
    }
}

/// The new root already declares a same-named function (`acme::f(long)`,
/// owned, not moved). Respelling `using legacy::f;` to `using ::acme::f;`
/// would add it to the set and `f(1L)` would select it.
#[test]
fn zz_review307_new_root_same_named_function_is_not_accepted() {
    let n = "#pragma once\nnamespace acme {\ninline int f(long) { return 2; }\n}\n";
    let t = "#pragma once\n#include \"n.h\"\nnamespace legacy {\ninline int f(int) { return 1; }\n}\n\
             namespace client {\nusing legacy::f;\ninline int g() { return f(1L); }\n}\n";
    let a = "#include \"t.h\"\nint use_a() { return client::g() + acme::f(1L); }\n";
    let files = [("n.h", n), ("t.h", t), ("a.cpp", a)];
    let tag = "zz307-new-root-fn";
    let run = harness_run(tag, &files, &[], &["a.cpp"]);
    eprintln!("{tag}: pins {} split {} {}", run.pins_added(), found_split(&run), verdict(&run));
    eprintln!(
        "{tag}: stop {:?} rounds {:?}",
        get_field(&run.summary, "stop_reason"),
        run.rounds()
            .iter()
            .map(|r| (
                get_field(r, "sites_by_reason"),
                get_field(r, "pins_added"),
                get_field(r, "stop")
            ))
            .collect::<Vec<_>>()
    );
    eprintln!("{tag}: patch:\n{}", run.patch);
    assert!(!respelled(&run, "using ::acme::f;"), "{tag}: {}", run.patch);
    if run.report != Value::Null {
        run.assert_final_verified(tag);
    }
}

/// A using-declaration of an overload set inside a function template body
/// (block scope), every overload moving: respelled unkeyed, and the final
/// verify verifies.
#[test]
fn zz_review307_block_scope_set_in_template_moves() {
    let t = "#pragma once\nnamespace legacy {\ninline int h(int) { return 1; }\ninline int h(long) { return 2; }\n}\n\
             namespace client {\ntemplate <class T> int call(T t) {\n  using legacy::h;\n  return h(t);\n}\n}\n";
    let a = "#include \"t.h\"\nint use_a() { return client::call(1L) + client::call(1); }\n";
    let files = [("t.h", t), ("a.cpp", a)];
    let tag = "zz307-block-tmpl";
    let run = harness_run(tag, &files, &[], &["a.cpp"]);
    eprintln!("{tag}: pins {} split {} {}", run.pins_added(), found_split(&run), verdict(&run));
    eprintln!(
        "{tag}: stop {:?} rounds {:?}",
        get_field(&run.summary, "stop_reason"),
        run.rounds()
            .iter()
            .map(|r| (
                get_field(r, "sites_by_reason"),
                get_field(r, "pins_added"),
                get_field(r, "stop")
            ))
            .collect::<Vec<_>>()
    );
    eprintln!("{tag}: patch:\n{}", run.patch);
    assert!(respelled(&run, "using acme::h;"), "{tag}: {}", run.patch);
    assert_eq!(run.obligations_in("t.h", "using acme::h;"), 0, "{tag}");
    run.assert_final_verified(tag);
}

/// A hidden friend beside the set: `legacy::X`'s friend `f(X, long)` is
/// found only by ADL (a using-declaration can never name it), and
/// `using legacy::f;` names the free `f(X, int)`. Every file owned: the
/// using-declaration is respelled with no key and the call still selects the
/// friend; the final verify verifies.
#[test]
fn zz_review307_hidden_friend_beside_the_set_all_owned() {
    let t = "#pragma once\nnamespace legacy {\nstruct X {\n  friend int f(X, long) { return 2; }\n};\n\
             inline int f(X, int) { return 1; }\n}\n\
             namespace client {\nusing legacy::f;\ninline int g() { return f(legacy::X{}, 1L); }\n}\n";
    let a = "#include \"t.h\"\nint use_a() { return client::g(); }\n";
    let files = [("t.h", t), ("a.cpp", a)];
    let tag = "zz307-friend-owned";
    let run = harness_run(tag, &files, &[], &["a.cpp"]);
    eprintln!("{tag}: pins {} split {} {}", run.pins_added(), found_split(&run), verdict(&run));
    eprintln!("{tag}: stop {:?}", get_field(&run.summary, "stop_reason"));
    eprintln!("{tag}: patch:\n{}", run.patch);
    assert!(run.report != Value::Null, "{tag}: nothing published: {:?}", run.summary);
    run.assert_final_verified(tag);
}

/// The friend's class is declared in a read-only header and stays (with its
/// hidden friend); the free `f(X, int)` moves. Whatever is published must
/// verify.
#[test]
fn zz_review307_hidden_friend_class_stays() {
    let x = "#pragma once\nnamespace legacy {\nstruct X {\n  friend int f(X, long) { return 2; }\n};\n}\n";
    let t = "#pragma once\n#include \"x.h\"\nnamespace legacy {\ninline int f(X, int) { return 1; }\n}\n\
             namespace client {\nusing legacy::f;\ninline int g() { return f(legacy::X{}, 1L); }\n}\n";
    let a = "#include \"t.h\"\nint use_a() { return client::g(); }\n";
    let files = [("x.h", x), ("t.h", t), ("a.cpp", a)];
    let tag = "zz307-friend-stays";
    let run = harness_run(tag, &files, &["x.h"], &["a.cpp"]);
    eprintln!("{tag}: pins {} split {} {}", run.pins_added(), found_split(&run), verdict(&run));
    eprintln!("{tag}: stop {:?}", get_field(&run.summary, "stop_reason"));
    eprintln!("{tag}: patch:\n{}", run.patch);
    if run.report != Value::Null {
        run.assert_final_verified(tag);
    }
}
