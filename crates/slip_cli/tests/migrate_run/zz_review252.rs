//! Review probes for the rooted-declarator proof change: retained function
//! declarators that need a new leading `::` while a using-directive is paired.
use super::*;

const RO_H: &str = "#pragma once
namespace legacy {
template <class T> struct Expected { T value; };
namespace remarks {
struct P { int v; };
Expected<int> make();
int count();
}
}
";

const API_H: &str = "#pragma once
namespace legacy {
namespace remarks {
inline int moved_remark() { return 4; }
}
}
";

fn zz_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let root = test_root(&format!("zz252-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let policy = root.join("policy.txt");
    fs::write(&policy, "").unwrap();
    let (patch, vfs, summary) =
        (root.join("final.patch"), root.join("vfs.json"), root.join("summary.json"));
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &root.join("declared.decl")),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap();
    wp343_compile_image(tag, &src, &vfs, tus, &patch_text);
    (patch_text, json::parse(&fs::read(&summary).unwrap()).unwrap())
}

fn pin_none(summary: &Value) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { return 0 };
    rounds.iter().filter_map(|r| get_u64(r, "pin_none_files")).sum()
}

fn probe(tag: &str, definition: &str, use_it: &str) -> (String, Value) {
    let main = format!(
        "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
{definition}int main() {{ return ({use_it} && remarks::moved_remark() == 4) ? 0 : 1; }}
"
    );
    let other = "#include \"api.h\"
int z() { return legacy::remarks::moved_remark(); }
";
    let (patch, summary) = zz_run(
        tag,
        &[("dep/ro.h", RO_H), ("api.h", API_H), ("main.cpp", &main), ("other.cpp", other)],
        &["main.cpp", "other.cpp"],
    );
    eprintln!("== {tag}\n{patch}\n{summary:?}");
    assert!(!patch.contains("> ::"), "{tag}: {patch}");
    assert_eq!(pin_none(&summary), 0, "{tag}: {summary:?}");
    assert_ne!(get_str(&summary, "stop_reason"), Some("pin_none"), "{tag}: {summary:?}");
    (patch, summary)
}

/// A retained declarator whose return type ends in `>` (would glue).
#[test]
fn zz252_paired_directive_glued_retained_declarator() {
    probe(
        "glued",
        "Expected<int> remarks::make() { return Expected<int>{3}; }\n",
        "::legacy::remarks::make().value == 3",
    );
}

/// The same with a keyword return type: `int ::legacy::remarks::count()` is
/// valid C++ (no glue). Does the retained definition still move nothing?
#[test]
fn zz252_paired_directive_keyword_retained_declarator() {
    let (patch, _) =
        probe("keyword", "int remarks::count() { return 7; }\n", "::legacy::remarks::count() == 7");
    assert!(patch.contains("acme::remarks::moved_remark"), "movement lost: {patch}");
}

/// A retargeted directive (`legacy::only_movers` moves whole) leaves the
/// retained declarator no projection, while `using namespace legacy` pairs
/// and makes the written `remarks::` ambiguous after the move. The rooted
/// spelling has no Kiln proof here: the site must refuse with pins (or keep
/// a spelling that compiles), never `pin_none`, never a glued image.
#[test]
fn zz252_retarget_and_pair_retained_declarator() {
    let api = "#pragma once
namespace legacy {
namespace only_movers {
inline int mover() { return 2; }
}
namespace remarks {
inline int moved_remark() { return 4; }
}
}
";
    let main = "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
using namespace legacy::only_movers;
Expected<int> remarks::make() { return Expected<int>{3}; }
int main() { return (::legacy::remarks::make().value == 3 && mover() == 2 && remarks::moved_remark() == 4) ? 0 : 1; }
";
    let other = "#include \"api.h\"
int z() { return legacy::only_movers::mover() + legacy::remarks::moved_remark(); }
";
    let tag = "retarget";
    let (patch, summary) = zz_run(
        tag,
        &[("dep/ro.h", RO_H), ("api.h", api), ("main.cpp", main), ("other.cpp", other)],
        &["main.cpp", "other.cpp"],
    );
    eprintln!("== {tag}\n{patch}\n{summary:?}");
    assert!(!patch.contains("> ::"), "{tag}: {patch}");
    assert_eq!(pin_none(&summary), 0, "{tag}: {summary:?}");
    assert_ne!(get_str(&summary, "stop_reason"), Some("pin_none"), "{tag}: {summary:?}");
}
