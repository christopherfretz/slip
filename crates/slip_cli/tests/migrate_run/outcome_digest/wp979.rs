//! WP-979, `spec/landed/migrate/WP-979.md`: a reader that verify's records refuse is
//! asked of its outcome digest too. All programs are reduced from real code.
use super::super::emitted_images::{compiled_by, gccs};
use super::super::equal_undecided::value;
use super::super::wp438_judge::run_text;
use super::super::wp463_ladders;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
const MODES: [[&str; 2]; 2] = [FIRST, ONLY];
const STAYS: &str = "namespace legacy::vend { struct Handle {}; struct Missing {}; }\n";

/// A directive that names, by a macro, a namespace of which a part moves.
const DIRECTIVE: &str = "#include \"dep/dep.h\"
#define SHARED part::shared
namespace legacy::part::shared { struct Own { int n; }; }
namespace legacy {
using namespace SHARED;
int own(const Info *i) { return i ? i->v() : Own{0}.n; }
}
int main() { return legacy::own(nullptr); }\n";
const DIRECTIVE_DEP: &str = "namespace legacy::part::shared {
class Info { public: int v() const { return 1; } };
}\n";
const DIRECTIVE_ROWS: [&str; 2] = [
    "Added acme::<using_directive acme::part::shared (the part the rule moves)>",
    "Removed legacy::<using_directive legacy::part::shared>",
];

/// An assertion whose message has the text of a parameter list.
const MESSAGE: &str = "#include \"dep/dep.h\"
namespace legacy { struct Ctx { METHOD(bool, blocked, (const vend::Handle &)) }; }
int main() { return legacy::Ctx().blocked(legacy::vend::Handle()) ? 1 : 0; }\n";
const TEXT: &str = "#define TEXT(...) TEXT_I(__VA_ARGS__)
#define TEXT_I(...) #__VA_ARGS__\n";
const METHOD: &str = "#define METHOD(R, name, args) \\
  static_assert(true, TEXT(args) \" should be in parentheses.\"); \\
  R name args const { return R(); }\n";
const MESSAGE_ROWS: [&str; 3] = [
    "Added acme::Ctx::<static_assert>",
    "Changed legacy::Ctx",
    "Removed legacy::Ctx::<static_assert>",
];

/// The same, with a string made from a name.
const NAMED: &str = "#include \"dep/dep.h\"
void fail(const char *) {}
namespace legacy {
struct Ctx { METHOD(bool, blocked, (const vend::Handle &)) };
int check(int x) { if (x) fail(__PRETTY_FUNCTION__); return x; }
}
int main() { return legacy::Ctx().blocked(legacy::vend::Handle()) ? 1 : legacy::check(0); }\n";

/// A run of one program, whose commands have the standard `standard`.
struct Run<'a> {
    tag: &'a str,
    standard: &'a str,
    policy: &'static str,
    dep: String,
    main: &'a str,
}

impl<'a> Run<'a> {
    fn new(tag: &'a str, standard: &'a str, dep: &str, main: &'a str) -> Self {
        Self { tag, standard, policy: "", dep: format!("#pragma once\n{dep}"), main }
    }

