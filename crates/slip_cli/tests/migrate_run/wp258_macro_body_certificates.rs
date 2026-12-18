//! WP-258: names and namespace headers written in an owned replacement list are
//! edited at tier 2 when Kiln certifies the edit in every unit that expands the
//! definition, under one definition witness; otherwise they refuse `macro_body`
//! as before. The five shapes are reduced from LLVM's `BitmaskEnum.h`,
//! `Registry.h`, `YAMLTraits.h`, `DemangleConfig.h` and `PassSupport.h`.
//! Registry, YAML and `PassSupport.h` are refused on `main`; the
//! `BitmaskEnum.h` and `DemangleConfig.h` shapes land on `main` as well and are
//! kept as regression tests.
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
            let extra = extra.iter().fold(String::new(), |mut out, a| {
                let _ = write!(out, "\"{a}\", ");
                out
            });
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

/// A round's `macro_certificates` counter, 0 when absent.
fn certificates(round: &Value, name: &str) -> u64 {
    get_field(round, "macro_certificates").and_then(|c| get_u64(c, name)).unwrap_or(0)
}

/// A round's `macro_certificates` family (`m4.renamed_header`, `m4.macro_cert`
/// or `m4.using_cert`): every attempt has one answer, and its counters.
fn family(round: &Value, family: &str) -> Vec<(String, u64)> {
    let Some(Value::Object(fields)) = get_field(round, "macro_certificates") else {
        panic!("{family}: no macro_certificates: {round:?}")
    };
    let counters: Vec<(String, u64)> = fields
        .iter()
        .filter_map(|(k, v)| {
            let name = k.strip_prefix(family)?.strip_prefix('.')?;
            Some((name.to_owned(), get_count(v)?))
        })
        .collect();
    let answers: u64 = counters
        .iter()
        .filter(|(k, _)| k == "certified" || k.starts_with("refused.") || k.starts_with("unknown."))
        .map(|(_, v)| v)
        .sum();
    assert_eq!(certificates(round, &format!("{family}.attempt")), answers, "{family}: {round:?}");
    counters
}

fn get_count(v: &Value) -> Option<u64> {
    if let Value::Int(n) = v { u64::try_from(*n).ok() } else { None }
}

/// The shape converges in its first round, with no refusal, writing
/// `t2` edits in replacement lists; the image compiles and verifies strictly.
fn admitted(tag: &str, files: &[(&str, &str)], tus: &[&str], t2: u64) -> String {
    admitted_with(tag, files, tus, t2).0
}

/// [`admitted`], with the summary.
fn admitted_with(tag: &str, files: &[(&str, &str)], tus: &[&str], t2: u64) -> (String, Value) {
    let (patch, report, summary) = wp343_run_edited(tag, files, tus, true);
    let rounds = rounds(&summary);
    let first = rounds.first().unwrap_or_else(|| panic!("{tag}: {summary:?}"));
    for key in ["block_refusals", "requalify_refusals", "contested"] {
        assert!(empty(first, key), "{tag}: {key}: {summary:?}\n{patch}");
    }
    assert_eq!(get_u64(first, "macro_edited_t2"), Some(t2), "{tag}: {summary:?}\n{patch}");
    wp343_verified(tag, &report, &patch);
    (patch, summary)
}

/// The first round refuses `macro_body` at an invocation of `LEGACY_DEF`, and
/// the `#define` line `kept` is not edited in any round. Returns the patch and
/// the summary.
fn refused(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[(&str, &[&str])],
    kept: &str,
) -> (String, Value) {
    let (patch, summary, explain) = run(tag, files, tus);
    let rounds = rounds(&summary);
    let first = rounds.first().unwrap_or_else(|| panic!("{tag}: {summary:?}"));
    let block = get_field(first, "block_refusals").map(|v| format!("{v:?}")).unwrap_or_default();
    assert!(block.contains("macro_body"), "{tag}: {summary:?}\n{explain}\n{patch}");
    assert!(
        explain.lines().any(|l| l.starts_with("site\tsite_refused\tmacro_body\t"))
            && explain.lines().any(|l| l.starts_with("macro\tLEGACY_DEF\t")),
        "{tag}: {explain}"
    );
    assert!(!patch.contains(kept), "{tag}: {patch}");
    (patch, summary)
}

