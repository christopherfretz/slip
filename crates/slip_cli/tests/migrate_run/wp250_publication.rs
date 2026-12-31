//! WP-250: a stop publishes only an image verify has read. A unit whose
//! post-image does not parse never reaches `final.patch`: the run ends with
//! `conflicts` and names it.
use super::*;

/// Reduced from `lib/Remarks/YAMLRemarkParser.cpp`: an out-of-line
/// definition whose return type ends in a template argument list, reached
/// through `using namespace` directives that one of the moves retargets.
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

fn run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let root = test_root(&format!("wp250-{tag}"));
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
    args.extend(one_pass(&[]));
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
    let patch_text = fs::read_to_string(&patch).unwrap();
    wp343_compile_image(tag, &src, &vfs, tus, &patch_text);
    (patch_text, json::parse(&fs::read(&summary).unwrap()).unwrap())
}

fn gates(summary: &Value) -> Vec<&Value> {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    rounds.iter().filter_map(|round| get_field(round, "publication")).collect()
}

fn rejected_mains(gate: &Value) -> Vec<String> {
    let Some(Value::Array(rows)) = get_field(gate, "rejected") else { panic!("{gate:?}") };
    rows.iter().map(|row| get_str(row, "main").unwrap().to_owned()).collect()
}

#[test]
fn wp250_rooted_declarator_that_does_not_parse_never_reaches_the_patch() {
    // `using namespace legacy::only_movers` is retargeted, so the retained
    // declarator `remarks::make` has no projection. Rooting it would write
    // `Expected<P> ::legacy::remarks::make()`, which continues the return
    // type's nested-name and does not parse. WP-252: the rooted spelling is
    // written only with Kiln's exact-site proof, which Kiln does not give
    // here, so the definition keeps its written spelling (it still names the
    // retained entity) and the image the gate reads already parses: no gate
    // has to reject anything. `other.cpp` still moves.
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
    let main = format!(
        "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
using namespace legacy::only_movers;
using namespace legacy::remarks;
{DEFINITION}int main() {{ return (::legacy::remarks::make().value.v == 3 && mover() == 2) ? 0 : 1; }}
"
    );
    let other = "#include \"api.h\"
int z() { return legacy::only_movers::mover() + legacy::remarks::moved_remark(); }
";
    let (patch, summary) = run(
        "declarator",
        &[("dep/ro.h", RO_H), ("api.h", api), ("main.cpp", &main), ("other.cpp", other)],
        &["main.cpp", "other.cpp"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(!patch.contains("> ::"), "{patch}");
    assert!(!patch.contains(&format!("-{}", DEFINITION.trim_end())), "{patch}");
    assert!(patch.contains("acme::remarks::moved_remark()"), "{patch}");
    // The definition keeps its spelling: no line of it is removed, and no
    // site refuses.
    let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
    for round in rounds {
        let counts = get_field(round, "block_refusals");
        assert_eq!(counts, Some(&Value::Object(Vec::new())), "{round:?}");
    }
    // Every gate read the image and rejected nothing: no freeze.
    let gates = gates(&summary);
    assert!(!gates.is_empty(), "{summary:?}");
    for gate in gates {
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)), "{gate:?}");
        assert!(rejected_mains(gate).is_empty(), "{gate:?}");
        assert_eq!(get_u64(gate, "frozen_added"), Some(0), "{gate:?}");
    }
}

/// `main.cpp` reads `moved_remark` through a read-only header no edit can
/// requalify, so its post-image does not parse while the function moves.
/// `other.cpp` also moves `tools::tool`, which `main.cpp` never reads: it is
/// not published without the rest.
fn unparsable_reader() -> Vec<(&'static str, String)> {
    vec![
        ("dep/ro.h", RO_H.to_owned()),
        ("dep/use.h", "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n".to_owned()),
        (
            "api.h",
            "#pragma once\nnamespace legacy {\nnamespace remarks {\ninline int moved_remark() { return 4; }\n}\n}\n"
                .to_owned(),
        ),
        (
            "tools.h",
            "#pragma once\nnamespace legacy {\nnamespace tools {\ninline int tool() { return 2; }\n}\n}\n"
                .to_owned(),
        ),
        (
            "main.cpp",
            format!(
                "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
using namespace legacy::remarks;
#include \"dep/use.h\"
{DEFINITION}int main() {{ return (::legacy::remarks::make().value.v == 3 && use_it() == 4) ? 0 : 1; }}
"
            ),
        ),
        (
            "other.cpp",
            "#include \"api.h\"
#include \"tools.h\"
int z() { return legacy::tools::tool() + legacy::remarks::moved_remark(); }
"
            .to_owned(),
        ),
    ]
}

#[test]
fn wp250_a_reader_that_does_not_parse_ends_the_run_with_conflicts() {
    let files = unparsable_reader();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let causes = wp343_refused("wp250-unparsable", &files, &["main.cpp", "other.cpp"]);
    assert_eq!(causes, ["sema_ambiguous_reference dep/use.h:2"]);
}

/// The same reader beside a dependent call that only the judge can certify
/// (`m.cpp`, WP-438): nothing of `m.cpp` is published either.
#[test]
fn wp250_judged_image_with_an_unparsable_reader_is_not_published() {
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
    let reader = "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
using namespace legacy::only_movers;
using namespace legacy::remarks;
#include \"dep/use.h\"
int reader() { return (use_it() == 4 && mover() == 2) ? 0 : 1; }
int other() { return legacy::remarks::moved_remark(); }
";
    let use_h = "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n";
    let root = test_root("wp250-judged");
    let causes = wp438_judge::refused_once(
        &root,
        wp438_judge::SOURCE,
        "",
        &[("dep/ro.h", RO_H), ("dep/use.h", use_h), ("api.h", api), ("reader.cpp", reader)],
    );
    assert_eq!(causes, ["sema_ambiguous_reference dep/use.h:2"]);
}
