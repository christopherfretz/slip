//! WP-258: names and namespace headers written in an owned replacement list are
//! edited at tier 2 when Kiln certifies the edit in every unit that expands the
//! definition, under one definition witness; otherwise they refuse `macro_body`
//! as before. The five shapes are reduced from LLVM's `BitmaskEnum.h`,
//! `Registry.h`, `YAMLTraits.h`, `DemangleConfig.h` and `PassSupport.h`.
use super::*;

/// One `migrate run` (legacy -> acme) over `files` (owned `src/`, read-only
/// `src/dep/`), each unit of `tus` compiled with its extra arguments. Returns the
/// patch, the summary and the pin explanation of every round.
fn run(tag: &str, files: &[(&str, &str)], tus: &[(&str, &[&str])]) -> (String, Value, String) {
    let root = test_root(&format!("wp258-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let dir = src.to_string_lossy();
    let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let entries: Vec<String> = tus
        .iter()
        .map(|(tu, extra)| {
            let extra: String = extra.iter().map(|a| format!("\"{a}\", ")).collect();
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{dir}/{tu}\", \"arguments\": \
                 [\"{cc}\", \"-std=c++20\", {extra}\"-I{dir}\", \"-c\", \"{dir}/{tu}\"]}}"
            )
        })
        .collect();
    let cdb = src.join("compile_commands.json");
    fs::write(&cdb, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    let store = root.join("store");
    let (patch, summary) = (root.join("final.patch"), root.join("summary.json"));
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--store", &store),
        ("--patch", &patch),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch = fs::read_to_string(&patch).unwrap_or_default();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let mut explain = String::new();
    for round in 0..4 {
        if let Ok(text) = fs::read_to_string(store.join(format!("pins-explain.{round}"))) {
            let _ = writeln!(explain, "[round {round}]\n{text}");
        }
    }
    (patch, summary, explain)
}

const BITMASK: &str = "#pragma once\n#include <type_traits>\n\
namespace legacy {\nnamespace BitmaskEnumDetail {\n\
template <typename E, typename = std::enable_if_t<std::is_enum_v<E>>>\n\
constexpr E operator~(E v) { return static_cast<E>(~static_cast<int>(v)); }\n\
template <typename E, typename = std::enable_if_t<std::is_enum_v<E>>>\n\
constexpr E operator|(E a, E b) { return static_cast<E>(static_cast<int>(a) | static_cast<int>(b)); }\n\
template <typename E, typename = std::enable_if_t<std::is_enum_v<E>>>\n\
E &operator|=(E &a, E b) { a = a | b; return a; }\n\
template <typename E, typename = std::enable_if_t<std::is_enum_v<E>>>\n\
constexpr bool any(E v) { return static_cast<int>(v) != 0; }\n\
}\n}\n\
#define LEGACY_ENABLE_BITMASK_ENUMS_IN_NAMESPACE() \\\n\
  using ::legacy::BitmaskEnumDetail::operator~; \\\n\
  using ::legacy::BitmaskEnumDetail::operator|; \\\n\
  using ::legacy::BitmaskEnumDetail::operator|=; \\\n\
  /* Force a semicolon at the end of this macro. */ \\\n\
  using ::legacy::BitmaskEnumDetail::any\n\
namespace legacy {\nLEGACY_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();\n}\n";

const BITMASK_USE: &str = "#include \"bitmask.h\"\nnamespace legacy::ir {\n\
LEGACY_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();\n\
enum class F { A = 1, B = 2 };\ninline F both() { F f = F::A; f |= F::B; return any(f) ? f : ~f; }\n}\n\
int use_ir() { return static_cast<int>(legacy::ir::both()); }\n";

const REGISTRY: &str = "#pragma once\nnamespace legacy {\n\
template <typename T> class Registry {\npublic:\n  static int count;\n  static int bump();\n};\n}\n\
#define LEGACY_INSTANTIATE_REGISTRY(REGISTRY_CLASS) \\\n\
  namespace legacy { \\\n\
  template <typename T> int Registry<T>::count = 0; \\\n\
  template <typename T> int Registry<T>::bump() { return ++count; } \\\n\
  template class Registry<REGISTRY_CLASS::type>; \\\n\
  }\n";

const REGISTRY_USE: &str = "#include \"registry.h\"\nstruct Tag { using type = int; };\n\
LEGACY_INSTANTIATE_REGISTRY(Tag)\nint use_reg() { return legacy::Registry<int>::bump(); }\n";

const YAML: &str = "#pragma once\n#include <type_traits>\nnamespace legacy {\nstruct StringRef {};\n\
namespace yaml {\ntemplate <typename T> struct SequenceElementTraits;\n}\n}\n\
#define LEGACY_YAML_IS_SEQUENCE_VECTOR(TYPE) \\\n\
  namespace legacy { \\\n\
  namespace yaml { \\\n\
  static_assert(!std::is_same_v<TYPE, legacy::StringRef>, \"no\"); \\\n\
  template <> struct SequenceElementTraits<TYPE> { static const bool flow = false; }; \\\n\
  } \\\n\
  }\n";

const YAML_A: &str = "#include \"yaml.h\"\nstruct Mine {};\nLEGACY_YAML_IS_SEQUENCE_VECTOR(Mine)\n\
bool a_flow() { return legacy::yaml::SequenceElementTraits<Mine>::flow; }\n";
const YAML_B: &str = "#include \"yaml.h\"\nstruct Yours {};\nLEGACY_YAML_IS_SEQUENCE_VECTOR(Yours)\n\
bool b_flow() { return legacy::yaml::SequenceElementTraits<Yours>::flow; }\n";

const DEMANGLE_CONFIG: &str = "#pragma once\n\
#define DEMANGLE_NAMESPACE_BEGIN namespace legacy { namespace itanium_demangle {\n\
#define DEMANGLE_NAMESPACE_END } }\n";
const DEMANGLE: &str = "#pragma once\n#include \"config.h\"\nDEMANGLE_NAMESPACE_BEGIN\n\
struct Node { int kind; };\ninline int kind_of(const Node &n) { return n.kind; }\n\
DEMANGLE_NAMESPACE_END\n";
const DEMANGLE_USE: &str = "#include \"demangle.h\"\n\
int use_node() { legacy::itanium_demangle::Node n{3}; return legacy::itanium_demangle::kind_of(n); }\n";

const INIT_PASS: &str = "#pragma once\nnamespace legacy {\nvoid initializeFooPass(int);\nvoid initializeBarPass(int);\n}\n\
#define INIT_PASS(name) void legacy::initialize##name##Pass(int) {}\n";
const INIT_PASS_USE: &str = "#include \"pass.h\"\nINIT_PASS(Foo)\nINIT_PASS(Bar)\n\
void init_all() { legacy::initializeFooPass(0); legacy::initializeBarPass(0); }\n";

/// The rounds of a summary.
fn rounds(summary: &Value) -> Vec<Value> {
    match get_field(summary, "rounds") {
        Some(Value::Array(r)) => r.clone(),
        _ => Vec::new(),
    }
}

/// An object-valued round field with no entries.
fn empty(round: &Value, key: &str) -> bool {
    matches!(get_field(round, key), Some(Value::Object(o)) if o.is_empty())
}

/// The shape converges in its first round, with no refusal, writing
/// `t2` edits in replacement lists; the image compiles and verifies strictly.
fn admitted(tag: &str, files: &[(&str, &str)], tus: &[&str], t2: u64) -> String {
    let (patch, report, summary) = wp343_run_edited(tag, files, tus, true);
    let rounds = rounds(&summary);
    let first = rounds.first().unwrap_or_else(|| panic!("{tag}: {summary:?}"));
    for key in ["block_refusals", "requalify_refusals", "contested"] {
        assert!(empty(first, key), "{tag}: {key}: {summary:?}\n{patch}");
    }
    assert_eq!(get_u64(first, "macro_edited_t2"), Some(t2), "{tag}: {summary:?}\n{patch}");
    wp343_verified(tag, &report, &patch);
    patch
}

/// The first round refuses `macro_body` at an invocation of `LEGACY_BEGIN`,
/// and the `#define` line `kept` is not edited in any round.
fn refused(tag: &str, files: &[(&str, &str)], tus: &[(&str, &[&str])], kept: &str) -> String {
    let (patch, summary, explain) = run(tag, files, tus);
    let rounds = rounds(&summary);
    let first = rounds.first().unwrap_or_else(|| panic!("{tag}: {summary:?}"));
    let block = get_field(first, "block_refusals").map(|v| format!("{v:?}")).unwrap_or_default();
    assert!(block.contains("macro_body"), "{tag}: {summary:?}\n{explain}\n{patch}");
    assert!(
        explain.lines().any(|l| l.starts_with("site\tsite_refused\tmacro_body\t"))
            && explain.lines().any(|l| l.starts_with("macro\tLEGACY_BEGIN\t")),
        "{tag}: {explain}"
    );
    assert!(!patch.contains(kept), "{tag}: {patch}");
    patch
}

/// `Registry.h`: `namespace legacy {` written in the body of
/// `LEGACY_INSTANTIATE_REGISTRY`, with out-of-line member definitions inside.
#[test]
fn wp258_registry_body_opening_is_renamed_at_its_definition() {
    let patch = admitted(
        "wp258-registry",
        &[("registry.h", REGISTRY), ("a.cpp", REGISTRY_USE)],
        &["a.cpp"],
        1,
    );
    assert!(patch.contains("\n+namespace acme { \\\n"), "{patch}");
    assert!(patch.contains("return acme::Registry<int>::bump();"), "{patch}");
}

/// `YAMLTraits.h`: `namespace legacy { namespace yaml {` in the body of
/// `LEGACY_YAML_IS_SEQUENCE_VECTOR`, expanded in two units, with a qualified
/// name in the body.
#[test]
fn wp258_yaml_body_opening_is_renamed_for_every_unit() {
    let patch = admitted(
        "wp258-yaml",
        &[("yaml.h", YAML), ("a.cpp", YAML_A), ("b.cpp", YAML_B)],
        &["a.cpp", "b.cpp"],
        2,
    );
    assert!(patch.contains("\n+namespace acme { \\\n"), "{patch}");
    assert!(!patch.contains("}} namespace legacy {"), "{patch}");
}

/// `DemangleConfig.h`: the begin macro opens the root and a nested namespace;
/// the definition is renamed once and the file that uses it is untouched.
#[test]
fn wp258_demangle_namespace_begin_is_renamed_at_its_definition() {
    let patch = admitted(
        "wp258-demangle",
        &[("config.h", DEMANGLE_CONFIG), ("demangle.h", DEMANGLE), ("a.cpp", DEMANGLE_USE)],
        &["a.cpp"],
        1,
    );
    assert!(
        patch.contains(
            "\n+#define DEMANGLE_NAMESPACE_BEGIN namespace acme { namespace itanium_demangle {\n"
        ),
        "{patch}"
    );
    assert!(!patch.contains("--- demangle.h"), "{patch}");
}

/// `PassSupport.h`: `legacy::` before a pasted declarator-id. Kiln certifies
/// the unrooted spelling for both expansions.
#[test]
fn wp258_init_pass_declarator_qualifier_is_respelled_in_the_body() {
    let patch = admitted(
        "wp258-initpass",
        &[("pass.h", INIT_PASS), ("a.cpp", INIT_PASS_USE)],
        &["a.cpp"],
        1,
    );
    assert!(
        patch.contains("\n+#define INIT_PASS(name) void acme::initialize##name##Pass(int) {}\n"),
        "{patch}"
    );
}

/// `PassSupport.h` with the definition repeated (no `#undef`): the two
/// replacement lists are tied, Kiln refuses the placement certificate, and the
/// qualifier stays refused `declarative` as on main.
#[test]
fn wp258_a_redefined_init_pass_stays_refused() {
    let def = INIT_PASS.lines().last().unwrap();
    let header = format!("{INIT_PASS}{def}\n");
    let (patch, summary, _) =
        run("wp258-initpass-redefined", &[("pass.h", &header), ("a.cpp", INIT_PASS_USE)], &[(
            "a.cpp",
            &[],
        )]);
    let rounds = rounds(&summary);
    let first = rounds.first().unwrap_or_else(|| panic!("{summary:?}"));
    let rq = get_field(first, "requalify_refusals").map(|v| format!("{v:?}")).unwrap_or_default();
    assert!(rq.contains("m4.rq.t2.declarative"), "{summary:?}\n{patch}");
    assert!(!patch.contains("+#define INIT_PASS(name) void acme::"), "{patch}");
}

/// `BitmaskEnum.h`: operator using-declarations in a body (WP-373's checked
/// using path), counted at tier 2.
#[test]
fn wp258_bitmask_using_declarations_are_respelled_in_the_body() {
    let patch =
        admitted("wp258-bitmask", &[("bitmask.h", BITMASK), ("a.cpp", BITMASK_USE)], &["a.cpp"], 4);
    assert!(patch.contains("using ::acme::BitmaskEnumDetail::operator~;"), "{patch}");
}

const BEGIN_END: &str = "#pragma once\n\
#define LEGACY_BEGIN namespace legacy { namespace d {\n#define LEGACY_END } }\n";

/// One unit expands the begin macro inside another namespace: there the token
/// opens `other::legacy`, which the edit would rename too. Refused.
#[test]
fn wp258_an_expansion_outside_the_root_refuses_the_rename() {
    refused(
        "wp258-outside-root",
        &[
            ("m.h", BEGIN_END),
            ("a.cpp", "#include \"m.h\"\nLEGACY_BEGIN int one() { return 1; } LEGACY_END\n"),
            (
                "b.cpp",
                "#include \"m.h\"\nnamespace other { LEGACY_BEGIN int two() { return 2; } LEGACY_END }\n\
                 int use() { return other::legacy::d::two(); }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
        "+#define LEGACY_BEGIN namespace acme",
    );
}

/// A conditional definition of a helper macro makes the same token open a
/// nested `legacy::legacy` in the unit built with `-DNESTED`: the units bind
/// the token differently. Refused.
#[test]
fn wp258_a_conditional_definition_binding_the_token_differently_refuses() {
    let header = "#pragma once\n#ifdef NESTED\n#define LEGACY_PREFIX namespace legacy {\n\
                  #define LEGACY_SUFFIX }\n#else\n#define LEGACY_PREFIX\n#define LEGACY_SUFFIX\n\
                  #endif\n#define LEGACY_BEGIN LEGACY_PREFIX namespace legacy { namespace d {\n\
                  #define LEGACY_END } } LEGACY_SUFFIX\n";
    let patch = refused(
        "wp258-conditional",
        &[
            ("m.h", header),
            ("a.cpp", "#include \"m.h\"\nLEGACY_BEGIN int one() { return 1; } LEGACY_END\n"),
            ("b.cpp", "#include \"m.h\"\nLEGACY_BEGIN int two() { return 2; } LEGACY_END\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &["-DNESTED"])],
        "+#define LEGACY_BEGIN LEGACY_PREFIX namespace acme",
    );
    // The `NESTED` definition opens the root in the one unit that expands
    // it: once the refused site pins the other unit, it is renamed alone.
    assert!(patch.contains("\n+#define LEGACY_PREFIX namespace acme {\n"), "{patch}");
}

/// A definition expanded only in a read-only file has no answer from an owned
/// opening: refused, the definition kept.
#[test]
fn wp258_an_expansion_in_a_read_only_file_refuses_the_rename() {
    refused(
        "wp258-read-only-expansion",
        &[
            ("m.h", BEGIN_END),
            ("dep/r.h", "#pragma once\n#include \"m.h\"\nLEGACY_BEGIN int dep(); LEGACY_END\n"),
            ("a.cpp", "#include \"dep/r.h\"\nLEGACY_BEGIN int one() { return 1; } LEGACY_END\n"),
        ],
        &[("a.cpp", &[])],
        "+#define LEGACY_BEGIN namespace acme",
    );
}

/// A redefinition without `#undef` ties the two replacement lists
/// ([cpp.replace.general]/2): Kiln refuses the header rename, so the
/// definition is not edited at tier 2 and the root takes the file-text cut it
/// takes on main.
#[test]
fn wp258_a_redefinition_without_undef_is_not_renamed() {
    let header = "#pragma once\n#define LEGACY_BEGIN namespace legacy { namespace d {\n\
                  #define LEGACY_BEGIN namespace legacy { namespace d {\n#define LEGACY_END } }\n";
    let (patch, summary, _) = run(
        "wp258-redefinition",
        &[
            ("m.h", header),
            ("a.cpp", "#include \"m.h\"\nLEGACY_BEGIN int one() { return 1; } LEGACY_END\n"),
        ],
        &[("a.cpp", &[])],
    );
    assert!(!patch.contains("--- m.h"), "{patch}");
    assert!(patch.contains("+LEGACY_BEGIN }} namespace acme { namespace d {"), "{patch}");
    assert!(
        rounds(&summary).iter().all(|r| get_u64(r, "macro_edited_t2") == Some(0)),
        "{summary:?}"
    );
}