    /// The two programs whose digest is equal though verify refuses them.
    fn equal(tag: &'a str, standard: &'a str) -> [(Self, &'static [&'static str]); 2] {
        let dep = format!("{TEXT}{METHOD}{STAYS}");
        [
            (Self::new(tag, standard, DIRECTIVE_DEP, DIRECTIVE), &DIRECTIVE_ROWS),
            (Self::new(tag, standard, &dep, MESSAGE), &MESSAGE_ROWS),
        ]
    }

    fn by(&self, compiler: impl FnOnce(&Path) -> String, options: &[&str]) -> Ended {
        self.beside(compiler, options, &[])
    }

    /// `more`: other files. One that is a source has a command of its own.
    fn beside(
        &self,
        compiler: impl FnOnce(&Path) -> String,
        options: &[&str],
        more: &[(&'static str, &str)],
    ) -> Ended {
        let files = [&[("m.cpp", self.main), ("dep/dep.h", &self.dep)], more].concat();
        let case = Case::with_policy(&format!("wp979-{}", self.tag), self.policy, &files);
        run_with(self.tag, &case, self.standard, compiler, options)
    }

    fn alone(&self, options: &[&str]) -> Ended {
        self.by(|tools| failing(tools).display().to_string(), options)
    }

    /// The image is published, builds, and returns what the source does.
    fn published(&self, ended: &Ended) {
        assert_eq!(ended.code, 0, "{}: {}", ended.ran.at, ended.out);
        assert!(ended.conflicts.is_none(), "{}", ended.ran.at);
        moved(&ended.ran, &clang(), self.standard, [0, 0]);
    }
}

fn of_clang(_: &Path) -> String {
    clang().path.display().to_string()
}

/// The rows of each overruled reader, by its main file.
pub(super) fn overruled(ended: &Ended) -> Vec<(&str, Vec<String>)> {
    let row = |row: &Value| {
        format!("{} {}", get_str(row, "kind").unwrap(), get_str(row, "entity").unwrap())
    };
    let readers = rows(&ended.ran.summary, "overruled_records").iter();
    let main = |of| Path::new(get_str(of, "reader").unwrap()).file_name().unwrap();
    readers
        .map(|of| (main(of).to_str().unwrap(), rows(of, "rows").iter().map(row).collect()))
        .collect()
}

/// Why each reader stays refused though its digest is equal.
fn but_refused(ended: &Ended) -> Vec<&str> {
    let of = get_field(&ended.ran.summary, "digest_equal_but_refused").unwrap();
    let named = rows(of, "named");
    assert_eq!(get_u64(of, "readers"), Some(named.len() as u64));
    named.iter().map(|of| get_str(of, "why").unwrap()).collect()
}

/// The summary has none of the fields of this file.
fn says_nothing_new(ended: &Ended) {
    let new = ["decided_by_digest_over_records", "overruled_records", "digest_equal_but_refused"];
    assert!(new.iter().all(|key| get_field(&ended.ran.summary, key).is_none()), "{}", ended.ran.at);
    assert!(!ended.out.contains("over_records"), "{}", ended.out);
}

/// Nothing is published. Class and kind of each item.
fn items(ended: &Ended) -> Vec<[&str; 2]> {
    assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}: {}", ended.ran.at, ended.out);
    rows(ended.conflicts.as_ref().unwrap(), "items").iter().map(what).collect()
}

fn kinds(of: &[&str]) -> Vec<String> {
    let mut kinds: Vec<_> =
        of.iter().map(|row| row.split(' ').next().unwrap().to_owned()).collect();
    kinds.sort();
    kinds
}

fn listed_kinds(ended: &Ended) -> Vec<String> {
    let mut kinds = Vec::new();
    for [class, kind] in items(ended) {
        assert_eq!(class, "proof", "{}", ended.out);
        kinds.push(kind.to_owned());
    }
    kinds.sort();
    kinds
}

pub(super) const PARTS: [&str; 4] =
    ["decided_by_digest_over_records", "decided_by_records", "decided_by_digest", "not_decided"];

/// Both programs are published without a compiler, and every refusing row is told. With
/// `off` they are refused for these rows, and nothing says a word of a digest.
#[test]
fn wp979_an_equal_digest_overrules_the_records() {
    for standard in STANDARDS {
        for (run, refusing) in Run::equal("equal", standard) {
            for mode in MODES {
                let ended = run.alone(&mode);
                run.published(&ended);
                assert_eq!(ended.table("refused", "equal"), 1, "{}", ended.out);
                let parts = PARTS.map(|key| ended.count(key).unwrap());
                assert_eq!(parts, [1, 0, 0, 0], "{}", ended.out);
                let [(main, told)] = &overruled(&ended)[..] else { panic!("{}", ended.out) };
                assert_eq!((*main, told.iter().eq(refusing)), ("m.cpp", true), "{told:?}");
                assert!(but_refused(&ended).is_empty(), "{}", ended.out);
                let first = ended.out.lines().next().unwrap();
                assert!(first.contains(", waived 0, records_overruled 1; 1 reader(s) "), "{first}");
                let line = "records overruled by an equal outcome digest: ";
                let line = ended.out.lines().find(|l| l.starts_with(line)).unwrap();
                assert!(refusing.iter().all(|row| line.contains(row)), "{line}");
            }
            for off in [&["--outcome-digest", "off"][..], &[]] {
                let ended = run.alone(off);
                assert_eq!(listed_kinds(&ended), kinds(refusing), "{}", ended.out);
                assert!(!ended.out.contains("digest"), "{}", ended.out);
                assert!(!ended.out.contains("overrul"), "{}", ended.out);
                says_nothing_new(&ended);
                assert_eq!(ended.count("decided_by_digest"), None);
            }
        }
    }
}

