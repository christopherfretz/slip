//! WP-1106: a dependent qualified call in a reader without a movement. The reader
//! cannot say what the call has to find, so no binding is promised. The renamed
//! qualifier is proposed all the same, and the image decides
//! (`spec/landed/migrate/WP-1106.md`).
//!
//! `dep/clash.h` is read-only. It has a part of `legacy`, so the old root does not move
//! whole, and an `only` in `acme`, so the reader of `h.h` has no movement. Each program
//! runs in one pass, at C++20 and C++23. The values are those of clang++ and g++ 13.

use std::collections::BTreeMap;

use slip_model::Shard;

use super::one_pass_lists::{List, list_of, one_pass_in};
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_text;
use super::wp463_ladders::{report, rows};
use super::wp584_operators::write_image;
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];

/// Both namespaces have it.
const ONLY: &str = "inline int only(char) { return 1; }";
const THEIR_ONLY: &str = "inline int only(char) { return 2; }";
const STAY: &str = "stay legacy::only(char)\n";
/// The one true conflict of the programs with both `only`.
const REDEFINED: &str = "sema_redefinition h.h:4";

/// The callee, and the template with the call.
const CALL: &str = "template <class T> constexpr int f(T t) { return t + 1; }
template <class T> int call(T t) { return legacy::f(t); }";
/// The callee beside a template that takes a function.
const CALLEES: &str = "template <class T> constexpr int f(T t) { return t + 1; }
template <int (*F)(int)> struct Calls { static int once() { return F(1); } };";
/// The line of the call in the image.
const ROOTED: &str = "template <class T> int call(T t) { return ::acme::f(t); }";
/// The same where the reader knows what the call has to find, or the run publishes.
const MOVED: &str = "template <class T> int call(T t) { return acme::f(t); }";

/// A `main` that instantiates `call`, and one that does not.
const USED: &str = "return legacy::call(1);";
const UNUSED: &str = "return 0;";

/// The part of the old root that stays.
const THEIRS: &str = "namespace legacy { inline int theirs() { return 0; } }";

/// `h.h` with `only` and `rest` in the old root. It reads `dep/clash.h` with `acme` in
/// the destination, and with `stays`.
#[derive(Clone, Copy)]
struct Program<'a> {
    name: &'a str,
    acme: &'a str,
    stays: &'a str,
    rest: &'a str,
    main: &'a str,
}

const COLLIDES: Program<'_> =
    Program { name: "collides", acme: THEIR_ONLY, stays: THEIRS, rest: CALL, main: USED };
const TWIN: Program<'_> = Program { name: "twin", main: UNUSED, ..COLLIDES };
/// No collision, so its reader has a movement.
const CONTROL: Program<'_> = Program { name: "control", acme: "", ..COLLIDES };
/// No part of the old root stays, so the collision is not asked about.
const WHOLE: Program<'_> = Program { name: "whole", stays: "", ..COLLIDES };

/// How a run ended.
struct Ran {
    root: case_scratch::Scratch,
    ended: (i32, String),
    at: String,
}

impl Program<'_> {
    fn run(&self, steps: &str, std: &str) -> Ran {
        self.run_by(one_pass_in, steps, std)
    }

    fn run_by(
        &self,
        options: impl FnOnce(&Path, &[&str]) -> Vec<String>,
        steps: &str,
        std: &str,
    ) -> Ran {
        let declared = if steps.is_empty() { "" } else { "-stay" };
        let at = format!("unplanned-qualifier-{}{declared}-{}", self.name, &std[3..]);
        let root = test_root(&at);
        let clash = format!("#pragma once\nnamespace acme {{ {} }}\n{}\n", self.acme, self.stays);
        let header = format!(
            "#pragma once\n#include \"dep/clash.h\"\nnamespace legacy {{\n{ONLY}\n{}\n}}\n",
            self.rest
        );
        let main = format!("#include \"h.h\"\nint main() {{ {} }}\n", self.main);
        let options = options(&root, &[]);
        let options: Vec<_> = options.iter().map(String::as_str).collect();
        let files = [("dep/clash.h", clash.as_str()), ("h.h", header.as_str())];
        let ended = run_text(&root, "20", &main, steps, &files, (&options, std), |_| {});
        Ran { root, ended, at }
    }
}

impl Ran {
    fn summary(&self) -> Value {
        json::parse(&fs::read(self.root.join("summary.json")).expect(&self.ended.1)).unwrap()
    }

    /// The run published nothing, and its list names `causes`.
    fn lists(&self, causes: &[&str]) -> List {
        let list = list_of(&self.root, &self.ended);
        assert_eq!(list.causes, causes, "{}: {list:?}", self.at);
        list
    }

