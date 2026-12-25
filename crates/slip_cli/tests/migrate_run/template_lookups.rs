//! WP-730. A template whose own lookup changes, in the closed world
//! (`spec/verify.md` §4 step 2r, §7.4): the definition is accepted by its
//! instantiations, once every command of the database has been compared.
//! Until then its reader is provisional, and an image with such a reader is
//! published in no mode.
use super::built::{gcc, with_linker};
use super::skipped_includes::image_tree;
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp630_definition_proposals::clang22;
use super::wp636_stays::first_search;
use super::*;
use std::collections::BTreeSet;
use std::process::Command;

#[path = "template_lookups/assertions.rs"]
mod assertions;
#[path = "template_lookups/gains.rs"]
mod gains;
#[path = "template_lookups/images.rs"]
mod images;
#[path = "template_lookups/local_types.rs"]
mod local_types;
#[path = "template_lookups/pins.rs"]
mod pins;
#[path = "template_lookups/programs.rs"]
mod programs;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const ENGINE: &[&str] = &["--judged-control"];
const LADDERS: &[&str] = &["--site-ladders"];
const MODES: [&[&str]; 3] = [ENGINE, LADDERS, &[]];

/// The files of a program, `m.cpp` first. `dep/` is read-only.
type Files = [(&'static str, &'static str)];

const OS: (&str, &str) = (
    "dep/os.h",
    "#pragma once
namespace legacy {
struct os { int n = 0; };
inline os &operator<<(os &o, int v) { o.n += v; return o; }
}
",
);
/// The lookup of `<<` in the template no longer finds the operator of
/// `dep/os.h`, and the argument `o` still does: 7 before and after.
const OWN: (&str, &str) = (
    "own.h",
    "#pragma once
#include \"dep/os.h\"
namespace legacy {
template <class T> struct Mixin { static int put(os &o) { o << T::name(); return o.n; } };
struct P : Mixin<P> { static int name() { return 7; } };
}
",
);
const USER: &str = "#include \"own.h\"
int g();
namespace legacy { int run() { os o; return P::put(o); } }
int main() { return legacy::run() + g(); }
";
/// A template of `b.cpp` calls a function that stays, with no argument that
/// would find it: the image does not parse, and no step of the engine helps.
const LOST: [(&str, &str); 3] = [
    (
        "b.cpp",
        "#include \"b.h\"
namespace legacy { int name() { return B::name(); } }
int g() { return legacy::name(); }
",
    ),
    (
        "b.h",
        "#pragma once
#include \"dep/size.h\"
namespace legacy {
template <class D> struct Info { static int name() { return type_size<D>(); } };
struct B : Info<B> { char c[4]; };
}
",
    ),
    (
        "dep/size.h",
        "#pragma once
namespace legacy { template <class T> int type_size() { return (int)sizeof(T) + 3; } }
",
    ),
];

struct Ran {
    summary: Value,
    stdout: String,
    patch: String,
    /// What the program returns, by clang and by g++ where there is one.
    before: Vec<i32>,
    /// The same of the published image.
    after: Option<Vec<i32>>,
}

/// The exit code of the program in `tree` by each compiler.
pub(super) fn values(root: &Path, tree: &Path, units: &[&str], standard: &str) -> Vec<i32> {
    values_by(root, tree, units, standard, compilers())
}

/// Clang and g++, if there is one.
fn compilers() -> Vec<Command> {
    let gcc = gcc("the value of a program");
    [oracle::oracle().link()].into_iter().chain(gcc.as_ref().map(with_linker)).collect()
}

/// [`values`], by each of `compilers`.
fn values_by(
    root: &Path,
    tree: &Path,
    units: &[&str],
    standard: &str,
    compilers: Vec<Command>,
) -> Vec<i32> {
    let value = |mut compiler: Command| {
        let program = root.join("program");
        compiler.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(tree);
        compiler.args(units.iter().map(|u| tree.join(u))).arg("-o").arg(&program);
        let out = compiler.output().unwrap();
        assert!(out.status.success(), "{standard}: {}", String::from_utf8_lossy(&out.stderr));
        proc::program(program).status().unwrap().code().unwrap()
    };
    compilers.into_iter().map(value).collect()
}

fn migrate(name: &str, standard: &str, files: &Files, options: &[&str]) -> Ran {
    migrate_within("40", name, standard, files, options)
}