/// `--cross-check-compiled` asks the reader's own compiler, and each of these agrees.
#[test]
fn wp979_the_compilers_agree() {
    let compilers: Vec<_> =
        gccs("wp979_the_compilers_agree").into_iter().chain([clang()]).collect();
    for standard in STANDARDS {
        for (run, _) in Run::equal("agree", standard) {
            for compiler in &compilers {
                let files = [("m.cpp", run.main), ("dep/dep.h", &run.dep)];
                let case = Case::new(&format!("wp979-agree-{}", run.main.len()), &files);
                let options = [&JUDGED[..], &FIRST, &[CROSS]].concat();
                let (code, _, ran) = case.run_beside(compiler, standard, &options, "\"-c\"", &[]);
                assert_eq!(code, 0, "{}: {}", ran.at, ran.said);
                moved(&ran, compiler, standard, [0, 0]);
                let parts = PARTS.map(|key| get_u64(&ran.summary, key).unwrap());
                assert_eq!(parts, [1, 0, 0, 0], "{}", ran.at);
                assert_eq!(get_u64(&ran.summary, "front_end_reading_only"), Some(0), "{}", ran.at);
            }
        }
    }
}

/// A compiler that reads the image otherwise, or that fails on it, refuses the reader.
/// The list is that of the records.
#[test]
fn wp979_the_cross_check_can_refuse() {
    let valued = MESSAGE.replace("? 1 : 0", "? 1 : VALUE - 7");
    let main = format!("#ifndef VALUE\n#define VALUE 7\n#endif\n{valued}");
    let dep = format!("{TEXT}{METHOD}{STAYS}");
    let run = Run::new("differs", STANDARD, &dep, &main);
    for mode in MODES {
        let options = [&mode[..], &[CROSS]].concat();
        let differs = run.by(|tools| clang_for_images(tools, "-DVALUE=8"), &options);
        for (ended, words) in [(differs, "compiled code differs"), (run.alone(&options), "failed")]
        {
            assert_eq!(listed_kinds(&ended), kinds(&MESSAGE_ROWS), "{}", ended.out);
            let [why] = but_refused(&ended)[..] else { panic!("{}", ended.out) };
            assert!(
                why.starts_with("the outcome digest is equal, ") && why.contains(words),
                "{why}"
            );
            assert_eq!(ended.count("decided_by_digest_over_records"), Some(0));
            assert!(overruled(&ended).is_empty());
        }
    }
}