    /// The run published the lines `added`, and the program returns `value` before
    /// and after.
    fn publishes(&self, added: &[&str], value: i32, std: &str) {
        let at = &self.at;
        assert_eq!(self.ended.0, 0, "{at}: {}", self.ended.1);
        let summary = self.summary();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {summary:?}");
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap();
        for line in added {
            assert!(patch.lines().any(|l| l.strip_prefix('+') == Some(line)), "{at}\n{patch}");
        }
        let before = value_of(&self.root, "src", &["m.cpp"], std);
        apply(&self.root);
        let after = value_of(&self.root, "src", &["m.cpp"], std);
        assert_eq!((before, after), (value, value), "{at}\n{patch}");
    }

    /// The refusals at the last `name` in `h.h`, and how many spellings it has.
    fn candidates(&self, name: &str) -> (Vec<String>, u64) {
        let text = fs::read_to_string(self.root.join("src/h.h")).unwrap();
        let at = text.rfind(name).unwrap() as u64;
        let summary = self.summary();
        let sites = rows(report(&summary), "sites").iter();
        let mut here = sites.filter(|site| {
            get_str(site, "path").unwrap().ends_with("/h.h") && get_u64(site, "lo") == Some(at)
        });
        let site = here.next().unwrap_or_else(|| panic!("{}: {summary:?}", self.at));
        let classes = rows(site, "classes").iter().map(|c| c.as_str().unwrap().to_owned());
        (classes.collect(), get_u64(site, "candidates").unwrap())
    }

    /// The counters `m4.rq.movement.<reason>` of the first round, over its readers.
    fn movements(&self) -> BTreeMap<String, u64> {
        let summary = self.summary();
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
        let mut all = BTreeMap::new();
        for unit in rows(&summary, "units") {
            let reader = Digest::from_hex(get_str(unit, "observer").unwrap()).unwrap();
            let bytes = store.read_shard(&plan, Phase::Map, 1, &reader).unwrap().unwrap();
            for counter in Shard::from_bytes(&bytes).unwrap().counters {
                if let Some(reason) = counter.name.strip_prefix("m4.rq.movement.") {
                    *all.entry(reason.to_owned()).or_default() += counter.value;
                }
            }
        }
        all
    }

    /// The lines of `h.h` in the image that was judged, published or not.
    fn judged(&self) -> Vec<String> {
        let summary = self.summary();
        let control = report(&summary).get("judged_control").unwrap().get("control").unwrap();
        let image = write_image(&self.root, get_str(control, "overlay").unwrap());
        let text = fs::read_to_string(image.join("h.h")).unwrap();
        text.lines().map(str::to_owned).collect()
    }
}

/// The plan refuses the spelling, and the search has `spellings`.
fn refused_with(spellings: u64) -> (Vec<String>, u64) {
    (vec!["spell_rejected".to_owned()], spellings)
}

/// The call is no conflict of its own: the list has the collision alone, whether or not
/// a unit instantiates the template.
#[test]
fn a_collision_does_not_silence_a_qualified_dependent_call() {
    for std in STANDARDS {
        // One spelling, for which the reader promises nothing. Where the whole old root
        // is renamed there are two, as before.
        for (program, spellings, line) in
            [(COLLIDES, 1, ROOTED), (TWIN, 1, ROOTED), (WHOLE, 2, MOVED)]
        {
            let ran = program.run("", std);
            ran.lists(&[REDEFINED]);
            let image = ran.judged();
            assert!(image.iter().any(|l| l == line), "{}: {image:?}", ran.at);
            assert_eq!(ran.candidates("legacy::f"), refused_with(spellings), "{}", ran.at);
        }
    }
}

/// The same with template arguments, with the address of a function, and in a
/// declaration. Of the name in a template argument the front end does not say who owns it.
#[test]
fn the_other_dependent_names_get_the_renamed_qualifier() {
    let calls = [
        ("arguments", "template <class T> int call(T t) { return legacy::f<T>(t); }"),
        ("address", "template <class T> int call(T t) { return (&legacy::f<T>)(t); }"),
        (
            "returns",
            "template <class T> auto call(T t) -> decltype(legacy::f(t)) { return t + 1; }",
        ),
        (
            "throws",
            "template <class T> int call(T t) noexcept(noexcept(legacy::f(t))) { return 2; }",
        ),
        ("argument", "template <class T> int call(T) { return Calls<&legacy::f<T>>::once(); }"),
    ];
    for std in STANDARDS {
        for (name, call) in calls {
            let rest = format!("{CALLEES}\n{call}");
            let ran = Program { name, rest: &rest, ..COLLIDES }.run("", std);
            ran.lists(&[REDEFINED]);
            assert_eq!(ran.candidates("legacy::f"), refused_with(1), "{}", ran.at);
            let (image, line) = (ran.judged(), call.replace("legacy::f", "::acme::f"));
            assert!(image.contains(&line), "{}: {image:?}", ran.at);
        }
    }
}

