//! Review probes for the nested-opening package: macro-written openings
//! (`#define NS_BEGIN namespace legacy { namespace it {`, the
//! `DEMANGLE_NAMESPACE_BEGIN` shape) before a translation-unit directive, and
//! the attacks on such a macro: an expansion that opens a different nesting,
//! an expansion read only by a staying read-only header, and a conditional
//! definition that opens another namespace in one command.
use super::*;

const CONFIG: &str =
    "#pragma once\n#define NS_BEGIN namespace legacy { namespace it {\n#define NS_END } }\n";

/// The movers, opened only through the macro (no direct member of `legacy`).
const OWN: &str = "#pragma once\n#include \"config.h\"\nNS_BEGIN\n\
    struct Node {\n  int toString() const;\n};\n\
    struct Leaf : Node {\n  int value() const;\n};\nNS_END\n";

const DEFS: &str = "#include \"own.h\"\n\nusing namespace legacy;\nusing namespace it;\n\n\
    int Node::toString() const { return 1; }\n\
    int Leaf::value() const { return toString() + 1; }\n";

fn rounds(summary: &Value) -> &[Value] {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    rounds
}

fn show(tag: &str, summary: &Value, patch: &str, report: &Value) {
    eprintln!(
        "=== {tag}\nstop={:?} rounds={}\n",
        get_str(summary, "stop_reason"),
        rounds(summary).len()
    );
    for (i, r) in rounds(summary).iter().enumerate() {
        eprintln!("round {i}: block_refusals={:?}", get_field(r, "block_refusals"));
    }
    eprintln!("verify={:?}\n--- patch\n{patch}\n---", get_str(report, "verdict"));
}