/// The run `all` again, with the judgments of its first search alone: it ends
/// with the rejection that `all` went on from.
fn first_end(name: &str, standard: &str, files: &Files, options: &[&str], all: &Ran) -> Ran {
    let limit = first_search(&all.summary).to_string();
    let ran = migrate_within(&limit, &format!("{name}-first"), standard, files, options);
    ran.withholds("budget_exhausted");
    assert_eq!(ran.refused(), all.refused());
    ran
}

fn migrate_within(limit: &str, name: &str, standard: &str, files: &Files, options: &[&str]) -> Ran {
    let tag = format!("template-lookups-{name}-{standard}{}", options.concat());
    let root = test_root(&tag);
    let [("m.cpp", main), others @ ..] = files else { panic!("{name}") };
    let summary = run_with_standard(&root, limit, main, "", others, options, standard);
    let units: Vec<_> =
        files.iter().map(|(file, _)| *file).filter(|f| f.split_once(".cpp").is_some()).collect();
    let src = root.join("src");
    let before = values(&root, &src, &units, standard);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let after = (!patch.is_empty()).then(|| {
        let image = root.join("image");
        image_tree(&src, &root.join("vfs.json"), &image);
        values(&root, &image, &units, standard)
    });
    let stdout = fs::read_to_string(root.join("stdout")).unwrap();
    Ran { summary, stdout, patch, before, after }
}

impl Ran {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// Published, and every compiler gives `value` before and after.
    fn publishes(&self, value: i32) {
        assert_eq!(self.stop(), "refusal_free", "{:?}", self.summary);
        assert!(self.before.iter().all(|v| *v == value), "{:?}", self.before);
        assert_eq!(self.after.as_ref(), Some(&self.before), "{}", self.patch);
        assert!(!self.stdout.contains("provisional"), "{}", self.stdout);
    }

    /// Every compiler gives `value` before, and after if there is a patch.
    fn never_changes(&self, value: i32) {
        assert!(self.before.iter().all(|v| *v == value), "{:?}", self.before);
        if let Some(after) = &self.after {
            assert_eq!(after, &self.before, "{}", self.patch);
        }
    }

    /// The ordinary mode judges as in the open world. The changed lookup of a
    /// template is the only thing that refuses its first image, and it
    /// publishes nothing.
    fn refused_by_the_lookup(&self, value: i32) {
        self.never_changes(value);
        self.has_no_patch("base_verified");
        let first = rejected(rows(&self.summary, "rounds")[0].get("publication").unwrap());
        assert!(!first.is_empty(), "{:?}", self.summary);
        assert!(first.iter().all(|(_, kinds)| *kinds == ["changed"]), "{first:?}");
    }

    /// The run ends with `stop` and has no patch. `base_verified`
    /// still names the overlay that it verified.
    fn has_no_patch(&self, stop: &str) {
        assert_eq!(self.stop(), stop, "{:?}", self.summary);
        assert!(self.patch.is_empty(), "{}", self.patch);
    }

    /// The same, and it has no overlay.
    fn withholds(&self, stop: &str) {
        self.has_no_patch(stop);
        assert_eq!(self.summary.get("overlay"), Some(&Value::Null));
    }

