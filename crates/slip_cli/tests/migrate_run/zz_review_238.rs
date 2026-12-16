//! Review probes for the moving-declarator deferral and split-session
//! certification: every image must compile, run, and pass strict verify.
use super::*;

const BASE_RO: &str = "#pragma once
namespace legacy {
int dep_anchor();
}
";

const REOPEN: &str = "#define REOPEN_SEQ(T) \\
  namespace legacy { namespace yaml { \\
    template <> struct Seq<T> { static int tag() { return 1; } }; \\
  } }
";

fn zz_run(tag: &str, files: &[(&str, &str)], tus: &[&str], policy_text: &str) -> (String, Value, Value) {
    let root = test_root(&format!("zz238-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let policy = root.join("policy.txt");
    fs::write(&policy, policy_text).unwrap();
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
        ("--policy", &policy),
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
    eprintln!("=== {tag} patch ===\n{patch_text}");
    let summary_v = json::parse(&fs::read(&summary).unwrap()).unwrap();
    eprintln!(
        "=== {tag}: stop {:?} rounds_run {:?} pins_added {:?}",
        get_str(&summary_v, "stop_reason"),
        get_u64(&summary_v, "rounds_run"),
        get_u64(&summary_v, "pins_added")
    );
    if let Some(Value::Array(rounds)) = get_field(&summary_v, "rounds") {
        for (i, r) in rounds.iter().enumerate() {
            eprintln!("=== {tag}: round {i} lookup_retries {:?}", get_u64(r, "lookup_retries"));
        }
    }
    if patch_text.is_empty() {
        return (patch_text, Value::Null, summary_v);
    }
    wp343_compile_image(tag, &src, &vfs, tus, &patch_text);
    if let [main_tu] = tus {
        let pre_rc = clang_runs_fixture(&src.join(main_tu), &root.join("pre_bin"), None);
        let post_rc = clang_runs_fixture(&src.join(main_tu), &root.join("post_bin"), Some(&vfs));
        assert_eq!(pre_rc, 0, "{tag}: pre binary failed");
        assert_eq!(post_rc, 0, "{tag}: post binary failed\n{patch_text}");
    }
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
    let ov_hex = get_str(&summary_v, "overlay").expect("overlay produced");
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary_v, "units") else {
        panic!("{tag}: units");
    };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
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
    let report_v = json::parse(&fs::read(&report).unwrap()).unwrap();
    wp343_verified(tag, &report_v, &patch_text);
    (patch_text, report_v, summary_v)
}

/// A staying return type in front of a moving declarator: the rooted
/// spelling glues (`::legacy::yaml::Keep ::acme::...`).
#[test]
fn zz238_staying_return_type_before_moving_declarator() {
    let header = format!(
        "#pragma once
#include \"dep/base.h\"
namespace legacy {{
namespace yaml {{
struct Keep {{ int v; }};
struct IO {{
  int v;
  IO(int x);
  Keep k();
  Keep *kp();
}};
Keep make();
template <class T> struct Seq {{}};
}}
}}
{REOPEN}REOPEN_SEQ(int)
"
    );
    let cpp = "#include \"h.h\"
using namespace legacy;
yaml::IO::IO(int x) : v(x) {}
yaml::Keep yaml::IO::k() { return yaml::Keep{v}; }
yaml::Keep *yaml::IO::kp() { return nullptr; }
yaml::Keep yaml::make() { return yaml::Keep{2}; }
int main() {
  yaml::IO io(5);
  return (io.k().v == 5 && io.kp() == nullptr && yaml::make().v == 2 && yaml::Seq<int>::tag() == 1) ? 0 : 1;
}
";
    zz_run(
        "glue",
        &[("dep/base.h", BASE_RO), ("h.h", &header), ("m.cpp", cpp)],
        &["m.cpp"],
        "stay legacy::yaml::Keep\n",
    );
}

/// Nested class members and an explicit specialization of a member of a
/// class template, behind a refused macro opening.
#[test]
fn zz238_nested_class_and_member_specialization() {
    let header = format!(
        "#pragma once
#include \"dep/base.h\"
namespace legacy {{
namespace yaml {{
struct IO {{
  struct Inner {{ int v; Inner(); ~Inner(); int get(); }};
}};
template <class T> struct Box {{ int get() {{ return 0; }} }};
template <> int Box<int>::get();
template <class T> struct Seq {{}};
}}
}}
{REOPEN}REOPEN_SEQ(int)
"
    );
    let cpp = "#include \"h.h\"
using namespace legacy;
yaml::IO::Inner::Inner() : v(3) {}
yaml::IO::Inner::~Inner() {}
int yaml::IO::Inner::get() { return v; }
template <> int yaml::Box<int>::get() { return 7; }
int main() {
  yaml::IO::Inner i;
  yaml::Box<int> b;
  yaml::Box<long> c;
  return (i.get() == 3 && b.get() == 7 && c.get() == 0 && yaml::Seq<int>::tag() == 1) ? 0 : 1;
}
";
    zz_run("nested", &[("dep/base.h", BASE_RO), ("h.h", &header), ("m.cpp", cpp)], &["m.cpp"], "");
}

/// An inline namespace between the root and the class.
#[test]
fn zz238_inline_namespace_moving_declarator() {
    let header = format!(
        "#pragma once
#include \"dep/base.h\"
namespace legacy {{
inline namespace v1 {{
namespace yaml {{
struct IO {{ int v; void set(int x); }};
int free_fn();
}}
}}
namespace yaml {{ template <class T> struct Seq {{}}; }}
}}
{REOPEN}REOPEN_SEQ(int)
"
    );
    let cpp = "#include \"h.h\"
using namespace legacy;
void v1::yaml::IO::set(int x) { v = x; }
int v1::yaml::free_fn() { return 4; }
int main() {
  v1::yaml::IO io;
  io.set(4);
  return (io.v == v1::yaml::free_fn() && legacy::yaml::Seq<int>::tag() == 1) ? 0 : 1;
}
";
    zz_run("inline", &[("dep/base.h", BASE_RO), ("h.h", &header), ("m.cpp", cpp)], &["m.cpp"], "");
}

/// Two observers of one header where only one TU adds a second refused
/// macro opening: the readers disagree on the blocker set.
#[test]
fn zz238_two_tus_disagree_on_blockers() {
    let header = format!(
        "#pragma once
#include \"dep/base.h\"
namespace legacy {{
namespace yaml {{
struct IO {{ int v; void set(int x); int get(); }};
template <class T> struct Seq {{}};
}}
}}
{REOPEN}REOPEN_SEQ(int)
"
    );
    let a = "#include \"h.h\"
using namespace legacy;
void yaml::IO::set(int x) { v = x; }
int a_user() { return yaml::Seq<int>::tag(); }
";
    let b = "#include \"h.h\"
REOPEN_SEQ(char)
using namespace legacy;
int yaml::IO::get() { return v; }
int b_user() { return yaml::Seq<char>::tag(); }
";
    zz_run(
        "two-tu",
        &[("dep/base.h", BASE_RO), ("h.h", &header), ("a.cpp", a), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        "",
    );
}

/// A moving class whose out-of-line member is defined inside a reopening of
/// the namespace, plus one defined at file scope, in a wrapped file.
#[test]
fn zz238_wrapped_member_in_reopening_and_at_tu_scope() {
    let header = "#pragma once
namespace legacy {
namespace yaml {
struct Stayer { int stay(); };
struct IO { int v; void set(int x); int get(); };
}
}
";
    let cpp = "#include \"h.h\"
namespace legacy { namespace yaml {
int IO::get() { return v; }
} }
using namespace legacy;
void yaml::IO::set(int x) { v = x; }
int yaml::Stayer::stay() { return 1; }
int main() { yaml::IO io; io.set(2); yaml::Stayer s; return (io.get() == 2 && s.stay() == 1) ? 0 : 1; }
";
    zz_run("wrapped-reopen", &[("h.h", header), ("m.cpp", cpp)], &["m.cpp"], "stay legacy::yaml::Stayer\n");
}
