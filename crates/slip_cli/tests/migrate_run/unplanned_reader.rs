//! WP-798: a reader whose declarations give no selective move still says what
//! a kept dependent call finds, when nothing that moves is among it. Before,
//! that reader was not asked, and one such call kept the whole patch back.
//!
//! In every program `two.cpp` has no movement: the front end counts `using
//! third::look;` in the old root as a collision with what the destination finds
//! through a using-directive, although the image compiles. `only` has to stay
//! beside the destination's own `only`. A using-declaration of a name of the
//! destination itself is no collision any more (WP-793). Each program runs in the engine and with the site
//! ladders, at C++17 and C++23, with `g++-13` as the command. The values are
//! those of clang++ and g++ 13. `slip verify` accepts every published image.

use std::collections::BTreeSet;

use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::wp631_friend::exit;
use super::wp636_stays::{causes, control};
use super::*;

pub(super) const MODES: [(&str, &[&str]); 2] = [
    ("engine", &["--closed-world", "--placement-assumptions", "--judged-control"]),
    ("ladders", &["--closed-world", "--placement-assumptions", "--site-ladders"]),
];
pub(super) const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// `std::move`, without the rest of `<utility>`.
const STD: &str = "#pragma once
namespace std {
template <class T> struct rr { typedef T type; };
template <class T> struct rr<T &> { typedef T type; };
template <class T> constexpr typename rr<T>::type &&move(T &&t) noexcept {
  return static_cast<typename rr<T>::type &&>(t);
}
}
";

const DEP: &str = "#pragma once
namespace acme { struct Dep { int n; }; }
namespace acme { inline int only(char) { return 2; } }
namespace third { inline int look(int v) { return v; } }
namespace acme { using namespace third; }
";

/// Leaves the reader without a movement.
const COLLISION: &str = "#pragma once
#include \"dep/dep.h\"
#include \"opt.h\"
namespace legacy { using third::look; }
namespace legacy { inline int only(char) { return 1; } }
";

/// 4 in every image.
const SUM: &str = "legacy::look(3) + legacy::only('a')";

const USE: &str = "legacy::S s{3}; legacy::Opt<legacy::S> o(static_cast<legacy::S &&>(s));";