    /// The engine rejected its first image and named no unit of it that can
    /// stay alone. Every mover that the reader reads stays, and that is all.
    fn rejects(&self) {
        self.has_no_patch("base_verified");
        let census = self.summary.get("stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(0));
        assert!(!self.refusing().is_empty(), "{:?}", self.summary);
    }

    /// The engine rejected its first image, left the units `held` in the old
    /// namespace, each for the reason beside it, and published the rest. No
    /// value changes.
    fn goes_on(&self, held: &[(&str, &str)]) {
        assert_eq!(self.stop(), "refusal_free", "{:?}", self.summary);
        assert!(!self.refusing().is_empty(), "{:?}", self.summary);
        let units = rows(self.control(), "stays").iter().flat_map(|stay| rows(stay, "units"));
        let units = units.map(|u| (get_str(u, "name").unwrap(), get_str(u, "reason").unwrap()));
        assert_eq!(units.collect::<Vec<_>>(), held);
        assert_eq!(self.after.as_ref(), Some(&self.before), "{}", self.patch);
    }

    fn control(&self) -> &Value {
        report(&self.summary).get("judged_control").unwrap()
    }

    /// The readers that the first rejected image lost.
    fn lost(&self) -> &[Value] {
        let first = rows(self.control(), "stays").first().unwrap_or(self.control());
        rows(first.get("unpublished").unwrap(), "readers")
    }

    /// The file and the reasons of each reader that the first rejected image lost.
    fn refused(&self) -> Vec<(String, BTreeSet<&str>)> {
        let readers = self.lost().iter();
        let mut readers: Vec<_> = readers
            .map(|r| {
                (file(r), rows(r, "rows").iter().map(|r| get_str(r, "reason").unwrap()).collect())
            })
            .collect();
        readers.sort();
        readers
    }

    /// The same with the kind of each reason: `<reason>/<kind>`.
    fn refusing(&self) -> Vec<(String, BTreeSet<String>)> {
        let kind = |row: &Value| {
            let kind = row.get("evidence").and_then(|e| get_str(e, "kind")).unwrap_or_default();
            format!("{}/{kind}", get_str(row, "reason").unwrap())
        };
        let readers = self.lost().iter();
        readers.map(|r| (file(r), rows(r, "rows").iter().map(kind).collect())).collect()
    }

    fn provisional(&self) -> Option<&Value> {
        rows(&self.summary, "rounds").last()?.get("publication")?.get("provisional")
    }
}

/// The file of each reader that the ordinary mode rejects in a round, and the
/// kinds of its findings.
fn rejected(publication: &Value) -> Vec<(String, Vec<&str>)> {
    let readers = rows(publication, "rejected").iter();
    let mut readers: Vec<_> = readers
        .map(|reader| {
            let Some(Value::Object(found)) = reader.get("findings") else { panic!("{reader:?}") };
            (file(reader), found.iter().map(|(kind, _)| kind.as_str()).collect())
        })
        .collect();
    // The run lists them by an address that has the directory of the test.
    readers.sort();
    readers
}

/// The name of a reader's main file.
fn main(reader: &Value) -> &str {
    get_str(reader, "main").unwrap()
}

fn file(reader: &Value) -> String {
    main(reader).rsplit('/').next().unwrap().to_owned()
}

/// `b.cpp` reads another function by the first spelling, does not parse with
/// the second and is right with the third. `m.cpp` needs the closed world and
/// was accepted before `b.cpp` broke. It has nothing of the step: if the
/// engine rejected it there, it would ask it again and end the search.
#[test]
fn wp730_a_provisional_reader_waits_for_the_repair_of_another() {
    let files = [
        (
            "m.cpp",
            "#include \"own.h\"
int g();
namespace legacy { namespace sys { int run() { os o; return P::put(o); } } }
int main() { return legacy::sys::run() + g(); }
",
        ),
        (
            "b.cpp",
            "namespace legacy { namespace sys { int f() { return 7; } } }
using namespace legacy;
namespace app {
namespace msys { int f(); }
namespace legacy { int other(); }
int q() { return sys::f(); }
}
int g() { return app::q(); }
",
        ),
        (
            "own.h",
            "#pragma once
#include \"dep/os.h\"
namespace legacy { namespace sys {
template <class T> struct Mixin { static int put(os &o) { o << T::name(); return o.n; } };
struct P : Mixin<P> { static int name() { return 7; } };
} }
",
        ),
        (
            "dep/os.h",
            "#pragma once
namespace legacy { namespace sys {
struct os { int n = 0; };
inline os &operator<<(os &o, int v) { o.n += v; return o; }
} }
",
        ),
    ];
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            let options = [mode, &["--from", "legacy::sys", "--to", "legacy::msys"]].concat();
            let ran = migrate("repaired", standard, &files, &options);
            ran.publishes(14);
            assert!(
                ran.patch.contains("+int q() { return ::legacy::msys::f(); }"),
                "{}",
                ran.patch
            );
            assert!(!ran.patch.contains("Mixin<P> {\n+"), "{}", ran.patch);
            if mode == ENGINE {
                assert_eq!(get_u64(ran.control(), "judgments"), Some(3), "{standard}");
                assert_eq!(get_u64(ran.control(), "reader_retries"), Some(0), "{standard}");
            }
        }
    }
}

