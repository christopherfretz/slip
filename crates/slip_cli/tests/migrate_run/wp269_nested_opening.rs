//! WP-269 (`spec/migrate.md` §2.2 U1, WP-255): a translation-unit directive
//! whose lookups Kiln lists exactly, all of them finding movers, is retargeted
//! when the new root is open before it in every command. A moving member nested
//! below the nominee and declared before the directive (in Kiln's
//! translation-unit order) is that evidence: its opening `namespace legacy {
//! namespace ms {` is written `namespace acme { namespace ms {`. A nested
//! opening that comes after the directive, or that only a conditional arm some
//! command does not take holds, is not, and the directive is refused as before.
use super::*;

/// The nested movers, declared before any directive that includes this header.
const NESTED: &str = "#pragma once\nnamespace legacy {\nnamespace ms {\n\
    struct Node {\n  int toString() const;\n};\n\
    struct Leaf : Node {\n  int value() const;\n};\n\
    } // namespace ms\n} // namespace legacy\n";

/// The directives, then the movers' definitions found through them.
const DEFS: &str = "#include \"own.h\"\n\nusing namespace legacy;\nusing namespace ms;\n\n\
    int Node::toString() const { return 1; }\n\
    int Leaf::value() const { return toString() + 1; }\n";

/// The nested movers declared after the directives, then their definitions.
const LATE: &str = "#include \"own.h\"\n\nusing namespace legacy;\nusing namespace ms;\n\n\
    namespace legacy {\nnamespace ms {\nstruct Node {\n  int toString() const;\n};\n\
    } // namespace ms\n} // namespace legacy\n\n\
    int Node::toString() const { return 1; }\n";

/// An empty opening of `legacy::ms` before the directives, with `extra` inside
/// `legacy` after it.
fn empty_opening(extra: &str) -> String {
    format!("#pragma once\nnamespace legacy {{\nnamespace ms {{}}\n{extra}}} // namespace legacy\n")
}

/// The round's count of `directive_visibility_unknown` refusals.
fn visibility_refusals(round: &Value) -> Option<u64> {
    get_u64(get_field(round, "block_refusals")?, "directive_visibility_unknown")
}

fn rounds(summary: &Value) -> &[Value] {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    rounds
}