/// With `template` before the name there is no candidate, so the call is a cause as before.
#[test]
fn limit_a_name_after_the_word_template_has_no_candidate() {
    let call = "template <class T> int call(T t) { return legacy::template f<T>(t); }";
    let rest = format!("{CALLEES}\n{call}");
    for std in STANDARDS {
        let ran = Program { name: "template", rest: &rest, ..COLLIDES }.run("", std);
        ran.lists(&["sema_no_template_named h.h:7", REDEFINED]);
        assert_eq!(ran.candidates("legacy::template"), refused_with(0), "{}", ran.at);
    }
}

/// The candidate is the judged search's. The site ladders alone keep `call` where it was.
#[test]
fn the_site_ladders_move_what_they_moved() {
    let kept = "} namespace legacy { template <class T> int call(T t) { return acme::f(t); } } \
                namespace acme {";
    for std in STANDARDS {
        let ladders = |_: &Path, _: &[&str]| vec!["--site-ladders".to_owned()];
        let ran = Program { name: "ladders", ..COLLIDES }.run_by(ladders, "", std);
        assert_eq!(ran.movements(), BTreeMap::new(), "{}", ran.at);
        ran.publishes(&[kept], 2, std);
    }
}

/// The step that the list asks for is enough.
#[test]
fn the_same_program_with_the_stay_is_published() {
    for std in STANDARDS {
        COLLIDES.run(STAY, std).publishes(&[MOVED], 2, std);
        TWIN.run(STAY, std).publishes(&[MOVED], 0, std);
    }
}

/// A reader with a movement has the two spellings that it had.
#[test]
fn no_collision_keeps_the_spelling() {
    for std in STANDARDS {
        let ran = CONTROL.run("", std);
        assert_eq!(ran.candidates("legacy::f"), refused_with(2), "{}", ran.at);
        ran.publishes(&[MOVED], 2, std);
    }
}

/// The renamed qualifier finds a better function of the destination. Each reader has no
/// movement, so nothing but the image can show it.
#[test]
fn a_wrong_guess_is_refused() {
    const BETTER: &str = "constexpr int f(int t) { return t + 9; }";
    let acme = format!("{THEIR_ONLY} {BETTER}");
    // Both namespaces may declare the type, so the image of these is well-formed.
    let typed = format!("typedef int I; {BETTER}");
    let rest = format!("typedef int I;\n{CALL}");
    let typed = Program { name: "typed", acme: &typed, rest: &rest, ..COLLIDES };
    for std in STANDARDS {
        let ran = Program { name: "better", acme: &acme, ..COLLIDES }.run("", std);
        let list = ran.lists(&["denotes_other h.h:6", "digest_different h.h:5", REDEFINED]);
        assert!(list.said.iter().any(|said| said.contains("legacy::f<int>(int)")), "{list:?}");
        // The type is the collision here. The digest names it, and the call beside it.
        let used: &[&str] = &[
            "Changed h.h:7",
            "DerivedChanged h.h:7",
            "Removed h.h:5",
            "denotes_other h.h:7",
            "digest_different h.h:6",
            "digest_unknown h.h:5",
        ];
        // Where nothing instantiates the call, its digest is equal, and that settles the name
        // (WP-1128). The collision of the type still refuses the image.
        let unused: &[&str] = &["Changed h.h:7", "Removed h.h:5", "digest_unknown h.h:5"];
        for (main, name, causes) in [(USED, "typed", used), (UNUSED, "typed-twin", unused)] {
            let ran = Program { name, main, ..typed }.run("", std);
            ran.lists(causes);
            assert_eq!(ran.movements().get("destination_collision"), Some(&1), "{}", ran.at);
        }
    }
}

/// A qualifier after `.` is looked up in the class of the object too, so it has no
/// spelling.
#[test]
fn a_member_qualifier_is_held() {
    let rest = "struct B { int g() { return 1; } };
struct D : B {};
template <class T> int call(T t) { return t.legacy::B::g(); }";
    let main = "return legacy::call(legacy::D{});";
    for std in STANDARDS {
        let ran = Program { name: "member", rest, main, ..COLLIDES }.run("", std);
        ran.lists(&["sema_expected_class_or_namespace h.h:7", REDEFINED]);
        assert_eq!(ran.candidates("legacy::B").1, 0, "{}", ran.at);
    }
}

/// Each reader is in one count.
#[test]
fn the_reader_says_why_it_has_no_movement() {
    for std in STANDARDS {
        for (program, state) in [
            (COLLIDES, "destination_collision"),
            (CONTROL, "has_movement"),
            (WHOLE, "whole_renamed"),
        ] {
            let name = format!("{}-counted", program.name);
            let ran = Program { name: &name, ..program }.run("", std);
            assert_eq!(ran.movements(), BTreeMap::from([(state.to_owned(), 1)]), "{}", ran.at);
        }
    }
}