/// The reader that breaks cannot be repaired. The engine publishes no image
/// with a provisional reader: it names that reader and the broken one, and
/// goes on as the other modes do, with a template left in the old namespace,
/// after which every reader parses. `wp477_worker_loss` has a reader that is lost.
#[test]
fn wp730_an_image_with_provisional_readers_is_not_published() {
    let one = [&[("m.cpp", USER), OWN, OS][..], &LOST].concat();
    let another = "#include \"b.h\"
namespace legacy { int title() { return B::name(); } }
int h() { return legacy::title(); }
";
    let two = [&one[..], &[("c.cpp", another)]].concat();
    for standard in STANDARDS {
        for (files, broken) in [(&one, &["b.cpp"][..]), (&two, &["b.cpp", "c.cpp"])] {
            let name = format!("left-{}", broken.len());
            for mode in MODES {
                let ran = migrate(&name, standard, files, mode);
                if mode != ENGINE {
                    ran.publishes(14);
                    continue;
                }
                ran.never_changes(14);
                ran.goes_on(&[("legacy::Info", "diagnostic")]);
                let ran = first_end(&name, standard, files, mode, &ran);
                assert_eq!(get_str(&ran.summary, "plan_state"), Some("incomplete"));
                let round = rows(&ran.summary, "rounds").last().unwrap();
                let refused = broken.iter();
                let refused: Vec<_> =
                    refused.map(|b| ((*b).to_owned(), BTreeSet::from(["diagnostic"]))).collect();
                assert_eq!(ran.refused(), refused);
                let provisional = ran.provisional().unwrap();
                let [reader] = rows(provisional, "readers") else { panic!("{provisional:?}") };
                assert_eq!(file(reader), "m.cpp");
                assert_eq!(get_u64(provisional, "count"), Some(1));
                // It is neither accepted nor one of the unverified.
                let gate = round.get("publication").unwrap();
                assert_eq!(get_u64(gate, "unverified"), Some(0), "{gate:?}");
                let row = rows(ran.control(), "unverified").iter().find(|r| file(r) == "m.cpp");
                assert_eq!(row.unwrap().get("accepted"), Some(&Value::Bool(false)));
                let count = broken.len();
                assert_eq!(get_u64(provisional, "tier_not_accepted"), Some(count as u64));
                let others = rows(provisional, "not_compared");
                // The order is that of the plan, which the paths decide.
                assert_eq!(others.iter().map(file).collect::<BTreeSet<_>>().len(), count);
                assert!(others.iter().all(|r| broken.contains(&file(r).as_str())), "{others:?}");
                assert!(others.iter().all(|r| get_str(r, "state") == Some("not_parsed")));
                let line = ran.stdout.lines().find(|l| l.starts_with("provisional: ")).unwrap();
                assert!(line.starts_with("provisional: 1 reader(s), the first "), "{line}");
                let waits = format!(
                    "/m.cpp, accepted only once every command is compared; \
                     {count} reader(s) not accepted; not compared: "
                );
                let (_, named) = line.split_once(&waits).unwrap_or_else(|| panic!("{line}"));
                let named: Vec<_> = named.split(", ").collect();
                let others = others.iter().map(|r| format!("{} (not_parsed)", main(r)));
                assert_eq!(named, others.collect::<Vec<_>>(), "{line}");
            }
        }
    }
}

/// The reader beside the broken one is wrong under either comparison: its
/// template selected the operator that left (11), and another one takes its
/// place (5). It is rejected, not provisional.
#[test]
fn wp730_a_changed_selection_is_rejected_beside_a_broken_reader() {
    let files = [
        &[
            (
                "m.cpp",
                "#include \"own.h\"
int g();
namespace legacy { int run() { return use(other::W()); } }
int main() { return legacy::run() + g(); }
",
            ),
            (
                "own.h",
                "#pragma once
#include \"dep/op.h\"
namespace legacy { template <class T> int use(T t) { return t % 1; } }
",
            ),
            (
                "dep/op.h",
                "#pragma once
namespace other {
struct W { int w = 1; };
template <class T> int operator%(W, T) { return 5; }
}
namespace legacy { inline int operator%(other::W, int) { return 11; } }
",
            ),
        ][..],
        &LOST,
    ]
    .concat();
    for standard in STANDARDS {
        let ran = migrate("wrong", standard, &files, ENGINE);
        ran.never_changes(18);
        ran.goes_on(&[("legacy::use", "finding"), ("legacy::Info", "diagnostic")]);
        let ran = first_end("wrong", standard, &files, ENGINE, &ran);
        let row = |file: &str, reason| (file.to_owned(), BTreeSet::from([reason]));
        assert_eq!(ran.refused(), [row("b.cpp", "diagnostic"), row("m.cpp", "finding")]);
        assert!(ran.provisional().is_none(), "{:?}", ran.summary);
        assert!(!ran.stdout.contains("provisional"), "{}", ran.stdout);
        for mode in [LADDERS, &[]] {
            migrate("wrong", standard, &files, mode).publishes(18);
        }
    }
}

