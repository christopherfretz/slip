//! Review probes for WP-250's publication gate.
use super::*;

const RO_H: &str = "#pragma once
namespace legacy {
template <class T> struct Expected { T value; };
namespace remarks {
struct P { int v; };
Expected<P> make();
}
}
";

const DEFINITION: &str = "Expected<P> remarks::make() { return Expected<P>{P{3}}; }\n";

const API: &str = "#pragma once
namespace legacy {
namespace only_movers {
inline int mover() { return 2; }
}
namespace remarks {
inline int moved_remark() { return 4; }
}
}
";

const OTHER: &str = "#include \"api.h\"
int z() { return legacy::only_movers::mover() + legacy::remarks::moved_remark(); }
";

fn main_cpp() -> String {
    format!(
        "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
using namespace legacy::only_movers;
using namespace legacy::remarks;
{DEFINITION}int main() {{ return (::legacy::remarks::make().value.v == 3 && mover() == 2) ? 0 : 1; }}
"
    )
}

/// Runs `migrate run` over `files`; `tus` go in the compile database.
fn zz_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value, String) {
    let root = test_root(&format!("zz250-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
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
        ("--readonly", &dep),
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
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!("{summary:?}") };
    let gates: Vec<String> = rounds
        .iter()
        .map(|r| {
            format!(
                "stop={:?} publication={:?}",
                get_str(r, "stop_reason"),
                get_field(r, "publication")
            )
        })
        .collect();
    (patch_text, summary, gates.join("\n"))
}

/// A unit whose PRE-image does not parse sits beside the YAMLRemarkParser
/// reduction. The gate needs a bound pre-image for every selected observer;
/// without one it publishes unverified (`checked: false`). The rooted
/// respelling must still never reach the patch.
#[test]
fn zz_review250_unparsable_bystander_still_gates_the_rooted_declarator() {
    let main = main_cpp();
    let broken = "#include \"api.h\"\nint broken( { return legacy::only_movers::mover(); }\n";
    let (patch, summary, gates) = zz_run(
        "bystander",
        &[("dep/ro.h", RO_H), ("api.h", API), ("main.cpp", &main), ("other.cpp", OTHER), ("broken.cpp", broken)],
        &["main.cpp", "other.cpp", "broken.cpp"],
    );
    eprintln!("gates:\n{gates}\nstop={:?}", get_str(&summary, "stop_reason"));
    assert!(!patch.contains("> ::"), "rooted declarator published:\n{patch}\ngates:\n{gates}");
}

/// Control: the same files without the bystander (as the PR's own test).
#[test]
fn zz_review250_control_without_bystander() {
    let main = main_cpp();
    let (patch, summary, gates) = zz_run(
        "control",
        &[("dep/ro.h", RO_H), ("api.h", API), ("main.cpp", &main), ("other.cpp", OTHER)],
        &["main.cpp", "other.cpp"],
    );
    eprintln!("gates:\n{gates}\nstop={:?}\npatch:\n{patch}", get_str(&summary, "stop_reason"));
    assert!(!patch.contains("> ::"), "{patch}");
}