/// Where a string made from a name differs too, the digest is equal in core. That is one
/// item, and the line of WP-963 accepts it as it does for a reader that verify cannot
/// decide.
#[test]
fn wp979_a_name_in_a_string_needs_the_line() {
    let dep = format!("void fail(const char *);\n{TEXT}{METHOD}{STAYS}");
    for standard in STANDARDS {
        for mode in MODES {
            let mut run = Run::new("name", standard, &dep, NAMED);
            let ended = run.by(of_clang, &mode);
            assert_eq!(ended.table("refused", "equal_in_core"), 1, "{}", ended.out);
            assert_eq!(items(&ended), [["change/name_text", "name_text"]], "{}", ended.out);
            run.policy = "waive-class name-text \"names in the log only\"\n";
            let ended = run.by(of_clang, &mode);
            run.published(&ended);
            let parts = PARTS.map(|key| ended.count(key).unwrap());
            assert_eq!(parts, [1, 0, 0, 0], "{}", ended.out);
            // The line accepts it for its text over the rows of the records (WP-990).
            let [(main, told)] = &overruled(&ended)[..] else { panic!("{}", ended.out) };
            assert_eq!((*main, &told[..]), ("m.cpp", &MESSAGE_ROWS.map(str::to_owned)[..]));
            let first = "waived 0, records_overruled 1, waived_name_text 1 readers / 1 rows";
            assert!(ended.out.lines().next().unwrap().contains(first), "{}", ended.out);
            let alone = u64::from(mode == ONLY);
            assert_eq!(ended.count("front_end_reading_only"), Some(alone), "{}", ended.out);
            // It accepts nothing in an open world, nor with rows that are held.
            for held in [OPEN_WORLD, "--hold-unseen-rows"] {
                let ended = run.by(of_clang, &[&mode[..], &[held]].concat());
                assert_eq!(listed_kinds(&ended), kinds(&MESSAGE_ROWS));
            }
        }
    }
}

