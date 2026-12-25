//! WP-798: a reader whose declarations give no selective move still says what
//! a kept dependent call finds, when nothing that moves is among it. Before,
//! that reader was not asked, and one such call kept the whole patch back.
//!
//! In every program `two.cpp` has no movement: `using acme::Dep;` in the old
//! root collides with the class it names, and `only` has to stay beside the
//! destination's own `only`. Each program runs in the engine and with the site
//! ladders, at C++17 and C++23, with `g++-13` as the command. The values are
//! those of clang++ and g++ 13.

use std::collections::BTreeSet;

use super::wp438_judge::run_configured;
use super::wp631_friend::exit;
use super::*;

const MODES: [(&str, &[&str]); 2] = [
    ("engine", &["--closed-world", "--placement-assumptions", "--judged-control"]),
    ("ladders", &["--closed-world", "--placement-assumptions", "--site-ladders"]),
];
const STANDARDS: [&str; 2] = ["c++17", "c++23"];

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
";

/// Leaves the reader without a movement.
const COLLISION: &str = "#pragma once
#include \"dep/dep.h\"
#include \"opt.h\"
namespace legacy { using acme::Dep; }
namespace legacy { inline int only(char) { return 1; } }
";

/// 4 in every image.
const SUM: &str = "legacy::Dep{3}.n + legacy::only('a')";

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
    let root = test_root(&format!("unplanned-{}-{}-{}", program.name, mode.0, &std[3..]));
    let main = &program.files.iter().find(|(path, _)| *path == "m.cpp").unwrap().1;
    let files: Vec<_> = program
        .files
        .iter()
        .filter(|(path, _)| *path != "m.cpp")
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let gcc = oracle::find_subject(&["g++-13", "g++"]).expect("a g++ on the PATH");
    let summary = run_configured(&root, "20", main, "", &files, mode.1, |db| {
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
    let gcc = oracle::find_subject(&["g++-13", "g++"]).expect("a g++ on the PATH");
    let exits: BTreeSet<_> = [oracle::oracle().link(), gcc.command()]
        .into_iter()
        .map(|compiler| exit(root, dir, &["m.cpp", "two.cpp"], compiler, std))
        .collect();
    assert_eq!(exits.len(), 1, "{dir} {std}: {exits:?}");
    *exits.first().unwrap()
}

fn apply(root: &Path) {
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

/// Runs the program everywhere. It is published with the value it had, and
/// `Opt` ends in `namespace`. A run with the site ladders can publish nothing.
fn publishes(program: &Program, namespace: &str) {
    for std in STANDARDS {
        for mode in MODES {
            let (root, summary, patch) = migrate(program, mode, std);
            let tag = format!("{} {} {std}", program.name, mode.0);
            let stop = if mode.0 == "ladders" { program.ladders } else { "refusal_free" };
            assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
            assert_eq!(unobserved(&summary), [""; 0], "{tag}");
            if stop == "base_verified" {
                assert!(patch.is_empty(), "{tag}\n{patch}");
                continue;
            }
            assert!(patch.contains(program.writes), "{tag}\n{patch}");
            let before = value(&root, "src", std);
            apply(&root);
            assert_eq!((before, value(&root, "src", std)), (7, 7), "{tag}\n{patch}");
            assert_eq!(holder(&root), namespace, "{tag}\n{patch}");
        }
    }
}

/// The patch is kept back everywhere, and `place` is the only place named.
fn keeps_back(program: &Program, place: &str) {
    for std in STANDARDS {
        for (mode, stop) in MODES.into_iter().zip(["gate_rejected", "verify_rejected"]) {
            let (_root, summary, patch) = migrate(program, mode, std);
            let tag = format!("{} {} {std}", program.name, mode.0);
            assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
            assert!(patch.is_empty(), "{tag}\n{patch}");
            assert_eq!(unobserved(&summary), [place], "{tag}");
        }
    }
}

/// What the refused image does: `Opt` and `S` moved by hand, the call as it was.
fn by_hand(program: &Program, std: &str) -> case_scratch::Scratch {
    let root = test_root(&format!("unplanned-{}-hand-{}", program.name, &std[3..]));
    for (path, text) in &program.files {
        let text = match *path {
            "opt.h" => text.replace("legacy", "acme"),
            path if path.ends_with(".cpp") => {
                text.replace("legacy::Opt", "acme::Opt").replace("legacy::S", "acme::S")
            }
            _ => text.clone(),
        };
        let path = root.join("hand").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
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
    let forward = "std::forward<T>(std::move(y))";
    publishes(&planned_reader_uses_it("right", opt("#include <utility>", "", forward)), "acme");
}

/// Only the reader without a movement sees the other `move`, before it reads
/// the class. It is asked, its own check on the image refuses, and the class
/// stays. Everything else is published.
#[test]
fn wp798_the_class_stays_where_that_reader_finds_another_function() {
    let inside = |open: &str, close: &str| format!("{open} {NESTED} {close}\n");
    let grown = "namespace acme { namespace std { using ::std::move; \
                 template <class T> T move(T &t) { T r = t; r.n += 40; return r; } } }\n";
    let owned = inside("namespace acme {", "}");
    for (name, file, other) in [
        ("read-only", "dep/other.h", owned.clone()),
        ("owned", "other.h", owned),
        ("inline", "dep/other.h", inside("namespace acme { inline namespace v1 {", "} }")),
        (
            "alias",
            "dep/other.h",
            inside("namespace ext {", "} namespace acme { namespace std = ext::std; }"),
        ),
        ("grown", "dep/other.h", grown.to_owned()),
    ] {
        let program = unplanned_reader_uses_it(name, (file, &other), opt(INCLUDE, "", MOVE), true);
        publishes(&program, "legacy");
        for std in STANDARDS {
            assert_eq!(value(&by_hand(&program, std), "hand", std), 93, "{name} {std}");
        }
    }
    // Nobody makes an object, so nothing but the definition is there to check.
    let program = unplanned_reader_uses_it(
        "grown-unused",
        ("dep/other.h", grown),
        opt(INCLUDE, "", MOVE),
        false,
    );
    publishes(&program, "legacy");
}

/// The image would not compile in that reader: `acme::std` has no `move`, or
/// `std` is ambiguous between the real one and the one of a using-directive.
/// The engine keeps the class and publishes the rest. The ladders have no
/// repair for a kept name that the front end rejects. They take back what the
/// reader writes until nothing is left, and publish nothing.
#[test]
fn wp798_the_class_stays_where_that_reader_could_not_parse_it() {
    let directive =
        format!("namespace ext {{ {NESTED} }}\nnamespace acme {{ using namespace ext; }}\n");
    for (name, other) in [
        ("no-function", "namespace acme { namespace std { struct none; } }\n"),
        ("directive", &directive),
    ] {
        let file = ("dep/other.h", other);
        let mut program = unplanned_reader_uses_it(name, file, opt(INCLUDE, "", MOVE), true);
        program.ladders = "base_verified";
        publishes(&program, "legacy");
    }
}

/// The kept call finds the same function in both images, and that function
/// calls another one: `hook` of the destination, once `S` is there. The place
/// alone does not say so, and the class stays all the same.
#[test]
fn wp798_the_class_stays_where_the_same_function_does_something_else() {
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
    program.writes = "namespace acme { using acme::Dep; }";
    for std in STANDARDS {
        assert_eq!(value(&by_hand(&program, std), "hand", std), 47, "{std}");
    }
    publishes(&program, "legacy");
}

/// The same program without the collision, so every reader has a movement.
fn with_a_movement(mut program: Program, name: &'static str) -> Program {
    program.name = name;
    for (_, text) in &mut program.files {
        *text = text
            .replace("namespace legacy { using acme::Dep; }\n", "")
            .replace("legacy::Dep", "acme::Dep");
    }
    program
}

/// The candidates are under the old root. Without a movement nothing says
/// where they go, so this reader has no answer and the patch is kept back.
#[test]
fn wp798_candidates_under_the_old_root_keep_the_patch_back() {
    let detail = "namespace legacy { namespace detail { template <class T> T twist(T &t) { return t; } } }\n";
    let program = planned_reader_uses_it("under", opt("", detail, "detail::twist(y)"));
    keeps_back(&program, "detail::twist");
    publishes(&with_a_movement(program, "under-planned"), "acme");
}

/// A limit. The call finds `std::move` through a using-declaration of the old
/// root. The function stays where it is, but the using-declaration moves, and
/// it is part of the set. The cause is not here: the front end counts
/// `using acme::Dep;` as a collision with `acme::Dep`, the class it names.
/// With a movement the reader knows the set, and the patch is published.
#[test]
fn wp798_known_limit_a_using_declaration_in_the_old_root_keeps_the_patch_back() {
    let ut = "namespace legacy { namespace ut { using std::move; } }\n";
    let program = planned_reader_uses_it("using", opt(INCLUDE, ut, "ut::move(y)"));
    keeps_back(&program, "ut::move");
    publishes(&with_a_movement(program, "using-planned"), "acme");
}
