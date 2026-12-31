//! WP-269: namespace openings written by a macro (the
//! `DEMANGLE_NAMESPACE_BEGIN` shape, `#define NS_BEGIN namespace legacy {
//! namespace it {`). Where every expansion of the macro opens the moving
//! namespace, a macro-written nested opening before a translation-unit
//! directive is evidence like a written one: the run cuts after the expansion,
//! leaves the `#define` alone, and the image verifies. Where the macro also
//! opens something else (another nesting, a member that stays, or another
//! namespace under a conditional definition), the opening is refused and no
//! image is written.
use super::*;

const CONFIG: &str =
    "#pragma once\n#define NS_BEGIN namespace legacy { namespace it {\n#define NS_END } }\n";

/// The movers, opened only through the macro (no direct member of `legacy`).
const OWN: &str = "#pragma once\n#include \"config.h\"\nNS_BEGIN\n\
    struct Node {\n  int toString() const;\n};\n\
    struct Leaf : Node {\n  int value() const;\n};\nNS_END\n";

/// The directives, then the movers' definitions found through them.
const DEFS: &str = "#include \"own.h\"\n\nusing namespace legacy;\nusing namespace it;\n\n\
    int Node::toString() const { return 1; }\n\
    int Leaf::value() const { return toString() + 1; }\n";

fn rounds(summary: &Value) -> &[Value] {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    rounds
}

/// The round's count of block refusals of `code`.
fn refusals(round: &Value, code: &str) -> Option<u64> {
    get_u64(get_field(round, "block_refusals")?, code)
}

/// One run ends with nothing left to move, no image is written, and so none is
/// verified.
fn moves_nothing(tag: &str, summary: &Value, patch: &str, report: &Value) {
    assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"), "{tag}: {summary:?}");
    assert!(patch.trim().is_empty(), "{tag}: an image was written:\n{patch}");
    assert_eq!(report, &Value::Null, "{tag}: verify ran on no image");
}

/// The first round refuses the macro-written opening with `code`, the run ends
/// with nothing left to move, and no image is written.
fn refused_without_image(tag: &str, summary: &Value, patch: &str, code: &str) {
    let rounds = rounds(summary);
    assert_eq!(refusals(&rounds[0], code), Some(1), "{tag}: {summary:?}");
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    assert!(patch.trim().is_empty(), "{tag}: an image was written:\n{patch}");
}

/// The `DEMANGLE_NAMESPACE_BEGIN` shape: the only opening of `legacy` before the
/// directive is macro-written and nested. The directive names `acme`, the
/// `#define` is not edited, and verify accepts.
#[test]
fn wp269_macro_nested_opening_before_the_directive_retargets() {
    let tag = "wp269-macro-before";
    let (patch, report, summary) = wp343_run_summary(
        tag,
        &[("config.h", CONFIG), ("own.h", OWN), ("a.cpp", DEFS)],
        &["a.cpp"],
    );
    assert!(patch.contains("\n-using namespace legacy;\n+using namespace acme;\n"), "{patch}");
    assert!(!patch.contains("-#define"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    wp343_verified(tag, &report, &patch);
}

/// The macro also expands inside another namespace in a second command
/// (`namespace outer { NS_BEGIN ... NS_END }` opens `outer::legacy::it`, which
/// does not move): the expansion is not cut and nothing is
/// written, so `outer::legacy::it` is never renamed.
#[test]
fn wp269_macro_also_opening_a_different_nesting_is_refused() {
    let tag = "wp269-macro-nesting";
    let b = "#include \"config.h\"\nnamespace outer {\nNS_BEGIN\nint local();\nNS_END\n}\n\
        int outer::legacy::it::local() { return 3; }\n\
        int use_outer() { return outer::legacy::it::local(); }\n";
    let (patch, report, summary) = wp343_run_edited(
        tag,
        &[("config.h", CONFIG), ("own.h", OWN), ("a.cpp", DEFS), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        false,
    );
    moves_nothing(tag, &summary, &patch, &report);
}

/// A read-only header expands the macro for a member that stays, and is
/// included before the directive: the opening is not cut and no image is written.
#[test]
fn wp269_macro_expanded_for_a_staying_member_is_refused() {
    let tag = "wp269-macro-stayer";
    let dep = "#pragma once\n#include \"config.h\"\nNS_BEGIN\nint stays();\nNS_END\n";
    let a = "#include \"dep/st.h\"\n#include \"own.h\"\n\nusing namespace legacy;\nusing namespace it;\n\n\
        int Node::toString() const { return 1; }\n\
        int Leaf::value() const { return toString() + stays(); }\n";
    let (patch, report, summary) = wp343_run_edited(
        tag,
        &[("config.h", CONFIG), ("own.h", OWN), ("dep/st.h", dep), ("a.cpp", a)],
        &["a.cpp"],
        false,
    );
    moves_nothing(tag, &summary, &patch, &report);
}

/// Runs `migrate run` with one command per `(tu, flag)` over `files` (`dep/` is
/// read-only) and returns the summary and the patch.
fn run_cmds(tag: &str, files: &[(&str, &str)], tus: &[(&str, &str)]) -> (Value, String) {
    let root = test_root(tag);
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let (dir, cc) = (src.to_string_lossy(), oracle::oracle().as_command_word().to_string_lossy());
    let entries: Vec<String> = tus
        .iter()
        .map(|(tu, flag)| {
            format!(
                "  {{\"directory\": \"{dir}\", \"file\": \"{dir}/{tu}\", \"arguments\": \
                 [\"{cc}\", \"-std=c++20\", \"{flag}\", \"-I{dir}\", \"-c\", \"{dir}/{tu}\"]}}"
            )
        })
        .collect();
    let cdb = src.join("compile_commands.json");
    fs::write(&cdb, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    let (patch, summary, vfs) =
        (root.join("final.patch"), root.join("summary.json"), root.join("vfs.json"));
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &root.join("store")),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &root.join("declared.decl")),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(one_pass(&[ORDINARY]));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    (summary, fs::read_to_string(&patch).unwrap_or_default())
}

/// A conditional definition: under `-DALT` the macro opens `other::it` (another
/// build of the same header), under `-UALT` it opens `legacy::it`. A cut after
/// the expansion in `own.h` would move `other::it`'s members too, so the
/// opening is refused (`include_split`) and no image is written.
#[test]
fn wp269_conditional_macro_definition_is_refused() {
    let tag = "wp269-macro-cond-def";
    let config = "#pragma once\n#ifdef ALT\n#define NS_BEGIN namespace other { namespace it {\n\
        #else\n#define NS_BEGIN namespace legacy { namespace it {\n#endif\n#define NS_END } }\n";
    let b = "#include \"own.h\"\nint other::it::Node::toString() const { return 2; }\n\
        int use_b() { return other::it::Node().toString(); }\n";
    let (summary, patch) = run_cmds(
        tag,
        &[("config.h", config), ("own.h", OWN), ("a.cpp", DEFS), ("b.cpp", b)],
        &[("a.cpp", "-UALT"), ("b.cpp", "-DALT")],
    );
    refused_without_image(tag, &summary, &patch, "include_split");
}