/// The image that verify refuses is another program, or one with a place that differs, and
/// the digest says so.
#[test]
fn wp979_what_differs_stays_refused() {
    let throws = |report: &str| {
        format!(
            "{STAYS}{report}#define CHECK_THROWS(stmt, exc) \\
  do {{ bool caught = false; try {{ stmt; }} catch (exc const &) {{ caught = true; }} \\
    if (!caught) report(\"Expected: \" #stmt \" throws \" #exc \".\"); }} while (false)\n"
        )
    };
    let checks = "#include \"dep/dep.h\"
namespace legacy {
void boom() { throw vend::Missing(); }
int run() { CHECK_THROWS(boom(), vend::Missing); return 0; }
}
int main() { return legacy::run(); }\n";
    // A place beside the text. The text alone is accepted (WP-982).
    let places = checks.replace("return 0;", "return vend::Missing(), __builtin_COLUMN() * 0;");
    // The destination has a function that the moved caller finds, and its own stays.
    let another = "namespace legacy { inline int f(int) { return 1; } }
namespace acme { inline int f(long) { return 2; } }
#define CALL_F(x) f(x)\n";
    let calls = "#include \"dep/dep.h\"
namespace legacy { int run() { return CALL_F(1); } }
int main() { return legacy::run() - 1; }\n";
    let size = METHOD.replace(
        "static_assert(true, TEXT(args) \" should be in parentheses.\");",
        "static constexpr unsigned long size = sizeof(TEXT(args));",
    );
    let sized = "#include \"dep/dep.h\"
namespace legacy { struct Ctx { METHOD(bool, blocked, (const vend::Handle &)) }; }
int main() { return legacy::Ctx().blocked(legacy::vend::Handle()) + legacy::Ctx::size - 22; }\n";
    let cases = [
        ("text", throws("inline void report(const char *) {}\n"), &*places, "equal_in_core"),
        ("length", throws("template <class T> void report(const T &) {}\n"), checks, "different"),
        ("another", another.to_owned(), calls, "different"),
        ("constant", format!("{TEXT}{size}{STAYS}"), sized, "different"),
    ];
    for (tag, dep, main, unit) in cases {
        for standard in STANDARDS {
            let run = Run::new(tag, standard, &dep, main);
            for mode in MODES {
                let ended = run.by(of_clang, &mode);
                assert_eq!(ended.table("refused", unit), 1, "{tag}: {}", ended.out);
                let listed = listed_kinds(&ended);
                assert!(listed.contains(&"Changed".to_owned()), "{tag}: {listed:?}");
                assert_eq!(ended.count("decided_by_digest_over_records"), Some(0));
                assert!(overruled(&ended).is_empty() && but_refused(&ended).is_empty());
            }
        }
    }
}

/// Without the promise that every build is seen nothing changes, and
/// `--hold-unseen-rows` keeps each reader that verify refuses.
#[test]
fn wp979_an_open_world_and_a_held_row_keep_the_refusal() {
    for (run, refusing) in Run::equal("held", STANDARD) {
        for mode in MODES {
            let open = run.by(of_clang, &[&mode[..], &[OPEN_WORLD]].concat());
            assert_eq!(listed_kinds(&open), kinds(refusing), "{}", open.out);
            assert_eq!(open.table("refused", "equal"), 1, "{}", open.out);
            says_nothing_new(&open);
            let held = run.by(of_clang, &[&mode[..], &["--hold-unseen-rows"]].concat());
            assert_eq!(listed_kinds(&held), kinds(refusing), "{}", held.out);
            let [why] = but_refused(&held)[..] else { panic!("{}", held.out) };
            assert!(why.contains("`--hold-unseen-rows`"), "{why}");
        }
    }
}

/// One refused reader keeps the image from being published. The summary names the other,
/// which has no item.
#[test]
fn wp979_an_overruled_reader_beside_a_refused_one() {
    // The size of the text is code (WP-982).
    let size = "#define SIZE(stmt) (static_cast<void>(stmt), sizeof(#stmt))\n";
    let dep = format!("{TEXT}{METHOD}{STAYS}{size}");
    let other = "#include \"dep/dep.h\"
namespace legacy { inline int say() { return SIZE(vend::Handle()); } }
int other() { return legacy::say(); }\n";
    for mode in MODES {
        let run = Run::new("two", STANDARD, &dep, MESSAGE);
        let ended = run.beside(of_clang, &mode, &[("other.cpp", other)]);
        assert_eq!(listed_kinds(&ended), ["Changed"], "{}", ended.out);
        let list = ended.conflicts.as_ref().unwrap();
        let [item] = rows(list, "items") else { panic!("{list:?}") };
        let witness = get_str(get_field(item, "readers").unwrap(), "witness").unwrap();
        assert!(witness.ends_with("other.cpp"), "{witness}");
        let [(main, told)] = &overruled(&ended)[..] else { panic!("{}", ended.out) };
        assert_eq!((*main, told.len()), ("m.cpp", MESSAGE_ROWS.len()));
        assert_eq!(PARTS.map(|key| ended.count(key).unwrap()), [1, 0, 0, 1], "{}", ended.out);
        for key in PARTS {
            assert_eq!(get_u64(list, key), ended.count(key), "{key}");
        }
        // Nor does the trace say that it holds the image back.
        let control = wp463_ladders::report(&ended.ran.summary).get("judged_control").unwrap();
        let held = rows(control.get("unpublished").unwrap(), "readers").iter();
        let held: Vec<_> = held.map(|of| get_str(of, "main").unwrap()).collect();
        assert!(matches!(held[..], [main] if main.ends_with("other.cpp")), "{held:?}");
        let readers = get_field(list, "readers").unwrap();
        assert_eq!(["accepted", "refused"].map(|key| get_u64(readers, key)), [Some(1); 2]);
    }
}

/// A line of the steps file that is about nothing stops the run, also where the digest
/// accepts every reader.
#[test]
fn wp979_a_stale_line_publishes_nothing() {
    let line = "waive 0123456789abcdef 0123456789abcdef \"x\"\n";
    for standard in STANDARDS {
        let [_, (run, _)] = Run::equal("stale", standard);
        let root = test_root(&format!("wp979-stale-{standard}"));
        let compiler = clang();
        let options = [&JUDGED[..], &FIRST].concat();
        let files = [("dep/dep.h", &*run.dep)];
        let end = |steps| {
            run_text(&root, "40", run.main, steps, &files, (&options, standard), |db| {
                compiled_by(db, compiler.path.to_str().unwrap());
            })
        };
        let written = || ["final.patch", "vfs.json"].map(|file| root.join(file).exists());
        let (code, out) = end("");
        assert_eq!((code, written()), (0, [true; 2]), "{out}");
        let (code, out) = end(line);
        assert_eq!((code, written()), (3, [false; 2]), "{out}");
        assert!(out.contains("stale: the list has no such item"), "{out}");
    }
}

/// The digest accepts one reader, and the line `waive-class name-text` the other. The
/// line has to answer for its own alone.
#[test]
fn wp979_an_overruled_reader_beside_one_that_a_line_accepts() {
    let dep = format!("inline void fail(const char *) {{}}\n{TEXT}{METHOD}{STAYS}");
    let other = "#include \"dep/dep.h\"
namespace legacy {
struct Other { METHOD(bool, blocked, (const vend::Missing &)) };
int check(int x) { if (x) fail(__PRETTY_FUNCTION__); return x; }
}
int other() { return legacy::Other().blocked(legacy::vend::Missing()) + legacy::check(0); }\n";
    for standard in STANDARDS {
        for mode in MODES {
            let mut run = Run::new("line", standard, &dep, MESSAGE);
            let files = [("other.cpp", other)];
            let ended = run.beside(of_clang, &mode, &files);
            assert_eq!(items(&ended), [["change/name_text", "name_text"]], "{}", ended.out);
            run.policy = "waive-class name-text \"names in the log only\"\n";
            let ended = run.beside(of_clang, &mode, &files);
            run.published(&ended);
            assert_eq!(PARTS.map(|key| ended.count(key).unwrap()), [2, 0, 0, 0], "{}", ended.out);
            // The records refuse both, and each is told with the rows (WP-990).
            let mut mains: Vec<_> = overruled(&ended).iter().map(|of| of.0).collect();
            mains.sort_unstable();
            assert_eq!(mains, ["m.cpp", "other.cpp"], "{}", ended.out);
            let equal = "\nrecords overruled by an equal outcome digest: ";
            assert_eq!(ended.out.matches(equal).count(), 1, "{}", ended.out);
            let first = "records_overruled 2, waived_name_text 1 readers / 1 rows";
            assert!(ended.out.lines().next().unwrap().contains(first), "{}", ended.out);
        }
    }
}

/// The destination has a function that the moved call finds, and its own stays.
const RIVAL: &str = "namespace legacy { constexpr int f(int) { return 1; } }
namespace acme { constexpr int f(long) { return 2; } }
#define CALL_F(x) f(x)\n";
const LIVE: &str = "#include \"lib.h\"\nint main() { return legacy::live(); }\n";

/// A header whose `entity` calls the function, beside one that the program calls.
fn unused(entity: &str) -> String {
    format!(
        "#pragma once\n#include \"dep/dep.h\"\n\
         namespace legacy {{ {entity} inline int live() {{ return 0; }} }}\n"
    )
}

const LIMIT: &str = "inline constexpr int kLimit = CALL_F(1);";
const INLINE: &str = "inline int g() { return CALL_F(1); }";
const TEMPLATE: &str = "template <class T> int g(T) { return CALL_F(1); }";

/// The value of `kLimit` under `root` in a reader of its own.
fn limit(tree: &Path, standard: &str, root: &str) -> i32 {
    let own = tree.parent().unwrap().join(format!("limit-{root}"));
    fs::create_dir_all(&own).unwrap();
    for file in ["lib.h", "dep/dep.h"] {
        let to = own.join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(tree.join(file), to).unwrap();
    }
    let main = format!("#include \"lib.h\"\nint main() {{ return {root}::kLimit; }}\n");
    fs::write(own.join("m.cpp"), main).unwrap();
    value(&clang(), standard, &own, "-O0")
}

/// A known limit. The digest judges what a reader emits. A call in the header finds
/// another function in the image, and no given build emits that code: the reader is
/// accepted, and the summary names the rows that refused it.
#[test]
fn wp979_known_limit_code_no_build_emits_is_not_judged() {
    let cases: [(&str, &str, &[&str]); 3] = [
        (
            "limit-constant",
            LIMIT,
            &["Changed legacy::kLimit", "DerivedChanged legacy::kLimit::<value>"],
        ),
        ("limit-inline", INLINE, &["Changed legacy::g()"]),
        (
            "limit-template",
            TEMPLATE,
            &["Changed template <class> int legacy::g(type-parameter-0-0)"],
        ),
    ];
    for (tag, entity, refusing) in cases {
        let lib = unused(entity);
        for standard in STANDARDS {
            let run = Run::new(tag, standard, RIVAL, LIVE);
            for mode in MODES {
                let ended = run.beside(of_clang, &mode, &[("lib.h", &lib)]);
                run.published(&ended);
                assert_eq!(ended.table("refused", "equal"), 1, "{tag}: {}", ended.out);
                let [(main, told)] = &overruled(&ended)[..] else { panic!("{}", ended.out) };
                assert_eq!((*main, told.iter().eq(refusing)), ("m.cpp", true), "{told:?}");
                if entity == LIMIT {
                    // What the ruling accepts: a reader that no given build has would see it.
                    let limits = [("src", "legacy"), ("image", "acme")]
                        .map(|(tree, root)| limit(&ended.ran.root.join(tree), standard, root));
                    assert_eq!(limits, [1, 2], "{}", ended.ran.at);
                }
            }
        }
    }
}

/// The other half: a reader that emits code which depends on what changed (it reads the
/// value, calls the function, instantiates the template) has a digest that differs. It is
/// refused, and nothing is published for the reader that does not use the entity either.
#[test]
fn wp979_a_reader_that_uses_it_is_refused() {
    for (tag, entity, uses) in [
        ("uses-constant", LIMIT, "legacy::kLimit"),
        ("uses-inline", INLINE, "legacy::g()"),
        ("uses-template", TEMPLATE, "legacy::g(0)"),
    ] {
        let lib = unused(entity);
        let user = format!("#include \"lib.h\"\nint n() {{ return {uses}; }}\n");
        for standard in STANDARDS {
            let run = Run::new(tag, standard, RIVAL, LIVE);
            for mode in MODES {
                let files = [("lib.h", &*lib), ("n.cpp", &*user)];
                let ended = run.beside(of_clang, &mode, &files);
                assert_eq!(ended.table("refused", "different"), 1, "{tag}: {}", ended.out);
                assert_eq!(ended.table("refused", "equal"), 1, "{tag}: {}", ended.out);
                assert!(listed_kinds(&ended).contains(&"Changed".to_owned()), "{}", ended.out);
                for item in rows(ended.conflicts.as_ref().unwrap(), "items") {
                    let readers = get_field(item, "readers").unwrap();
                    let witness = get_str(readers, "witness").unwrap();
                    assert!(witness.ends_with("n.cpp"), "{tag}: {witness}");
                }
                let [(main, _)] = &overruled(&ended)[..] else { panic!("{}", ended.out) };
                assert_eq!(*main, "m.cpp", "{tag}");
                assert_eq!(PARTS.map(|key| ended.count(key).unwrap()), [1, 0, 0, 1]);
            }
        }
    }
}

/// Between the two (spec section 3): a use that emits nothing from the constant leaves
/// the digest equal. The image is published, and it builds and returns what the source
/// does. An assertion that the image breaks is no such use: the front end finds the error
/// when it parses the image, and nothing is published.
#[test]
fn wp979_a_use_that_emits_nothing_leaves_the_digest_equal() {
    let lib = unused(LIMIT);
    for (tag, user) in [
        ("holds", "static_assert(legacy::kLimit > 0, \"\"); int n() { return 0; }"),
        ("sizeof", "int n() { return int(sizeof(legacy::kLimit)); }"),
    ] {
        let user = format!("#include \"lib.h\"\n{user}\n");
        let files = [("lib.h", &*lib), ("n.cpp", &*user)];
        for standard in STANDARDS {
            let run = Run::new(tag, standard, RIVAL, LIVE);
            for mode in MODES {
                let ended = run.beside(of_clang, &mode, &files);
                run.published(&ended);
                assert_eq!(ended.table("refused", "equal"), 2, "{tag}: {}", ended.out);
                assert_eq!(PARTS.map(|key| ended.count(key).unwrap()), [2, 0, 0, 0], "{tag}");
                let mut mains: Vec<_> = overruled(&ended).iter().map(|of| of.0).collect();
                mains.sort_unstable();
                assert_eq!(mains, ["m.cpp", "n.cpp"], "{tag}: {}", ended.out);
            }
            let off = run.beside(of_clang, &["--outcome-digest", "off"], &files);
            assert!(listed_kinds(&off).contains(&"Changed".to_owned()), "{tag}: {}", off.out);
        }
    }
    let user =
        "#include \"lib.h\"\nstatic_assert(legacy::kLimit == 1, \"\");\nint n() { return 0; }\n";
    for standard in STANDARDS {
        let run = Run::new("breaks", standard, RIVAL, LIVE);
        for mode in MODES {
            let ended = run.beside(of_clang, &mode, &[("lib.h", &lib), ("n.cpp", user)]);
            let failed = [["spelling", "sema_static_assert_requirement_failed_msg"]];
            assert_eq!(items(&ended), failed, "{}", ended.out);
            let list = ended.conflicts.as_ref().unwrap();
            let readers = get_field(list, "readers").unwrap();
            let readers = ["accepted", "not_parsed"].map(|key| get_u64(readers, key));
            assert_eq!(readers, [Some(1); 2], "{}", ended.out);
            let blocks = get_str(&rows(list, "items")[0], "blocks");
            assert_eq!(blocks, Some("not_parsed"), "{}", ended.out);
            // Its digest is no judge: there is no outcome of an image with an error.
            assert_eq!(ended.table("refused", "unknown"), 1, "{}", ended.out);
        }
    }
}

/// Under the cross-check a command that is not compiled confirms nobody, so a reader that
/// verify refuses stays refused (WP-953 §3). `--allow-not-compiled` does not release it.
/// Without the cross-check the digest decides alone, and the image is published.
#[test]
fn wp979_a_command_that_is_not_compiled_confirms_nobody() {
    for (n, (run, expected)) in Run::equal("absent", STANDARD).into_iter().enumerate() {
        let files = [("m.cpp", run.main), ("dep/dep.h", &*run.dep)];
        let case = Case::new(&format!("wp979-absent-{n}"), &files);
        for mode in MODES {
            let ended = not_compiled("over", &case, &[&mode[..], &[CROSS]].concat());
            assert_eq!(listed_kinds(&ended), kinds(expected), "{}", ended.out);
            let words = format!(
                "the outcome digest is equal, and the cross-check has no answer: {ABSENT} is not \
                 on this machine"
            );
            assert_eq!(but_refused(&ended), [words], "{}", ended.out);
            assert!(overruled(&ended).is_empty(), "{}", ended.out);
            for key in ["decided_by_digest_over_records", "front_end_reading_only"] {
                assert_eq!(ended.count(key), Some(0), "{key}: {}", ended.out);
            }
            let alone = not_compiled("over-alone", &case, &mode);
            run.published(&alone);
            for key in ["decided_by_digest_over_records", "front_end_reading_only"] {
                assert_eq!(alone.count(key), Some(1), "{key}: {}", alone.out);
            }
            let named = expected.iter().map(|row| (*row).to_owned()).collect();
            assert_eq!(overruled(&alone), [("m.cpp", named)], "{}", alone.out);
        }
    }
}

/// Nor does the line `waive-class name-text` accept such a reader under the cross-check.
#[test]
fn wp979_no_line_accepts_what_the_cross_check_does_not_confirm() {
    let dep = format!("#pragma once\nvoid fail(const char *);\n{TEXT}{METHOD}{STAYS}");
    let line = "waive-class name-text \"names in the log only\"\n";
    let case = Case::with_policy("wp979-line", line, &[("m.cpp", NAMED), ("dep/dep.h", &dep)]);
    for mode in MODES {
        let ended = not_compiled("line", &case, &[&mode[..], &[CROSS]].concat());
        assert_eq!(listed_kinds(&ended), kinds(&MESSAGE_ROWS), "{}", ended.out);
    }
    let alone = not_compiled("line-alone", &case, &ONLY);
    assert_eq!((alone.code, &alone.conflicts), (0, &None), "{}", alone.out);
}