/// The `DEMANGLE_NAMESPACE_BEGIN` shape: the only opening of `legacy` before the
/// directive is macro-written and nested. Expected (the PR's claim): retargets,
/// one round, refusal-free, Clang accepts, verify verifies, the #define is not edited.
#[test]
fn zz_review269_macro_nested_opening_before_the_directive() {
    let tag = "zz269-macro-before";
    let (patch, report, summary) = wp343_run_summary(
        tag,
        &[("config.h", CONFIG), ("own.h", OWN), ("a.cpp", DEFS)],
        &["a.cpp"],
    );
    show(tag, &summary, &patch, &report);
    assert!(patch.contains("\n-using namespace legacy;\n+using namespace acme;\n"), "{patch}");
    assert!(!patch.contains("-#define"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    wp343_verified(tag, &report, &patch);
}

/// The `MicrosoftDemangleNodes.cpp` shape: a plain nested forward declaration in
/// a sibling namespace, then the macro-written opening, then the directive.
#[test]
fn zz_review269_plain_then_macro_nested_before_the_directive() {
    let tag = "zz269-plain-macro";
    let nodes = "#pragma once\nnamespace legacy {\nnamespace it {\nclass Buf;\n}\n}\n\
        namespace legacy {\nnamespace ms {\nstruct M {\n  int f(it::Buf *) const;\n};\n}\n}\n";
    let defs = "#include \"nodes.h\"\n#include \"own.h\"\n\nusing namespace legacy;\nusing namespace ms;\n\n\
        int M::f(it::Buf *) const { return it::Node().toString(); }\n\
        int it::Node::toString() const { return 1; }\n";
    let own = "#pragma once\n#include \"config.h\"\nNS_BEGIN\nclass Buf { public: int x; };\n\
        struct Node {\n  int toString() const;\n};\nNS_END\n";
    let (patch, report, summary) = wp343_run_summary(
        tag,
        &[("config.h", CONFIG), ("nodes.h", nodes), ("own.h", own), ("a.cpp", defs)],
        &["a.cpp"],
    );
    show(tag, &summary, &patch, &report);
    assert!(!patch.contains("-#define"), "{patch}");
    wp343_verified(tag, &report, &patch);
}

/// Attack: the same macro also expands inside another namespace in a second
/// TU (`namespace outer { NS_BEGIN ... NS_END }` opens `outer::legacy::it`,
/// which must not move). Either the run refuses, or Clang and verify accept.
#[test]
fn zz_review269_macro_also_opens_a_different_nesting() {
    let tag = "zz269-macro-nesting";
    let b = "#include \"config.h\"\nnamespace outer {\nNS_BEGIN\nint local();\nNS_END\n}\n\
        int outer::legacy::it::local() { return 3; }\n\
        int use_outer() { return outer::legacy::it::local(); }\n";
    let (patch, report, summary) = wp343_run_edited(
        tag,
        &[("config.h", CONFIG), ("own.h", OWN), ("a.cpp", DEFS), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        false,
    );
    show(tag, &summary, &patch, &report);
    assert!(!patch.contains("-#define"), "{patch}");
    assert!(!patch.contains("outer::acme"), "{patch}");
    if report != Value::Null {
        wp343_verified(tag, &report, &patch);
    }
}

/// Attack: a read-only header expands the owned macro for a member that stays
/// (read-only), and is included before the directive. The nested sample then
/// holds a stayer, so the directive must not be retargeted on nested evidence.
#[test]
fn zz_review269_macro_also_opens_a_staying_member() {
    let tag = "zz269-macro-stayer";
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
    show(tag, &summary, &patch, &report);
    assert!(!patch.contains("-#define"), "{patch}");
    if report != Value::Null {
        wp343_verified(tag, &report, &patch);
    }
}

/// Runs `migrate run` with one command per `(tu, flag)`; then Clang on each
/// command through the image, and verify on the edited observers.
fn run_cmds(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[(&str, &str)],
) -> (Value, String, Vec<String>) {
    let root = test_root(&format!("zz269-{tag}"));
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
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let patch = fs::read_to_string(&patch).unwrap_or_default();
    let mut clang = Vec::new();
    if vfs.exists() && get_str(&summary, "overlay").is_some() {
        for (tu, flag) in tus {
            let output = oracle::oracle()
                .compile()
                .args(["-std=c++20", "-fsyntax-only", flag])
                .arg(format!("-I{}", src.display()))
                .arg("-ivfsoverlay")
                .arg(&vfs)
                .arg(src.join(tu))
                .output()
                .unwrap();
            clang.push(format!(
                "{tu} {flag}: {} {}",
                output.status.success(),
                String::from_utf8_lossy(&output.stderr)
            ));
        }
    }
    (summary, patch, clang)
}

/// Attack: a conditional definition. Under `-DALT` the macro opens
/// `other::it` (the other build of the same header); under `-UALT` it opens
/// `legacy::it`. A cut written after the expansion in `own.h` would move
/// `other::it`'s members too. Expect refusal, or every command compiles.
#[test]
fn zz_review269_conditional_macro_definition() {
    let tag = "cond-def";
    let config = "#pragma once\n#ifdef ALT\n#define NS_BEGIN namespace other { namespace it {\n\
        #else\n#define NS_BEGIN namespace legacy { namespace it {\n#endif\n#define NS_END } }\n";
    let b = "#include \"own.h\"\nint other::it::Node::toString() const { return 2; }\n\
        int use_b() { return other::it::Node().toString(); }\n";
    let (summary, patch, clang) = run_cmds(
        tag,
        &[("config.h", config), ("own.h", OWN), ("a.cpp", DEFS), ("b.cpp", b)],
        &[("a.cpp", "-UALT"), ("b.cpp", "-DALT")],
    );
    eprintln!("=== {tag} stop={:?}\n{patch}\n{clang:#?}", get_str(&summary, "stop_reason"));
    for r in rounds(&summary) {
        eprintln!("block_refusals={:?}", get_field(r, "block_refusals"));
    }
    assert!(!patch.contains("-#define"), "{patch}");
    for c in &clang {
        assert!(c.contains(": true "), "{tag}: {c}\n{patch}");
    }
}

/// The `ItaniumDemangle.cpp` shape in the lib-support slice: a direct member of
/// `legacy` (Demangle.h), the macro-opened nested block, then `using namespace
/// legacy; using namespace legacy::it;` and qualified out-of-class definitions
/// `it::FloatData<float>::spec` / `it::parse_discriminator` at file scope.
/// In the slice these four sites are `declarator_placement_unknown`, they stay,
/// and the macro block then refuses `macro_body` pinning every other member.
#[test]
fn zz_review269_itanium_cpp_qualified_definitions() {
    let own = "#pragma once\n#include \"config.h\"\nNS_BEGIN\n\
        template <class F> struct FloatData;\n\
        template <> struct FloatData<float> {\n  static constexpr const char *spec = \"%af\";\n};\n\
        const char *parse_discriminator(const char *first, const char *last);\n\
        struct Node {\n  int toString() const;\n};\nNS_END\n";
    let api = "#pragma once\nnamespace legacy {\nint itaniumDemangle(const char *);\n}\n";
    for (tag, dir2) in [
        ("qualified-nominee", "using namespace legacy::it;"),
        ("nested-nominee", "using namespace it;"),
    ] {
        let a = format!(
            "#include \"api.h\"\n#include \"own.h\"\n\nusing namespace legacy;\n{dir2}\n\n\
             constexpr const char *it::FloatData<float>::spec;\n\
             const char *it::parse_discriminator(const char *first, const char *) {{ return first; }}\n\
             int Node::toString() const {{ return 1; }}\n\
             int legacy::itaniumDemangle(const char *s) {{ return parse_discriminator(s, s) != nullptr; }}\n"
        );
        let tag = format!("zz269-itanium-{tag}");
        let (patch, report, summary) = wp343_run_edited(
            &tag,
            &[("config.h", CONFIG), ("api.h", api), ("own.h", own), ("a.cpp", &a)],
            &["a.cpp"],
            false,
        );
        show(&tag, &summary, &patch, &report);
        assert!(!patch.contains("-#define"), "{patch}");
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        assert_eq!(rounds(&summary).len(), 1, "{tag}: a refusal before convergence: {summary:?}");
        wp343_verified(&tag, &report, &patch);
    }
}