/// The template is in the main file, where no other command can instantiate
/// it. Its reader is accepted in the open world too, so it does not wait for
/// the broken one, and the run ends as it would without the closed world.
#[test]
fn wp730_a_reader_that_does_not_need_the_closed_world_is_not_provisional() {
    let main = "#include \"dep/os.h\"
int g();
namespace legacy {
template <class T> struct Mixin { static int put(os &o) { o << T::name(); return o.n; } };
struct P : Mixin<P> { static int name() { return 7; } };
int run() { os o; return P::put(o); }
}
int main() { return legacy::run() + g(); }
";
    let files = [&[("m.cpp", main), OS][..], &LOST].concat();
    for world in ["--closed-world", "--open-world"] {
        for mode in MODES {
            let ran = migrate("main-file", "c++20", &files, &[mode, &[world]].concat());
            if mode != ENGINE {
                ran.publishes(14);
                continue;
            }
            ran.never_changes(14);
            ran.goes_on(&[("legacy::Info", "diagnostic")]);
            assert_eq!(ran.refused(), [("b.cpp".to_owned(), BTreeSet::from(["diagnostic"]))]);
            let ran = first_end("main-file", "c++20", &files, &[mode, &[world]].concat(), &ran);
            assert!(ran.provisional().is_none(), "{:?}", ran.summary);
            assert!(!ran.stdout.contains("provisional"), "{}", ran.stdout);
            assert!(!ran.stdout.contains("rest on the closed world"), "{}", ran.stdout);
            // The run as a whole still names the reader that does not parse.
            let gate = rows(&ran.summary, "rounds").last().unwrap().get("publication").unwrap();
            let [broken] = rows(gate, "rejected") else { panic!("{gate:?}") };
            assert_eq!(file(broken), "b.cpp");
        }
    }
}

/// `m.cpp` has no plan and no pre-image: its two directives claim one name.
/// The comparison can then never cover the database, so nobody is told to
/// wait for it. `t.cpp` is read as in an open world and named with its own
/// finding. With one directive the same readers are accepted and published.
#[test]
fn wp730_a_reader_without_a_pre_image_ends_the_premise_of_the_others() {
    let main = |lines: &str| {
        format!("#include \"a.h\"\n{lines}\nint t();\nint main() {{ return g() + t(); }}\n")
    };
    let os = "#pragma once
namespace legacy { namespace sys {
struct os { int n = 0; };
inline os &operator<<(os &o, int v) { o.n += v; return o; }
} }
";
    let own = "#pragma once
#include \"dep/os.h\"
namespace legacy { namespace sys {
template <class T> struct Mixin { static int put(os &o) { o << T::name(); return o.n; } };
struct P : Mixin<P> { static int name() { return 7; } };
} }
";
    let others = [
        (
            "t.cpp",
            "#include \"own.h\"\nint t() { legacy::sys::os o; return legacy::sys::P::put(o); }\n",
        ),
        (
            "d.cpp",
            "#include \"a.h\"\nnamespace legacy { namespace sys { int f() { return 7; } } }\n",
        ),
        ("a.h", "namespace legacy { namespace sys { int f(); } }\n"),
        ("own.h", own),
        ("dep/os.h", os),
    ];
    let options = [ENGINE, &["--from", "legacy::sys", "--to", "legacy::msys"]].concat();
    let lost = main("using namespace legacy;\nusing namespace sys;\nint g() { return f(); }");
    let kept = main("int g() { return legacy::sys::f(); }");
    for standard in STANDARDS {
        let run = |name, main| {
            // The text lives as long as the test process, as `Files` asks.
            let main: &'static str = String::leak(main);
            let files = [&[("m.cpp", main)], &others[..]].concat();
            (migrate(name, standard, &files, &options), files)
        };
        run("pre-image", kept.clone()).0.publishes(14);
        let (ran, files) = run("no-pre-image", lost.clone());
        ran.never_changes(14);
        ran.goes_on(&[("legacy::sys::Mixin", "finding"), ("legacy::sys::f()", "inputs")]);
        let ran = first_end("no-pre-image", standard, &files, &options, &ran);
        let changed = BTreeSet::from(["finding/Changed".to_owned()]);
        let mut refusing = ran.refusing();
        refusing.sort();
        let [m, t] = &refusing[..] else { panic!("{refusing:?}") };
        assert!(m.0 == "m.cpp" && m.1.contains("map_failed/"), "{m:?}");
        assert_eq!(t, &("t.cpp".to_owned(), changed));
        assert!(ran.provisional().is_none(), "{:?}", ran.summary);
        assert!(!ran.stdout.contains("provisional"), "{}", ran.stdout);
    }
}