/// The `ms_demangle` shape: the nested movers' opening precedes the directive and
/// nothing of `legacy` is declared directly before it. Kiln's witnesses find
/// only movers, so `using namespace legacy;` names `acme`, everything moves in
/// one round, Clang accepts the image and verify accepts it.
#[test]
fn wp269_nested_mover_opening_before_the_directive_retargets() {
    let tag = "wp269-nested-before";
    let (patch, report, summary) =
        wp343_run_summary(tag, &[("own.h", NESTED), ("a.cpp", DEFS)], &["a.cpp"]);
    assert!(patch.contains("\n-using namespace legacy;\n+using namespace acme;\n"), "{patch}");
    assert!(patch.contains("\n-namespace legacy {\n+namespace acme {\n"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = rounds(&summary);
    assert_eq!(rounds.len(), 1, "{summary:?}");
    assert_eq!(visibility_refusals(&rounds[0]), None, "{summary:?}");
    wp343_verified(tag, &report, &patch);
}

/// Runs `migrate run` with one command per `(tu, flag)` and returns the summary
/// and the patch: the refusal cases need no image.
fn run_flagged(tag: &str, files: &[(&str, &str)], tus: &[(&str, &str)]) -> (Value, String) {
    let root = test_root(&format!("wp269-{tag}"));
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
    let (patch, summary) = (root.join("final.patch"), root.join("summary.json"));
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &root.join("store")),
        ("--patch", &patch),
        ("--vfs", &root.join("vfs.json")),
        ("--declared", &root.join("declared.decl")),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    (summary, fs::read_to_string(&patch).unwrap_or_default())
}

/// The first round refuses the directive, and no round retargets it.
fn refused(tag: &str, summary: &Value, patch: &str) {
    let rounds = rounds(summary);
    assert_eq!(visibility_refusals(&rounds[0]), Some(1), "{tag}: {summary:?}");
    assert!(!patch.contains("+using namespace acme;"), "{tag}: {patch}");
}

/// NEGATIVE (b): the only opening of `legacy::ms` before the directives is
/// empty; the nested mover's opening comes after them. The new root is not
/// shown open at the directive, so it is refused.
#[test]
fn wp269_nested_mover_opening_after_the_directive_is_refused() {
    let tag = "nested-after";
    let (summary, patch) =
        run_flagged(tag, &[("own.h", &empty_opening("")), ("a.cpp", LATE)], &[("a.cpp", "-w")]);
    refused(tag, &summary, &patch);
}

/// NEGATIVE (c): the nested mover declared before the directives is in an arm
/// no command takes. Kiln never declares it, so it is no evidence.
#[test]
fn wp269_nested_mover_opening_in_a_dead_arm_is_refused() {
    let tag = "nested-dead-arm";
    let arm =
        "#if 0\nnamespace ms {\nstruct Early {\n  int f() const;\n};\n} // namespace ms\n#endif\n";
    let (summary, patch) =
        run_flagged(tag, &[("own.h", &empty_opening(arm)), ("a.cpp", LATE)], &[("a.cpp", "-w")]);
    refused(tag, &summary, &patch);
}

/// NEGATIVE (c): one directive in a header, read by two commands. The nested
/// mover declared before it is in an arm only the first command (`-DEARLY`)
/// takes, so the second has no evidence that the new root is open there.
#[test]
fn wp269_nested_mover_opening_in_a_command_varying_arm_is_refused() {
    let tag = "nested-varying-arm";
    let arm = "#ifdef EARLY\nnamespace ms {\nstruct Early {\n  int f() const;\n};\n} // namespace ms\n#endif\n";
    let dir = "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace ms;\n";
    let nodes = "#pragma once\nnamespace legacy {\nnamespace ms {\nstruct Node {\n  int toString() const;\n};\n\
        } // namespace ms\n} // namespace legacy\n";
    let a = "#include \"dir.h\"\n#include \"nodes.h\"\n\n\
        int Node::toString() const { return 1; }\n\
        #ifdef EARLY\nint Early::f() const { return 2; }\n#endif\n";
    let b = "#include \"dir.h\"\n#include \"nodes.h\"\n\nint use() { return Node().toString(); }\n";
    let files = [
        ("own.h", empty_opening(arm)),
        ("dir.h", dir.into()),
        ("nodes.h", nodes.into()),
        ("a.cpp", a.into()),
        ("b.cpp", b.into()),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let (summary, patch) = run_flagged(tag, &files, &[("a.cpp", "-DEARLY"), ("b.cpp", "-UEARLY")]);
    refused(tag, &summary, &patch);
}

/// NEGATIVE (a): one directive in a header, read by two commands. The first
/// declares the nested mover before it; the second only a nested member that
/// stays, whose opening the plan leaves in `legacy`. The second has no opening
/// of the new root before the directive, so it is refused.
#[test]
fn wp269_nested_stayer_opening_is_no_evidence() {
    let tag = "nested-stayer";
    let stayer = "#pragma once\nnamespace legacy {\nnamespace st {\nint stays();\n}\n}\n";
    let own = "#pragma once\nnamespace legacy {\nnamespace ms {\nstruct Node {\n  int toString() const;\n};\n\
        } // namespace ms\n} // namespace legacy\n";
    let a =
        "#include \"own.h\"\n#include \"dir.h\"\n\nint ms::Node::toString() const { return 1; }\n";
    let b = "#include \"dep/st.h\"\n#include \"dir.h\"\n#include \"own.h\"\n\n\
        int use() { return ms::Node().toString(); }\n";
    let files = [
        ("dep/st.h", stayer),
        ("own.h", own),
        ("dir.h", "#pragma once\nusing namespace legacy;\n"),
        ("a.cpp", a),
        ("b.cpp", b),
    ];
    let (summary, patch) = run_flagged(tag, &files, &[("a.cpp", "-w"), ("b.cpp", "-w")]);
    refused(tag, &summary, &patch);
}