/// No round edits a replacement list.
fn no_t2(summary: &Value) {
    assert!(
        rounds(summary).iter().all(|r| get_u64(r, "macro_edited_t2") == Some(0)),
        "{summary:?}"
    );
}

/// `Registry.h`: `namespace legacy {` written in the body of
/// `LEGACY_INSTANTIATE_REGISTRY`, with out-of-line member definitions inside.
///
/// The run summary counts Kiln's answer: the header certificate is asked and
/// certified (`macro_certificates`, `m4.renamed_header.*`).
#[test]
fn wp258_registry_body_opening_is_renamed_at_its_definition() {
    let (patch, summary) = admitted_with(
        "wp258-registry",
        &[("registry.h", REGISTRY), ("a.cpp", REGISTRY_USE)],
        &["a.cpp"],
        1,
    );
    let first = &rounds(&summary)[0];
    assert_eq!(
        family(first, "m4.renamed_header"),
        [("asked".to_owned(), 1), ("attempt".to_owned(), 1), ("certified".to_owned(), 1)],
        "{summary:?}"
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

/// `DemangleConfig.h`: the begin macro opens the root and a nested namespace,
/// and the members follow in file text. Every observer certifies the
/// `#define`'s rename, but Rule M applies (a file-text mover in the body), and
/// Rule H defers to it: the definition is kept and the header file is cut.
///
/// A regression test, not a flip: `main` lands this shape the same way (Rule
/// M). It guards Rule H against preempting Rule M.
#[test]
fn wp258_demangle_namespace_begin_keeps_its_definition_under_rule_m() {
    let patch = admitted(
        "wp258-demangle",
        &[("config.h", DEMANGLE_CONFIG), ("demangle.h", DEMANGLE), ("a.cpp", DEMANGLE_USE)],
        &["a.cpp"],
        0,
    );
    assert!(!patch.contains("--- config.h"), "{patch}");
    assert!(patch.contains("--- demangle.h"), "{patch}");
}

/// `PassSupport.h`: `legacy::` before a pasted declarator-id. Kiln certifies
/// the unrooted spelling for both expansions.
///
/// The run summary counts Kiln's answers: each expansion's landing asks the
/// placement certificate and is certified (`m4.macro_cert.*`).
#[test]
fn wp258_init_pass_declarator_qualifier_is_respelled_in_the_body() {
    let (patch, summary) = admitted_with(
        "wp258-initpass",
        &[("pass.h", INIT_PASS), ("a.cpp", INIT_PASS_USE)],
        &["a.cpp"],
        1,
    );
    let first = &rounds(&summary)[0];
    assert_eq!(
        family(first, "m4.macro_cert"),
        [("asked".to_owned(), 2), ("attempt".to_owned(), 2), ("certified".to_owned(), 2)],
        "{summary:?}"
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
    let (patch, summary, _) = run(
        "wp258-initpass-redefined",
        &[("pass.h", &header), ("a.cpp", INIT_PASS_USE)],
        &[("a.cpp", &[])],
    );
    let rounds = rounds(&summary);
    let first = rounds.first().unwrap_or_else(|| panic!("{summary:?}"));
    let rq = get_field(first, "requalify_refusals").map(|v| format!("{v:?}")).unwrap_or_default();
    assert!(rq.contains("m4.rq.t2.declarative"), "{summary:?}\n{patch}");
    // Kiln is asked, and refuses each landing under its reason.
    assert_eq!(
        family(first, "m4.macro_cert"),
        [
            ("asked".to_owned(), 2),
            ("attempt".to_owned(), 2),
            ("refused.landing.macro_redefined".to_owned(), 2)
        ],
        "{summary:?}"
    );
    assert!(!patch.contains("+#define INIT_PASS(name) void acme::"), "{patch}");
}

/// `BitmaskEnum.h`: operator using-declarations in a body (WP-373's checked
/// using path), counted at tier 2.
///
/// A regression test, not a flip: `main` lands this reduced shape the same
/// way. (The corpus's `BitmaskEnum.h` refusal is `shadow_declined`, a class
/// this package does not change.)
#[test]
fn wp258_bitmask_using_declarations_are_respelled_in_the_body() {
    let (patch, summary) = admitted_with(
        "wp258-bitmask",
        &[("bitmask.h", BITMASK), ("a.cpp", BITMASK_USE)],
        &["a.cpp"],
        4,
    );
    assert!(patch.contains("using ::acme::BitmaskEnumDetail::operator~;"), "{patch}");
    // Each landing of a body using-declarator counts Kiln's answer
    // (`m4.using_cert.*`): four declarators, each expanded twice.
    let first = &rounds(&summary)[0];
    assert_eq!(
        family(first, "m4.using_cert"),
        [("asked".to_owned(), 8), ("attempt".to_owned(), 8), ("certified".to_owned(), 8)],
        "{summary:?}"
    );
}

/// A definition whose root is written whole in its replacement list (Rule M
/// has no file-text mover to cut at, so the header is renamed at its
/// `#define`, Rule H).
const DEF: &str =
    "#define LEGACY_DEF(n) namespace legacy { namespace d { int n() { return 1; } } }\n";
/// The edited `#define` line, which no refused variant may write.
const DEF_RENAMED: &str = "+#define LEGACY_DEF(n) namespace acme {";

fn def_header(extra: &str) -> String {
    format!("#pragma once\n{extra}{DEF}")
}

/// The control for the variants below: two units expand the definition at
/// file scope, Kiln certifies the rename in both under one witness, and the
/// `#define` is renamed once.
#[test]
fn wp258_a_whole_root_definition_expanded_by_two_units_is_renamed_once() {
    let header = def_header("");
    let patch = admitted(
        "wp258-def",
        &[
            ("m.h", &header),
            ("a.cpp", "#include \"m.h\"\nLEGACY_DEF(one)\nint a() { return legacy::d::one(); }\n"),
            ("b.cpp", "#include \"m.h\"\nLEGACY_DEF(two)\nint b() { return legacy::d::two(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
        1,
    );
    assert_eq!(patch.matches(DEF_RENAMED).count(), 1, "{patch}");
}

/// One unit expands the definition inside another namespace: there the token
/// opens `other::legacy`, which the edit would rename too. Kiln answers that
/// unit with no certificate, so the rename is refused for every unit.
#[test]
fn wp258_an_expansion_outside_the_root_refuses_the_rename() {
    let header = def_header("");
    let (_, summary) = refused(
        "wp258-outside-root",
        &[
            ("m.h", &header),
            ("a.cpp", "#include \"m.h\"\nLEGACY_DEF(one)\nint a() { return legacy::d::one(); }\n"),
            (
                "b.cpp",
                "#include \"m.h\"\nnamespace other { LEGACY_DEF(two) }\n\
                 int b() { return other::legacy::d::two(); }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
        DEF_RENAMED,
    );
    no_t2(&summary);
}

/// A unit holding a refused opening (`LEGACY_DEF`, expanded outside the root
/// in `b.cpp`) builds no plan session, so the requalifier cannot ask Kiln for
/// the `INIT_PASS` placement certificate in it. The summary says so: each
/// landing is counted `unknown.no_session.refused_openings`, and none is asked.
/// The header certificate is asked in `a.cpp`, where the token opens the root.
#[test]
fn wp258_a_refused_opening_leaves_the_placement_certificate_unasked() {
    let header = def_header("");
    let (_, summary) = refused(
        "wp258-refused-opening-cert",
        &[
            ("m.h", &header),
            ("pass.h", INIT_PASS),
            (
                "a.cpp",
                "#include \"m.h\"\nLEGACY_DEF(one)\nint a() { return legacy::d::one(); }\n\
                 #include \"pass.h\"\nINIT_PASS(Foo)\nINIT_PASS(Bar)\n\
                 void init_all() { legacy::initializeFooPass(0); legacy::initializeBarPass(0); }\n",
            ),
            (
                "b.cpp",
                "#include \"m.h\"\nnamespace other { LEGACY_DEF(two) }\n\
                 int b() { return other::legacy::d::two(); }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
        DEF_RENAMED,
    );
    let first = &rounds(&summary)[0];
    assert_eq!(
        family(first, "m4.macro_cert"),
        [("attempt".to_owned(), 2), ("unknown.no_session.refused_openings".to_owned(), 2)],
        "{summary:?}"
    );
    assert_eq!(
        family(first, "m4.renamed_header"),
        [("asked".to_owned(), 1), ("attempt".to_owned(), 1), ("certified".to_owned(), 1)],
        "{summary:?}"
    );
}

/// A conditional definition of a helper macro makes the same token open a
/// nested `legacy::legacy` in the unit built with `-DNESTED`: the units bind
/// the token differently, and the token is not renamed.
#[test]
fn wp258_a_conditional_definition_binding_the_token_differently_refuses() {
    let header = "#pragma once\n#ifdef NESTED\n#define LEGACY_PREFIX namespace legacy {\n\
                  #define LEGACY_SUFFIX }\n#else\n#define LEGACY_PREFIX\n#define LEGACY_SUFFIX\n\
                  #endif\n#define LEGACY_DEF(n) LEGACY_PREFIX namespace legacy { namespace d { \
                  int n() { return 1; } } } LEGACY_SUFFIX\n";
    let (patch, _) = refused(
        "wp258-conditional",
        &[
            ("m.h", header),
            ("a.cpp", "#include \"m.h\"\nLEGACY_DEF(one)\nint a() { return legacy::d::one(); }\n"),
            (
                "b.cpp",
                "#include \"m.h\"\nLEGACY_DEF(two)\nint b() { return legacy::legacy::d::two(); }\n",
            ),
        ],
        &[("a.cpp", &[]), ("b.cpp", &["-DNESTED"])],
        "+#define LEGACY_DEF(n) LEGACY_PREFIX namespace acme",
    );
    // The `NESTED` definition's token opens the root in the one unit that
    // expands it, under one witness: it alone is renamed.
    assert!(patch.contains("\n+#define LEGACY_PREFIX namespace acme {\n"), "{patch}");
}

/// A definition expanded in a read-only file has no answer from an owned
/// opening there: refused, the definition kept.
#[test]
fn wp258_an_expansion_in_a_read_only_file_refuses_the_rename() {
    let header = def_header("");
    let (_, summary) = refused(
        "wp258-read-only-expansion",
        &[
            ("m.h", &header),
            ("dep/r.h", "#pragma once\n#include \"m.h\"\nLEGACY_DEF(dep)\n"),
            (
                "a.cpp",
                "#include \"dep/r.h\"\nLEGACY_DEF(one)\nint a() { return legacy::d::one(); }\n",
            ),
        ],
        &[("a.cpp", &[])],
        DEF_RENAMED,
    );
    no_t2(&summary);
}

/// A redefinition without `#undef` ties the two replacement lists
/// ([cpp.replace.general]/2): Kiln refuses the header rename, so neither
/// `#define` is edited.
#[test]
fn wp258_a_redefinition_without_undef_is_not_renamed() {
    let header = def_header(DEF);
    let (_, summary) = refused(
        "wp258-redefinition",
        &[
            ("m.h", &header),
            ("a.cpp", "#include \"m.h\"\nLEGACY_DEF(one)\nint a() { return legacy::d::one(); }\n"),
        ],
        &[("a.cpp", &[])],
        DEF_RENAMED,
    );
    no_t2(&summary);
}

/// One unit includes an identical redefinition (no `#undef`) after its
/// expansion: Kiln refuses that unit's certificate (`MacroRedefined`), while
/// the other unit, which never sees the redefinition, certifies the rename.
/// The missing answer is a refusal, not agreement: renaming the first
/// `#define` alone would make the redefinition ill-formed in that unit.
#[test]
fn wp258_one_unit_without_a_certificate_refuses_the_rename_for_all() {
    let header = def_header("");
    let (_, summary) = refused(
        "wp258-missing-answer",
        &[
            ("m.h", &header),
            ("again.h", &header),
            (
                "a.cpp",
                "#include \"m.h\"\nLEGACY_DEF(one)\n#include \"again.h\"\n\
                 int a() { return legacy::d::one(); }\n",
            ),
            ("b.cpp", "#include \"m.h\"\nLEGACY_DEF(two)\nint b() { return legacy::d::two(); }\n"),
        ],
        &[("a.cpp", &[]), ("b.cpp", &[])],
        DEF_RENAMED,
    );
    no_t2(&summary);
}

/// `#undef` then a new definition: each expansion binds its own `#define`
/// (one witness each), so each definition is renamed on its own.
#[test]
fn wp258_undef_and_redefine_renames_each_definition_for_its_own_expansions() {
    let header = format!(
        "#pragma once\n{DEF}LEGACY_DEF(one)\n#undef LEGACY_DEF\n\
         #define LEGACY_DEF(n) namespace legacy {{ namespace e {{ int n() {{ return 2; }} }} }}\n"
    );
    let patch = admitted(
        "wp258-undef",
        &[
            ("m.h", &header),
            (
                "a.cpp",
                "#include \"m.h\"\nLEGACY_DEF(two)\n\
                 int a() { return legacy::d::one() + legacy::e::two(); }\n",
            ),
        ],
        &["a.cpp"],
        2,
    );
    assert_eq!(patch.matches(DEF_RENAMED).count(), 2, "{patch}");
}

/// `BitmaskEnum.h` in a unit that also holds a refused opening (`LEGACY_DEF`,
/// whose rename `b.cpp` refuses): the refused opening withholds the unit's plan
/// session, so the checked using-declarators in the replacement list cannot ask
/// Kiln for their placement certificate. On `main` each refuses `macro_body`,
/// pinned by the operators it names, and a dependent `x | y` that finds
/// `operator|` through its using-shadow refuses `shadow_declined`, so the
/// operators and every name through them stay. Now both refusals wait for the
/// refused opening (`lookup_retries`, one retry per opening): once its pin is
/// adopted the unit has a session, Kiln certifies the declarators, and they are
/// respelled in the body. `c.cpp` reads the same declarators behind its own
/// refused opening: the readers name different openings, and the site waits for
/// both.
#[test]
fn wp258_bitmask_using_declarations_wait_for_a_refused_opening() {
    let header = def_header("");
    let a = "#include \"m.h\"\nLEGACY_DEF(one)\nint a() { return legacy::d::one(); }\n\
#include \"bitmask.h\"\nnamespace legacy {\nnamespace ir {\n\
LEGACY_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();\n\
enum class F { A = 1, B = 2 };\ninline F both() { F f = F::A; f |= F::B; return any(f) ? f : ~f; }\n}\n\
template <class T> T mask(T x, T y) { return x | y; }\n}\n\
int use_ir() { return static_cast<int>(legacy::mask(legacy::ir::both(), legacy::ir::F::A)); }\n\
bool any_ir() { return legacy::ir::any(legacy::ir::F::B); }\n";
    let b = "#include \"m.h\"\nnamespace other { LEGACY_DEF(two) }\n\
int b() { return other::legacy::d::two(); }\n";
    let c = "#include \"m.h\"\nLEGACY_DEF(three)\nint c() { return legacy::d::three(); }\n\
#include \"bitmask.h\"\n";
    let (patch, report, summary) = wp343_run_edited(
        "wp258-bitmask-waits",
        &[("m.h", &header), ("bitmask.h", BITMASK), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c)],
        &["a.cpp", "b.cpp", "c.cpp"],
        false,
    );
    let rounds = rounds(&summary);
    let first = rounds.first().unwrap_or_else(|| panic!("{summary:?}"));
    assert_eq!(get_u64(first, "lookup_retries"), Some(5), "{summary:?}");
    let waited =
        get_field(first, "requalify_refusals").and_then(|r| get_u64(r, "m4.rq.t2.using_deferred"));
    assert_eq!(waited, Some(12), "{summary:?}");
    // Each waits unasked for want of a session (`m4.using_cert.*`), and is
    // certified once the opening is pinned.
    assert_eq!(
        family(first, "m4.using_cert"),
        [("attempt".to_owned(), 12), ("unknown.no_session.refused_openings".to_owned(), 12)],
        "{summary:?}"
    );
    assert!(rounds.iter().any(|r| certificates(r, "m4.using_cert.certified") > 0), "{summary:?}");
    for op in ["operator~", "operator|", "operator|=", "any"] {
        assert!(patch.contains(&format!("using ::acme::BitmaskEnumDetail::{op}")), "{op}: {patch}");
    }
    assert!(!patch.contains(DEF_RENAMED), "{patch}");
    wp343_verified("wp258-bitmask-waits", &report, &patch);
}