struct Program {
    name: &'static str,
    files: Vec<(&'static str, String)>,
    /// How a run with the site ladders ends.
    ladders: &'static str,
    /// What the patch writes beside the class template.
    writes: &'static str,
}

const REST: &str = "namespace acme { struct S";

/// The class template whose constructor keeps `call`, and the class `S`.
fn opt(include: &str, before: &str, call: &str) -> String {
    format!(
        "#pragma once\n{include}\n{before}namespace legacy {{\ntemplate <class T> struct Opt {{\n  \
         T v;\n  Opt(T &&y) : v({call}) {{}}\n  int get() const {{ return v.n; }}\n}};\n}}\n\
         namespace legacy {{ struct S {{ int n; }}; }}\n"
    )
}

/// `main` makes the object, and `two` only reads the text. 7 as written.
fn planned_reader_uses_it(name: &'static str, opt: String) -> Program {
    Program {
        name,
        ladders: "refusal_free",
        writes: REST,
        files: vec![
            ("dep/std.h", STD.to_owned()),
            ("dep/dep.h", DEP.to_owned()),
            ("opt.h", opt),
            ("c.h", COLLISION.to_owned()),
            (
                "m.cpp",
                format!(
                    "#include \"opt.h\"\nint two();\nint main() {{ {USE} return o.get() + two(); }}\n"
                ),
            ),
            ("two.cpp", format!("#include \"c.h\"\nint two() {{ return {SUM}; }}\n")),
        ],
    }
}

/// Only `two` makes the object, and it reads `other` first. 7 as written; 93
/// if the class moves and the call finds the function in `other`.
fn unplanned_reader_uses_it(
    name: &'static str,
    (path, other): (&'static str, &str),
    opt: String,
    uses: bool,
) -> Program {
    let std = if path.starts_with("dep/") { "std.h" } else { "dep/std.h" };
    let object = if uses { format!("{USE} if (o.get() != 3) return 90; ") } else { String::new() };
    Program {
        name,
        ladders: "refusal_free",
        writes: REST,
        files: vec![
            ("dep/std.h", STD.to_owned()),
            ("dep/dep.h", DEP.to_owned()),
            (path, format!("#pragma once\n#include \"{std}\"\n{other}")),
            ("opt.h", opt),
            ("c.h", COLLISION.to_owned()),
            (
                "m.cpp",
                "#include \"opt.h\"\nint two();\nint main() { return legacy::S{3}.n + two(); }\n"
                    .to_owned(),
            ),
            (
                "two.cpp",
                format!(
                    "#include \"{path}\"\n#include \"c.h\"\nint two() {{ {object}return {SUM}; }}\n"
                ),
            ),
        ],
    }
}

fn migrate(
    program: &Program,
    mode: (&str, &[&str]),
    std: &str,
) -> (case_scratch::Scratch, Value, String) {
    let tag = format!("unplanned-{}-{}-{}", program.name, mode.0, &std[3..]);
    run_files(&tag, &program.files, "", mode, std)
}

/// Migrates `files` with g++ 13 as the command. Each `.cpp` file is a unit.
pub(super) fn run_files(
    tag: &str,
    files: &[(&'static str, String)],
    policy: &str,
    mode: (&str, &[&str]),
    std: &str,
) -> (case_scratch::Scratch, Value, String) {
    let root = test_root(tag);
    let main = &files.iter().find(|(path, _)| *path == "m.cpp").unwrap().1;
    let files: Vec<_> = files
        .iter()
        .filter(|(path, _)| *path != "m.cpp")
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    // The library of the front end is the newest one (WP-713 §7).
    let gcc = oracle::find_subject(&["g++-14", "g++"]).expect("a g++ on the PATH");
    let declared = root.join("declared");
    let options = [mode.1, &["--declared", declared.to_str().unwrap()]].concat();
    let summary = run_configured(&root, "20", main, policy, &files, &options, |db| {
        let raw = fs::read_to_string(db).unwrap();
        let clang = oracle::oracle().as_command_word().to_str().unwrap();
        let raw = raw.replace(clang, gcc.path().to_str().unwrap());
        fs::write(db, raw.replace("\"-std=c++20\"", &format!("\"-std={std}\""))).unwrap();
    });
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (root, summary, patch)
}

/// The exit of the program in `dir` with each compiler. They have to agree.
fn value(root: &Path, dir: &str, std: &str) -> i32 {
    value_of(root, dir, &["m.cpp", "two.cpp"], std)
}

pub(super) fn value_of(root: &Path, dir: &str, units: &[&str], std: &str) -> i32 {
    let gcc = oracle::find_subject(&["g++-13", "g++"]).expect("a g++ on the PATH");
    let exits: BTreeSet<_> = [oracle::oracle().link(), gcc.command()]
        .into_iter()
        .map(|compiler| exit(root, dir, units, compiler, std))
        .collect();
    assert_eq!(exits.len(), 1, "{dir} {std}: {exits:?}");
    *exits.first().unwrap()
}

pub(super) fn apply(root: &Path) {
    let mut patch = proc::tool("patch");
    patch.args(["-s", "-p0", "-d"]).arg(root.join("src"));
    assert!(patch.arg("-i").arg(root.join("final.patch")).status().unwrap().success());
}

/// The namespace that `Opt` is in.
fn holder(root: &Path) -> String {
    let text = fs::read_to_string(root.join("src/opt.h")).unwrap();
    let before = &text[..text.find("template <class T> struct Opt").unwrap()];
    let open = before.rfind("namespace ").unwrap();
    before[open + "namespace ".len()..].split_whitespace().next().unwrap().to_owned()
}

/// The text of every place that no reader or not every reader answered for.
fn unobserved(summary: &Value) -> Vec<String> {
    let round = get_field(summary, "rounds").and_then(Value::as_array).unwrap().last().unwrap();
    let sites = get_field(round, "site_ladders").and_then(|ladders| get_field(ladders, "sites"));
    sites
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter(|site| get_str(site, "comparison") == Some("unobserved"))
        .map(|site| {
            let [lo, hi] = ["lo", "hi"].map(|end| get_u64(site, end).unwrap() as usize);
            fs::read_to_string(get_str(site, "path").unwrap()).unwrap()[lo..hi].to_owned()
        })
        .collect()
}

/// The exit code of `slip verify` over the published image, and its report.
pub(super) fn verify(root: &Path, summary: &Value, harness: bool, tag: &str) -> (i32, Value) {
    let plan = get_str(summary, "plan").unwrap();
    let mut parse = os(&["parse", "-j", "1", "--plan", plan]);
    parse.extend(["--store".into(), root.join("store").into()]);
    let (code, out, err) = run_slip_env(&parse, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let overlay = get_str(summary, "overlay").unwrap();
    let mut verify = os(&["verify", "-j", "1", "--plan", plan, "--overlay", overlay]);
    let report = root.join("verify.json");
    for (flag, path) in [("--store", "store"), ("--declared", "declared")] {
        verify.extend([flag.into(), root.join(path).into()]);
    }
    verify.extend(["--report".into(), report.clone().into()]);
    if harness {
        let units = get_field(summary, "units").and_then(Value::as_array).unwrap();
        let ids: Vec<_> = units.iter().map(|unit| get_str(unit, "observer").unwrap()).collect();
        fs::write(root.join("readers"), ids.join("\n")).unwrap();
        verify.extend(["--harness-selection".into(), root.join("readers").into()]);
    }
    let (code, out, err) = run_slip_env(&verify, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: {out}\n{err}");
    (code, json::parse(&fs::read(report).unwrap()).unwrap())
}

/// The report of `slip verify`, which accepts the image.
pub(super) fn verified(root: &Path, summary: &Value, harness: bool, tag: &str) -> Value {
    let (code, report) = verify(root, summary, harness, tag);
    let failed = get_field(&report, "spellings");
    assert_eq!((code, get_str(&report, "verdict")), (0, Some("verified")), "{tag}: {failed:?}");
    if harness {
        assert_eq!(get_field(&report, "run_wide_failure"), Some(&Value::Bool(false)), "{tag}");
    }
    report
}

/// The readers that `slip verify` names as reached by no edit.
fn left_out(report: &Value) -> BTreeSet<String> {
    let rows = get_field(report, "spellings").and_then(|s| get_field(s, "base_readers"));
    let rows = rows.and_then(Value::as_array).unwrap_or_default();
    rows.iter().map(|row| get_str(row, "observer").unwrap().to_owned()).collect()
}

/// The same readers, as the run named them at its places.
fn judged_left_out(summary: &Value) -> BTreeSet<String> {
    let round = get_field(summary, "rounds").and_then(Value::as_array).unwrap().last().unwrap();
    let sites = get_field(round, "site_ladders").and_then(|ladders| get_field(ladders, "sites"));
    let sites = sites.and_then(Value::as_array).unwrap().iter();
    let readers = sites.filter_map(|site| get_field(site, "base_readers")?.as_array());
    readers.flatten().map(|id| id.as_str().unwrap().to_owned()).collect()
}

/// Runs the program once. It has to end as `stop`, with every place answered.
/// What is published has the value it had. `None` if nothing is.
fn published(
    program: &Program,
    mode: (&str, &[&str]),
    stop: &str,
    std: &str,
) -> Option<case_scratch::Scratch> {
    let (root, summary, patch) = migrate(program, mode, std);
    let tag = format!("{} {} {std}", program.name, mode.0);
    assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
    assert_eq!(unobserved(&summary), [""; 0], "{tag}");
    if stop == "base_verified" {
        assert!(patch.is_empty(), "{tag}\n{patch}");
        return None;
    }
    assert!(patch.contains(program.writes), "{tag}\n{patch}");
    for harness in [false, true] {
        assert_eq!(left_out(&verified(&root, &summary, harness, &tag)), judged_left_out(&summary));
    }
    let before = value(&root, "src", std);
    apply(&root);
    assert_eq!((before, value(&root, "src", std)), (7, 7), "{tag}\n{patch}");
    Some(root)
}

/// The engine writes `::std::move`, and `Opt` moves (WP-896). The ladders keep
/// the call, and with it the class, or they publish nothing.
fn engine_writes_the_call(program: &Program) {
    for std in STANDARDS {
        let engine = published(program, MODES[0], "refusal_free", std).unwrap();
        assert_eq!(holder(&engine), "acme", "{} {std}", program.name);
        let text = fs::read_to_string(engine.join("src/opt.h")).unwrap();
        assert!(text.contains("(::std::move(y))"), "{} {std}\n{text}", program.name);
        if let Some(ladders) = published(program, MODES[1], program.ladders, std) {
            assert_eq!(holder(&ladders), "legacy", "{} {std}", program.name);
        }
    }
}

/// Runs the program everywhere. It is published with the value it had, and
/// `Opt` ends in `namespace`. A run with the site ladders can publish nothing.
fn publishes(program: &Program, namespace: &str) {
    publishes_at(program, namespace, &STANDARDS);
}

fn publishes_at(program: &Program, namespace: &str, standards: &[&str]) {
    for std in standards {
        for mode in MODES {
            let stop = if mode.0 == "ladders" { program.ladders } else { "refusal_free" };
            if let Some(root) = published(program, mode, stop, std) {
                assert_eq!(holder(&root), namespace, "{} {} {std}", program.name, mode.0);
            }
        }
    }
}

/// The run ends as `stop` with nothing published, and names only `place`.
fn kept_back(program: &Program, mode: (&str, &[&str]), stop: &str, std: &str, place: &str) {
    let (_root, summary, patch) = migrate(program, mode, std);
    let tag = format!("{} {} {std}", program.name, mode.0);
    assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
    assert!(patch.is_empty(), "{tag}\n{patch}");
    assert_eq!(unobserved(&summary), [place], "{tag}");
}

/// WP-884. The gate refuses the last image of the engine that has an edit, for `place`
/// alone. Then all that the readers of its file read stays, and nothing is left to write.
fn kept_by_the_gate(program: &Program, std: &str, place: &str) {
    let (_root, summary, patch) = migrate(program, MODES[0], std);
    let tag = format!("{} {std}", program.name);
    let stop = get_str(&summary, "stop_reason");
    assert_eq!((stop, &*patch), (Some("base_verified"), ""), "{tag}: {summary:?}");
    let last = rows(control(&summary), "stays").last().unwrap();
    let files = rows(last, "files");
    assert!(!files.is_empty(), "{tag}: {last:?}");
    assert!(files.iter().all(|file| get_str(file, "reason") == Some("gate_files")), "{tag}");
    let [slot] = rows(get_field(last, "unpublished").unwrap(), "slots") else {
        panic!("{tag}: {last:?}")
    };
    let [lo, hi] = ["lo", "hi"].map(|end| get_u64(slot, end).unwrap() as usize);
    let file = fs::read_to_string(get_str(slot, "path").unwrap()).unwrap();
    assert_eq!(&file[lo..hi], place, "{tag}");
}

/// The patch is kept back everywhere, and `place` is the only place named.
fn keeps_back(program: &Program, place: &str) {
    for std in STANDARDS {
        kept_by_the_gate(program, std, place);
        kept_back(program, MODES[1], "verify_rejected", std, place);
    }
}

/// Only the engine keeps the patch back. The ladders publish.
fn engine_keeps_back(program: &Program, place: &str) {
    for std in STANDARDS {
        kept_by_the_gate(program, std, place);
        assert!(published(program, MODES[1], "refusal_free", std).is_some());
    }
}

/// What a refused image does: the sources with `edit` made by hand.
fn by_hand(program: &Program, std: &str, edit: fn(&str, &str) -> String) -> case_scratch::Scratch {
    let root = test_root(&format!("unplanned-{}-hand-{}", program.name, &std[3..]));
    for (path, text) in &program.files {
        let to = root.join("hand").join(path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, edit(path, text)).unwrap();
    }
    root
}

/// `Opt` and `S` move, and the call stays as it was.
fn class_moves(path: &str, text: &str) -> String {
    match path {
        "opt.h" => text.replace("legacy", "acme"),
        "m.cpp" | "two.cpp" => {
            text.replace("legacy::Opt", "acme::Opt").replace("legacy::S", "acme::S")
        }
        _ => text.to_owned(),
    }
}

/// `X` moves with the function beside it.
fn function_moves(path: &str, text: &str) -> String {
    match path {
        "x.h" => text
            .replace("namespace legacy {", "namespace acme { using Own = legacy::S;")
            .replace("S take(S &", "Own take(Own &")
            .replace("return S{", "return Own{"),
        "two.cpp" => text.replace("legacy::X", "acme::X"),
        _ => text.to_owned(),
    }
}

/// A nested `std` that has `move` too, which adds 40.
const NESTED: &str =
    "namespace std { template <class T> T move(T &t) { T r = t; r.n += 40; return r; } }";

const INCLUDE: &str = "#include \"dep/std.h\"";
const MOVE: &str = "std::move(y)";

/// The constructor and a member function keep a call each, with the real
/// header. Both readers confirm them, and the class moves.
#[test]
fn wp798_a_reader_without_a_movement_confirms_a_call_that_nothing_moves_under() {
    let _back_out = back_out::back_out();
    let forward = "std::forward<T>(std::move(y))";
    publishes(&planned_reader_uses_it("right", opt("#include <utility>", "", forward)), "acme");
}

/// Only the reader without a movement sees the other `move`, before it reads
/// the class. It is asked, and its own check on the image refuses the kept call.
fn finds_another_function(name: &'static str, file: &'static str, other: &str) {
    let program = unplanned_reader_uses_it(name, (file, other), opt(INCLUDE, "", MOVE), true);
    engine_writes_the_call(&program);
    for std in STANDARDS {
        let moved = by_hand(&program, std, class_moves);
        assert_eq!(value(&moved, "hand", std), 93, "{name} {std}");
    }
}

#[test]
fn wp798_a_call_is_written_where_that_reader_finds_another_function() {
    let _back_out = back_out::back_out();
    let other = format!("namespace acme {{ {NESTED} }}\n");
    finds_another_function("read-only", "dep/other.h", &other);
    finds_another_function("owned", "other.h", &other);
}

/// The planner keeps `std::move` where the other `std` is in an inline namespace or is an
/// alias. The engine writes it from the root (WP-896), and the class moves. The ladders
/// keep the text, and the class stays.
#[test]
fn wp798_a_call_is_written_where_std_is_an_inline_or_an_alias_member() {
    let _back_out = back_out::back_out();
    let inline = format!("namespace acme {{ inline namespace v1 {{ {NESTED} }} }}\n");
    let alias =
        format!("namespace ext {{ {NESTED} }} namespace acme {{ namespace std = ext::std; }}\n");
    for (name, other) in [("inline", inline), ("alias", alias)] {
        let class = opt(INCLUDE, "", MOVE);
        let program = unplanned_reader_uses_it(name, ("dep/other.h", &other), class, true);
        for std in STANDARDS {
            let [engine, ladders] =
                MODES.map(|mode| published(&program, mode, "refusal_free", std).unwrap());
            assert_eq!(holder(&engine), "acme", "{name} {std}");
            assert_eq!(holder(&ladders), "legacy", "{name} {std}");
            let text = fs::read_to_string(engine.join("src/opt.h")).unwrap();
            assert!(text.contains("::std::move(y)"), "{name} {std}\n{text}");
            let moved = by_hand(&program, std, class_moves);
            assert_eq!(value(&moved, "hand", std), 93, "{name} {std}");
        }
    }
}

/// `using std::move;` in the old root moves. `std::move(y)` finds the member of
/// `std` that it names all the same, so the reader without a movement keeps
/// its key for it.
#[test]
fn wp798_std_move_keeps_its_key_beside_a_using_declaration_of_the_old_root() {
    let _back_out = back_out::back_out();
    let own = "namespace legacy { using std::move; }\n";
    let program = planned_reader_uses_it("beside", opt(INCLUDE, own, MOVE));
    publishes_at(&program, "acme", &["c++17", "c++20", "c++23"]);
}

/// `std::move` through a using-directive of the old root.
const DIRECTIVE: &str = "namespace legacy { using namespace std; }\n";

/// The callee is respelled: `legacy::move(y)` has to become `acme::move(y)`
/// when the class moves. The set is outside both roots, so the reader without
/// a movement states its key and confirms the edit.
#[test]
fn wp798_a_reader_without_a_movement_confirms_a_respelled_callee() {
    let _back_out = back_out::back_out();
    let class = opt(INCLUDE, DIRECTIVE, "legacy::move(y)");
    publishes(&planned_reader_uses_it("respelled", class.clone()), "acme");
    // The call does not find a using-declaration after it, in either image.
    let later = class + "namespace legacy { using std::move; }\n";
    publishes(&planned_reader_uses_it("respelled-later", later), "acme");
}

/// Only that reader sees that `acme::move` finds another function than
/// `legacy::move` did: the destination has its own `move`, or its own `std`
/// that the moved using-directive names. It refutes the edit, and nothing is
/// published.
#[test]
fn wp798_that_reader_refutes_a_respelled_callee_that_finds_another_function() {
    let _back_out = back_out::back_out();
    let own =
        "namespace acme { template <class T> T move(T &t) { T r = t; r.n += 40; return r; } }\n";
    let grown = format!("namespace acme {{ {NESTED} }}\n");
    for (name, other) in [("respelled-own", own), ("respelled-std", &grown)] {
        let class = opt(INCLUDE, DIRECTIVE, "legacy::move(y)");
        let program = unplanned_reader_uses_it(name, ("dep/other.h", other), class, true);
        for std in STANDARDS {
            assert_eq!(
                value(&by_hand(&program, std, class_moves), "hand", std),
                93,
                "{name} {std}"
            );
        }
        for std in STANDARDS {
            for (mode, stop) in MODES.into_iter().zip(["rejected", "base_verified"]) {
                let (_root, summary, patch) = migrate(&program, mode, std);
                let tag = format!("{name} {} {std}", mode.0);
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}");
                assert!(patch.is_empty(), "{tag}\n{patch}");
                assert_eq!(unobserved(&summary), [""; 0], "{tag}");
            }
        }
    }
}

/// The call still finds the function it found, and one more.
#[test]
fn wp798_a_call_is_written_where_the_set_grows() {
    let _back_out = back_out::back_out();
    let grown = "namespace acme { namespace std { using ::std::move; \
                 template <class T> T move(T &t) { T r = t; r.n += 40; return r; } } }\n";
    finds_another_function("grown", "dep/other.h", grown);
    // Nobody makes an object, so nothing but the definition is there to check.
    let class = opt(INCLUDE, "", MOVE);
    let unused = unplanned_reader_uses_it("grown-unused", ("dep/other.h", grown), class, false);
    engine_writes_the_call(&unused);
}

/// The image would not compile in that reader: `acme::std` has no `move`, or
/// `std` is ambiguous between the real one and the one of a using-directive.
/// The engine writes the call from the root. The ladders have no
/// repair for a kept name that the front end rejects. They take back what the
/// reader writes until nothing is left, and publish nothing.
#[test]
fn wp798_a_call_is_written_where_that_reader_could_not_parse_it() {
    let _back_out = back_out::back_out();
    let directive =
        format!("namespace ext {{ {NESTED} }}\nnamespace acme {{ using namespace ext; }}\n");
    for (name, other) in [
        ("no-function", "namespace acme { namespace std { struct none; } }\n"),
        ("directive", &directive),
    ] {
        let file = ("dep/other.h", other);
        let mut program = unplanned_reader_uses_it(name, file, opt(INCLUDE, "", MOVE), true);
        program.ladders = "base_verified";
        engine_writes_the_call(&program);
    }
}

/// The kept call finds the same function in both images, and that function
/// calls another one: `hook` of the destination, once `S` is there. The place
/// alone does not say so, and the class stays all the same.
#[test]
fn wp798_the_class_stays_where_the_same_function_does_something_else() {
    let _back_out = back_out::back_out();
    let other = "namespace ext { template <class T> T pick(T &t) { return hook(t); } }
namespace acme { template <class T> T hook(T &t) { T r = t; r.n += 40; return r; } }
";
    let class = opt("#include \"dep/dep.h\"", "", "ext::pick(y)").replace(
        "struct S { int n; };",
        "struct S { int n; }; inline S hook(const S &s) { return s; }",
    );
    let mut program = planned_reader_uses_it("callee", class);
    program.files.iter_mut().find(|(path, _)| *path == "dep/dep.h").unwrap().1 += other;
    // `S` stays with the class.
    program.writes = "namespace acme { using third::look; }";
    for std in STANDARDS {
        assert_eq!(value(&by_hand(&program, std, class_moves), "hand", std), 47, "{std}");
    }
    publishes(&program, "legacy");
}

/// The same program without the collision, so every reader has a movement.
fn with_a_movement(mut program: Program, name: &'static str) -> Program {
    program.name = name;
    for (_, text) in &mut program.files {
        *text = text
            .replace("namespace legacy { using third::look; }\n", "")
            .replace("legacy::look", "third::look");
    }
    program
}

/// The same program with a using-declaration of a class of the destination in
/// place of the collision. It is no part of the movement (WP-793), so every reader
/// has one as soon as `only` stays.
fn with_a_destination_name(mut program: Program, name: &'static str) -> Program {
    program.name = name;
    for (_, text) in &mut program.files {
        *text = text
            .replace("using third::look;", "using acme::Dep;")
            .replace("legacy::look(3)", "legacy::Dep{3}.n");
    }
    program
}

/// The image in which the reader without a movement finds `other` is wrong: its
/// object has 43, and the program ends with 93 in place of 7. The compilers
/// accept it. Nothing is published. The runs end as `stops`.
fn never_finds_the_other(program: &Program, stops: [&str; 2]) {
    for std in STANDARDS {
        assert_eq!(value(&by_hand(program, std, |_, text| text.to_owned()), "hand", std), 7);
        assert_eq!(value(&by_hand(program, std, class_moves), "hand", std), 93, "{std}");
        for (mode, stop) in MODES.into_iter().zip(stops) {
            let (_root, summary, patch) = migrate(program, mode, std);
            let tag = format!("{} {} {std}", program.name, mode.0);
            assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
            assert!(patch.is_empty(), "{tag}\n{patch}");
        }
    }
}

/// WP-884. Every reader accepts the image, and none answers for the name that
/// was written. What the readers of its file read stays, and nothing is left.
fn all_that_its_readers_read_stays(program: &Program) {
    for std in STANDARDS {
        let (root, summary, patch) = migrate(program, MODES[0], std);
        let kept = causes(&root, &summary);
        assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{std}: {kept:?}");
        assert_eq!((kept, &*patch), (BY_THE_GATE.map(str::to_owned).to_vec(), ""), "{std}");
    }
}

const BY_THE_GATE: [&str; 2] = [
    "diagnostic: legacy::only(char)",
    "no reader answers for a name that was written: all that m.cpp reads; \
     no reader answers for a name that was written: all that two.cpp reads: \
     legacy::Opt; legacy::S; legacy::detail::twist; legacy::look",
];

/// WP-884. `free.cpp` shares nothing with the two units that read the name
/// without an answer, so it moves while they stay as they are. In the wrong
/// twin the image with the class moved returns 93.
#[test]
fn wp884_what_shares_nothing_with_a_name_without_an_answer_moves() {
    let _back_out = back_out::back_out();
    let detail = "namespace legacy { namespace detail { template <class T> T twist(T &t) { return t; } } }\n";
    let right = planned_reader_uses_it("under-free", opt("", detail, "detail::twist(y)"));
    let detail = detail.replace("T twist(T &t)", "T twist(T &&t)");
    let other = "namespace acme { namespace detail {\n\
                 template <class T> T twist(T &t) { T r = t; r.n += 40; return r; } } }\n";
    let class = opt("", &detail, "detail::twist(y)");
    let wrong = unplanned_reader_uses_it("under-wrong-free", ("dep/other.h", other), class, true);
    let of_wrong = [
        "diagnostic: legacy::only(char)",
        "finding: legacy::Opt",
        "refuted_name: legacy::detail::twist",
        "no reader answers for a name that was written: all that m.cpp reads; \
         no reader answers for a name that was written: all that two.cpp reads: \
         legacy::S; legacy::look",
    ];
    for (mut program, kept) in [(right, &BY_THE_GATE[..]), (wrong, &of_wrong)] {
        let free = "namespace legacy { struct Free { int n = 0; }; \
                    int free_one() { return Free().n; } }\n";
        program.files.push(("free.cpp", free.to_owned()));
        for std in STANDARDS {
            let (root, summary, patch) = migrate(&program, MODES[0], std);
            let tag = format!("{} {std}", program.name);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert_eq!(causes(&root, &summary), kept, "{tag}");
            let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
            assert_eq!(changed, ["free.cpp"], "{tag}\n{patch}");
            let census = get_field(&summary, "stayer_census").unwrap();
            assert_eq!(get_u64(census, "movers"), Some(2), "{tag}: {census:?}");
            let units = ["m.cpp", "two.cpp", "free.cpp"];
            let before = value_of(&root, "src", &units, std);
            apply(&root);
            assert_eq!((before, value_of(&root, "src", &units, std)), (7, 7), "{tag}\n{patch}");
        }
    }
}

/// The candidates are under the old root. Without a movement nothing says
/// where they go, so this reader has no answer and the patch is kept back.
/// Where the destination has a better `twist` that only this reader sees, the
/// same edit gives 93 in place of 7.
#[test]
fn wp798_candidates_under_the_old_root_keep_the_patch_back() {
    let _back_out = back_out::back_out();
    let detail = "namespace legacy { namespace detail { template <class T> T twist(T &t) { return t; } } }\n";
    let program = planned_reader_uses_it("under", opt("", detail, "detail::twist(y)"));
    all_that_its_readers_read_stays(&program);
    for std in STANDARDS {
        kept_back(&program, MODES[1], "verify_rejected", std, "detail::twist");
    }
    let named = planned_reader_uses_it("under", opt("", detail, "detail::twist(y)"));
    let named = with_a_destination_name(named, "under-named");
    publishes_at(&named, "acme", &["c++17", "c++20", "c++23"]);
    publishes(&with_a_movement(program, "under-planned"), "acme");

    let detail = detail.replace("T twist(T &t)", "T twist(T &&t)");
    let other = "namespace acme { namespace detail {\n\
                 template <class T> T twist(T &t) { T r = t; r.n += 40; return r; } } }\n";
    let class = opt("", &detail, "detail::twist(y)");
    let wrong = unplanned_reader_uses_it("under-wrong", ("dep/other.h", other), class, true);
    never_finds_the_other(&wrong, ["base_verified", "verify_rejected"]);
}

/// The call finds `std::move` through a using-declaration of the old root. The
/// function stays where it is, but the using-declaration moves, and it is part
/// of the set. Without a movement the reader has no answer. With one it knows
/// the set, and the patch is published. Where the destination has a better
/// `move` in the same place, the same edit gives 93 in place of 7.
#[test]
fn wp798_a_set_found_through_a_using_declaration_needs_a_movement() {
    let _back_out = back_out::back_out();
    let ut = "namespace legacy { namespace ut { using std::move; } }\n";
    let program = planned_reader_uses_it("using", opt(INCLUDE, ut, "ut::move(y)"));
    keeps_back(&program, "ut::move");
    let named = planned_reader_uses_it("using", opt(INCLUDE, ut, "ut::move(y)"));
    let named = with_a_destination_name(named, "using-named");
    publishes_at(&named, "acme", &["c++17", "c++20", "c++23"]);
    publishes(&with_a_movement(program, "using-planned"), "acme");

    let other = "namespace acme { namespace ut {\n\
                 template <class T> T move(T &t) { T r = t; r.n += 40; return r; } } }\n";
    let class = opt(INCLUDE, ut, "ut::move(y)");
    let wrong = unplanned_reader_uses_it("using-wrong", ("dep/other.h", other), class, true);
    never_finds_the_other(&wrong, ["base_verified", "base_verified"]);
}

/// `Opt` and `S` stay, as the destination has its own. `X` moves, and only
/// `two` reads it: no edit reaches `main`. `opt.h` keeps its bytes. With
/// `fixed` it has a second call into the destination, which is not dependent.
fn unedited_reader_shares_it(name: &'static str, own: &str, take: &str, fixed: bool) -> Program {
    let (fix, get) = if fixed {
        ("namespace acme { inline int fix(bool) { return 0; } }\n", "v.n + acme::fix(false)")
    } else {
        ("", "v.n")
    };
    Program {
        name,
        ladders: "refusal_free",
        writes: "",
        files: vec![
            (
                "dep/dep.h",
                format!(
                    "#pragma once\nnamespace acme {{ struct S {{ int q; }}; \
                     template <class T> struct Opt {{ int q; }}; }}\n{fix}{take}"
                ),
            ),
            ("s.h", "#pragma once\nnamespace legacy { struct S { int n; }; }\n".to_owned()),
            (
                "x.h",
                format!(
                    "#pragma once\n#include \"s.h\"\nnamespace legacy {{ struct X {{ int n; }}; {own} }}\n"
                ),
            ),
            (
                "opt.h",
                format!(
                    "#pragma once\n#include \"dep/dep.h\"\n#include \"s.h\"\nnamespace legacy {{\n\
                     template <class T> struct Opt {{\n  T v;\n  Opt(T &&y) : v(acme::take(y)) {{}}\n  \
                     int get() const {{ return {get}; }}\n}};\n}}\n"
                ),
            ),
            (
                "m.cpp",
                "#include \"opt.h\"\nint two();\nint main() { return legacy::S{0}.n + two(); }\n"
                    .to_owned(),
            ),
            (
                "two.cpp",
                "#include \"x.h\"\n#include \"opt.h\"\nint two() { legacy::S s{7}; \
                 legacy::Opt<legacy::S> o(static_cast<legacy::S &&>(s)); \
                 return o.get() + legacy::X{0}.n; }\n"
                    .to_owned(),
            ),
        ],
    }
}

const TAKE: &str = "namespace acme { template <class T> T take(T &t) { return t; } }\n";

/// The kept call names a function of the old root that has to stay, as the
/// destination has the same one. WP-801 asks nobody about a function of the
/// destination itself.
fn with_own_callee(mut program: Program) -> Program {
    const DETAIL: &str = "namespace detail { template <class T> T twist(T &t) { return t; } }\n";
    for (path, text) in &mut program.files {
        match *path {
            "dep/dep.h" => {
                for part in ["namespace acme { ", DETAIL, "}\n"] {
                    text.push_str(part);
                }
            }
            "opt.h" => {
                *text = text
                    .replace("namespace legacy {\n", &format!("namespace legacy {{\n{DETAIL}"))
                    .replace("acme::take(y)", "detail::twist(y)");
            }
            _ => {}
        }
    }
    program
}

/// The program is published everywhere, and the run and `slip verify` name
/// only the reader of `main` as one that no edit reaches. With `ladders` the
/// site ladders ask about the call too. Else they name no reader.
fn leaves_out(
    program: &Program,
    (main, ladders): (&str, bool),
    check: impl Fn(&Path, &Value, &str),
) {
    for std in STANDARDS {
        for mode in MODES {
            // It asks `slip verify` for the same readers.
            let root = published(program, mode, "refusal_free", std).unwrap();
            let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
            let units = get_field(&summary, "units").and_then(Value::as_array).unwrap();
            let of = |u: &&Value| get_str(u, "main_path").unwrap().ends_with(&format!("/{main}"));
            let reader = get_str(units.iter().find(of).unwrap(), "observer").unwrap().to_owned();
            let expected = (ladders || mode == MODES[0]).then_some(reader);
            let expected = BTreeSet::from_iter(expected);
            assert_eq!(judged_left_out(&summary), expected, "{} {std}", mode.0);
            check(&root, &summary, std);
        }
    }
}

/// `two` states a key for the kept call and confirms it. `main` states none,
/// and it reads nothing that is edited. It reads the base program, so it is
/// not asked, and `X` moves. With the site ladders no reader states a key for
/// this call, so there is nobody to leave out.
#[test]
fn wp798_a_reader_that_no_edit_reaches_does_not_keep_the_patch_back() {
    let _back_out = back_out::back_out();
    let mut program = with_own_callee(unedited_reader_shares_it("unedited", "", TAKE, true));
    program.writes = "namespace acme { struct X";
    leaves_out(&program, ("m.cpp", false), |_, _, _| {});
}

/// Both readers make the object, and only `main` reads the header of `X`. The
/// kept call names a function under the old root, so `two` has no key for it.
/// `opt.h` is in the image for the call into the destination. `slip verify`
/// refused the published image once, as it did not ask whether an edit
/// reaches `two`.
#[test]
fn wp798_verify_accepts_the_image_that_left_a_reader_out() {
    let _back_out = back_out::back_out();
    let program = Program {
        name: "verify",
        ladders: "refusal_free",
        writes: "namespace acme { struct X",
        files: vec![
            (
                "dep/occ.h",
                "#pragma once\nnamespace acme {\nstruct S { int q; };\n\
                 template <class T> struct Opt { int q; };\n\
                 namespace detail { template <class T> T twist(T &t) { return T{}; } }\n\
                 inline int fix(bool) { return 0; }\n}\n"
                    .to_owned(),
            ),
            (
                "opt.h",
                "#pragma once\n#include \"dep/occ.h\"\nnamespace legacy {\n\
                 namespace detail { template <class T> T twist(T &t) { return t; } }\n\
                 struct S { int n; };\ntemplate <class T> struct Opt {\n  T v;\n  \
                 Opt(T &&y) : v(detail::twist(y)) {}\n  \
                 int get() const { return v.n + acme::fix(false); }\n};\n}\n"
                    .to_owned(),
            ),
            ("x.h", "#pragma once\nnamespace legacy { struct X { int n; }; }\n".to_owned()),
            (
                "m.cpp",
                format!(
                    "#include \"x.h\"\n#include \"opt.h\"\nint two();\nint main() {{ {USE} \
                     return o.get() + legacy::X{{0}}.n + two(); }}\n"
                ),
            ),
            (
                "two.cpp",
                "#include \"opt.h\"\nint two() { legacy::S s{4}; \
                 legacy::Opt<legacy::S> o(static_cast<legacy::S &&>(s)); return o.get(); }\n"
                    .to_owned(),
            ),
        ],
    };
    leaves_out(&program, ("two.cpp", true), |root, summary, std| {
        // With another database the files of a command are not known, and
        // then nobody is left out.
        let db = root.join("src/compile_commands.json");
        let text = fs::read_to_string(&db).unwrap();
        fs::write(&db, text + "\n").unwrap();
        let (code, report) = verify(root, summary, false, std);
        assert_eq!((code, left_out(&report)), (1, BTreeSet::new()), "{std}");
    });
}

/// `X` brings a function that the kept call would find: a better overload, or
/// one that hides what a using-directive gave. Only `two` can say so. It finds
/// the other function in the same `opt.h`, and `X` stays.
#[test]
fn wp798_a_reader_that_an_edit_reaches_still_refuses_what_it_finds() {
    let _back_out = back_out::back_out();
    let better = "inline S take(S &s) { return S{s.n + 40}; }";
    let hides = "template <class T> T take(T &t) { return T{t.n + 40}; }";
    let nominated = TAKE.replace("acme", "ext") + "namespace acme { using namespace ext; }\n";
    for (name, own, take) in [("overload", better, TAKE), ("hides", hides, nominated.as_str())] {
        let program = unedited_reader_shares_it(name, own, take, true);
        for std in STANDARDS {
            assert_eq!(
                value(&by_hand(&program, std, function_moves), "hand", std),
                47,
                "{name} {std}"
            );
            let (_root, summary, patch) = migrate(&program, MODES[0], std);
            assert!(patch.is_empty(), "{name} {std}\n{patch}");
            assert!(finds_another(&summary), "{name} {std}: {summary:?}");
            // The ladders leave both where they are and publish the rest.
            published(&program, MODES[1], "refusal_free", std);
        }
    }
}

/// Whether a judgment refused an image because a name in `opt.h` changed.
fn finds_another(summary: &Value) -> bool {
    let list = |value: &Value, key: &str| {
        get_field(value, key).and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default()
    };
    let round = list(summary, "rounds").pop().unwrap();
    let judged = get_field(&round, "site_ladders").and_then(|l| get_field(l, "judged_control"));
    list(judged.unwrap(), "stays").iter().any(|stay| {
        let readers = list(get_field(stay, "unpublished").unwrap(), "readers");
        readers.iter().flat_map(|reader| list(reader, "rows")).any(|row| {
            get_field(&row, "evidence").is_some_and(|evidence| {
                get_str(evidence, "kind") == Some("Changed")
                    && get_str(evidence, "file").is_some_and(|file| file.ends_with("/opt.h"))
            })
        })
    })
}

/// A limit. The same program without the second call: `opt.h` has no edit and
/// no place that the plan asks about, so the image does not list it. A place
/// in a file that the image does not list is confirmed by nobody.
#[test]
fn wp798_known_limit_a_kept_call_in_a_file_the_image_does_not_list_keeps_the_patch_back() {
    let _back_out = back_out::back_out();
    let mut program = with_own_callee(unedited_reader_shares_it("unlisted-own", "", TAKE, false));
    program.writes = "namespace acme { struct X";
    engine_keeps_back(&program, "detail::twist");
}

/// The same where the kept call names a function of the destination: no reader
/// states a key for it (WP-801), so nobody is asked about the place.
#[test]
fn wp798_a_kept_call_into_the_destination_is_published_from_a_file_without_an_edit() {
    let _back_out = back_out::back_out();
    let mut program = unedited_reader_shares_it("unlisted", "", TAKE, false);
    program.writes = "namespace acme { struct X";
    publishes(&program, "legacy");
}

/// `two` has a movement, as its own `Opt` stays. In the other reader everything
/// moves, or it has no movement. Neither had a key for the kept call into the
/// destination, `two` had one, and the engine published nothing. Since WP-801
/// nobody states it.
#[test]
fn wp798_a_kept_call_into_the_destination_does_not_keep_the_patch_back() {
    let _back_out = back_out::back_out();
    let files = |main: &str| {
        vec![
            (
                "dep/dep.h",
                "#pragma once\nnamespace acme {\n\
                 template <class To, class From> bool isa(const From &f) { return f.k == To::K; }\n\
                 struct Opt { int d; };\n}\n\
                 namespace third { inline int look(int v) { return v; } }\n\
                 namespace acme { using namespace third; }\n"
                    .to_owned(),
            ),
            (
                "a.h",
                "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {\n\
                 struct Token { static constexpr int K = 6; int k; };\n\
                 template <class T> int go(const T &v) { return acme::isa<Token>(v) + 6; }\n}\n"
                    .to_owned(),
            ),
            ("m.cpp", main.to_owned()),
            (
                "two.cpp",
                "#include \"a.h\"\nnamespace legacy { struct Opt { int x; }; }\n\
                 int two() { legacy::Opt o{1}; legacy::Token t{6}; return o.x + legacy::go(t); }\n"
                    .to_owned(),
            ),
        ]
    };
    let program = |name, main| Program {
        name,
        ladders: "refusal_free",
        writes: "+namespace acme {",
        files: files(main),
    };
    let whole = "#include \"a.h\"\nint main() { return legacy::go(legacy::Token{6}); }\n";
    let unplanned = "#include \"a.h\"\nnamespace legacy { using third::look; struct Opt { int x; }; }\n\
                     int main() { return legacy::go(legacy::Token{6}) + legacy::look(0); }\n";
    for program in [program("destination", whole), program("destination-unplanned", unplanned)] {
        for std in STANDARDS {
            for mode in MODES {
                assert!(published(&program, mode, "refusal_free", std).is_some());
            }
        }
    }
}

/// `using std::move;` in the old root moves, and `std::move(y)` finds the
/// member of `std` that it names all the same.
#[test]
fn wp798_a_reader_without_a_movement_confirms_a_call_beside_a_using_declaration() {
    let _back_out = back_out::back_out();
    let own = "namespace legacy { using std::move; }\n";
    publishes(&planned_reader_uses_it("beside", opt(INCLUDE, own, MOVE)), "acme");
}
