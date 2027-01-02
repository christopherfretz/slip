//! WP-801: a call in a template that keeps its text and finds a function of the
//! destination, while only a part of the old root moves. A reader with a
//! selective move stated what the call finds. A reader with nothing to move, or
//! one whose own move collides, did not, and one such reader kept the whole
//! patch back. Now no reader states it, as none does when all of the old root
//! moves, and the comparison of the two images decides.
//!
//! The first half has programs that are right to publish. The second half has
//! programs in which a function of the old root would land beside the one the
//! call finds. The values are those of clang++ and g++ 13 at every standard.

use std::collections::BTreeSet;

use super::one_pass_lists::{list_of, one_pass_in};
use super::unplanned_reader::{run_files, verified};
use super::wp438_judge::{run_fixture, run_text};
use super::*;

const MODES: [(&str, &[&str]); 2] = [
    ("engine", &["--placement-assumptions", "--judged-control"]),
    ("ladders", &["--placement-assumptions", "--site-ladders"]),
];
const ALL: &[&str] = &["c++17", "c++20", "c++23"];
/// For programs with a requires-clause.
const CONCEPTS: &[&str] = &["c++20", "c++23"];

/// How a run ends.
#[derive(Clone, Copy)]
enum End {
    /// Published. Each declaration, found by its text, is in this namespace.
    In(&'static [(&'static str, &'static str)]),
    /// Nothing is published, with this reason.
    Nothing(&'static str),
    /// The one pass publishes nothing, and these are all causes of its list.
    Lists(&'static [&'static str]),
}
use End::{In, Lists, Nothing};

/// The causes that the one pass lists before anything is declared, and the `stay`
/// lines of that list with which it runs again. Without a cause it runs once.
type Declared = (&'static [&'static str], &'static str);
/// Everything can move.
const WHOLE: Declared = (&[], "");
/// `Opt` of `c.cpp` cannot, and nothing else is wrong.
const OPT_STAYS: Declared =
    (&["sema_no_member c.cpp:3", "sema_redefinition c.cpp:2"], "stay legacy::Opt\n");

struct Program {
    name: &'static str,
    files: Vec<(&'static str, String)>,
    value: i32,
}

const TOKEN: &str = "struct Token { int kind; static constexpr int K = 3; };\n";
/// `legacy::Opt` of `c.cpp` cannot move beside this one.
const OPT: &str = "struct Opt { int d; };\n";
const TAKE: &str = "template <class T> int take(const T &v) { return v.kind; }\n";
const GO: &str = "template <class T> int go(const T &v) { return acme::take<T>(v); }\n";
const MAIN: &str = "#include \"a.h\"\nint two();\n\
    int main() { legacy::Token t{3}; return legacy::go(t) + two(); }\n";
const MOVED: End = In(&[("struct Token", "acme"), ("int go(", "acme")]);

impl Program {
    /// `dep` is in the read-only `acme`, beside its `Opt`. `t.h` has `own` and
    /// `a.h` has `go`, both in `legacy`. `m.cpp` calls `go` with a `Token`
    /// of 3, and `c.cpp`, which has a `legacy::Opt` too, adds 5.
    fn new(name: &'static str, dep: &str, own: &str, go: &str) -> Program {
        let files = vec![
            ("dep/d.h", format!("#pragma once\nnamespace acme {{\n{OPT}{dep}}}\n")),
            ("t.h", format!("#pragma once\n#include \"dep/d.h\"\nnamespace legacy {{\n{own}}}\n")),
            ("a.h", format!("#pragma once\n#include \"t.h\"\nnamespace legacy {{\n{go}}}\n")),
            ("m.cpp", MAIN.to_owned()),
            (
                "c.cpp",
                "#include \"a.h\"\nnamespace legacy { struct Opt { int x; }; }\n\
                 int two() { legacy::Opt o{5}; return o.x; }\n"
                    .to_owned(),
            ),
        ];
        Program { name, files, value: 8 }
    }

    fn with(mut self, path: &'static str, text: impl Into<String>) -> Program {
        self.files.retain(|(old, _)| *old != path);
        self.files.push((path, text.into()));
        self
    }

    fn value(mut self, value: i32) -> Program {
        self.value = value;
        self
    }

    /// Runs the program in both modes. What is published keeps the value.
    fn ends(&self, standards: &[&str], ends: [End; 2]) {
        for std in standards {
            for (mode, end) in MODES.into_iter().zip(ends) {
                self.ends_in(mode, std, end);
            }
        }
    }

    fn ends_in(&self, (mode, options): (&str, &[&str]), std: &str, end: End) {
        let tag = format!("{} {mode} {std}", self.name);
        let root = test_root(&format!("kept-callee-{}-{mode}-{}", self.name, &std[3..]));
        let (main, files) = self.sources();
        let summary = run_fixture(&root, "20", main, "", &files, (options, std), |_| {});
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let stop = get_str(&summary, "stop_reason");
        assert_eq!(self.exit(&root, "src", std), Some(self.value), "{tag}");
        match end {
            Nothing(reason) => {
                assert_eq!(stop, Some(reason), "{tag}\n{patch}");
                assert!(patch.is_empty(), "{tag}\n{patch}");
            }
            In(places) => {
                assert_eq!(stop, Some("refusal_free"), "{tag}\n{patch}");
                self.holds(&root, std, places, &format!("{tag}\n{patch}"));
            }
            Lists(_) => unreachable!("{tag}: only the one pass has a list"),
        }
    }

    /// The published program keeps the value, and each declaration is where it
    /// belongs.
    fn holds(&self, root: &Path, std: &str, places: &[(&str, &str)], tag: &str) {
        apply(root);
        assert_eq!(self.exit(root, "src", std), Some(self.value), "{tag}");
        for (text, namespace) in places {
            assert_eq!(&self.holder(root, text), namespace, "{text}: {tag}");
        }
    }

    /// `m.cpp`, and the other files.
    fn sources(&self) -> (&str, Vec<(&str, &str)>) {
        let main = &self.files.iter().find(|(path, _)| *path == "m.cpp").unwrap().1;
        let others = self.files.iter().filter(|(path, _)| *path != "m.cpp");
        (main, others.map(|(path, text)| (*path, text.as_str())).collect())
    }

    /// Runs the program in one pass, declared as `declared` says, and with the
    /// site ladders, which nothing is declared for. What is published keeps the
    /// value.
    fn passes(&self, standards: &[&str], (causes, stays): Declared, [one_pass, ladders]: [End; 2]) {
        for std in standards {
            self.one_pass(std, causes, stays, one_pass);
            self.ends_in(MODES[1], std, ladders);
        }
    }

    /// The one pass publishes nothing for `causes`, before `Opt` is declared to stay
    /// and after it. So the collision of `Opt` does not hide that the rest is wrong.
    fn refused(&self, standards: &[&str], causes: &'static [&'static str], ladders: End) {
        self.refused_with(standards, &[], causes, ladders);
    }

    /// The same, where the image before `Opt` is declared to stay has the items `before` too.
    fn refused_with(
        &self,
        standards: &[&str],
        before: &[&str],
        causes: &'static [&'static str],
        ladders: End,
    ) {
        let mut all = [before, causes, OPT_STAYS.0].concat();
        all.sort_unstable();
        for std in standards {
            self.one_pass(std, &all, OPT_STAYS.1, Lists(causes));
            self.ends_in(MODES[1], std, ladders);
        }
    }

    fn one_pass(&self, std: &str, causes: &[&str], stays: &str, end: End) -> case_scratch::Scratch {
        let tag = format!("{} one pass {std}", self.name);
        let run = |declared: &str, stays: &str| {
            let name = format!("kept-callee-{}-one-pass{declared}-{}", self.name, &std[3..]);
            let root = test_root(&name);
            let options = one_pass_in(&root, &["--placement-assumptions"]);
            let options: Vec<_> = options.iter().map(String::as_str).collect();
            let (main, files) = self.sources();
            let ended = run_text(&root, "20", main, stays, &files, (&options, std), |_| {});
            (root, ended)
        };
        if !causes.is_empty() {
            let (root, ended) = run("-undeclared", "");
            let list = list_of(&root, &ended);
            assert_eq!(list.causes, causes, "{tag}");
            list.proposes(stays, &tag);
        }
        let (root, ended) = run("", stays);
        assert_eq!(self.exit(&root, "src", std), Some(self.value), "{tag}");
        match end {
            Lists(causes) => assert_eq!(list_of(&root, &ended).causes, causes, "{tag}, declared"),
            In(places) => {
                let summary = fs::read(root.join("summary.json")).expect(&ended.1);
                let summary = json::parse(&summary).unwrap();
                let stop = get_str(&summary, "stop_reason");
                assert_eq!((ended.0, stop), (0, Some("refusal_free")), "{tag}: {}", ended.1);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap();
                self.holds(&root, std, places, &format!("{tag}\n{patch}"));
            }
            Nothing(reason) => unreachable!("{tag}: {reason} is no end of the one pass"),
        }
        root
    }

    /// The value of the program with the whole old root renamed by hand. `None`
    /// if it does not build. `c.cpp` keeps its `Opt`.
    fn by_hand(&self, standards: &[&str], expected: Option<i32>) {
        for std in standards {
            let root = test_root(&format!("kept-callee-{}-hand-{}", self.name, &std[3..]));
            for (path, text) in &self.files {
                let text = match *path {
                    path if path.starts_with("dep/") => text.clone(),
                    _ => text.replace("legacy", "acme").replace("Opt", "Own"),
                };
                let path = root.join("hand").join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            assert_eq!(self.exit(&root, "hand", std), expected, "{} by hand {std}", self.name);
        }
    }

    /// The exit of the program in `dir` with each compiler. They have to agree.
    /// `None` if it does not build.
    fn exit(&self, root: &Path, dir: &str, std: &str) -> Option<i32> {
        let units: Vec<_> = self
            .files
            .iter()
            .map(|(path, _)| *path)
            .filter(|path| Path::new(path).extension().is_some_and(|end| end == "cpp"))
            .collect();
        let gcc = oracle::find_subject(&["g++-13", "g++"]).expect("a g++ on the PATH");
        let exits: BTreeSet<_> = [oracle::oracle().link(), gcc.command()]
            .into_iter()
            .map(|mut compiler| {
                let program = root.join(format!("{dir}.out"));
                compiler.env("TMPDIR", root).current_dir(root.join(dir));
                // The driver of g++ looks for the linker on PATH.
                compiler.env("PATH", ::std::env::var_os("PATH").unwrap());
                compiler.args([&format!("-std={std}"), "-w", "-o"]).arg(&program).args(&units);
                let built = compiler.output().unwrap().status.success();
                built.then(|| proc::program(program).output().unwrap().status.code().unwrap())
            })
            .collect();
        assert_eq!(exits.len(), 1, "{} {dir} {std}: {exits:?}", self.name);
        exits.into_iter().next().unwrap()
    }

    /// The namespace that the declaration with `text` is in.
    fn holder(&self, root: &Path, text: &str) -> String {
        let own = self.files.iter().filter(|(path, _)| !path.starts_with("dep/"));
        let texts: Vec<_> = own
            .map(|(path, _)| fs::read_to_string(root.join("src").join(path)).unwrap())
            .filter(|file| file.contains(text))
            .collect();
        assert_eq!(texts.len(), 1, "{} {text}", self.name);
        let before = &texts[0][..texts[0].find(text).unwrap()];
        let open = before.rfind("namespace ").unwrap();
        before[open + "namespace ".len()..].split_whitespace().next().unwrap().to_owned()
    }
}

pub(super) fn apply(root: &Path) {
    let mut patch = proc::tool("patch");
    patch.args(["-s", "-p0", "-d"]).arg(root.join("src"));
    assert!(patch.arg("-i").arg(root.join("final.patch")).status().unwrap().success());
}

const TOKEN_ONLY: End =
    In(&[("struct Token", "acme"), ("int go(", "legacy"), ("int take(", "legacy")]);
const TAKE_STAYS: End =
    In(&[("struct Token", "acme"), ("int go(", "acme"), ("int take(", "legacy")]);
const ALL_MOVE: End = In(&[("struct Token", "acme"), ("int go(", "acme"), ("int take(", "acme")]);

/// The program the rule is for. `c.cpp` has no selective move, since its `Opt`
/// collides, and it stated nothing for `acme::take`. The engine published
/// nothing.
#[test]
fn wp801_a_call_of_the_destination_does_not_keep_a_partial_move_back() {
    Program::new("plain", TAKE, TOKEN, GO).passes(ALL, OPT_STAYS, [MOVED; 2]);
}

/// The other forms of such a call and of the set it finds.
#[test]
fn wp801_every_form_of_the_callee_moves_with_its_caller() {
    let nested = format!("namespace d {{ {TAKE} }}\n");
    let inline = format!("inline namespace v1 {{ {TAKE} }}\n");
    let pointer = "template <class T> int take(const T *v) { return v->kind; }\n";
    let default_argument = "struct Tag { static constexpr int n = 4; };\n\
        template <class T, class A = Tag> int take(const T &v) { return v.kind + A::n; }\n";
    let own_size = format!("{TOKEN}inline int size(const Token &) {{ return 5; }}\n");
    let by_argument = "inline int size(...) { return 1; }\n\
        template <class T> int take(const T &v) { return size(v) + v.kind; }\n";
    let deduced = GO.replace("take<T>", "take");
    for program in [
        Program::new("nested", &nested, TOKEN, &GO.replace("acme::", "acme::d::")),
        Program::new("inline", &inline, TOKEN, GO),
        Program::new("set", &format!("{TAKE}{pointer}"), TOKEN, GO),
        Program::new("deduced", TAKE, TOKEN, &deduced),
        Program::new("default-argument", default_argument, TOKEN, GO).value(12),
        // `size` moves with `Token` and is found by its argument.
        Program::new("by-argument", by_argument, &own_size, GO).value(13),
        // Only `i.cpp` makes the instance.
        Program::new("other-unit", TAKE, TOKEN, GO)
            .with("i.cpp", "#include \"a.h\"\nint three(int k) { legacy::Token t{k}; return legacy::go(t); }\n")
            .with("m.cpp", "#include \"a.h\"\nint two();\nint three(int);\n\
                  int main() { legacy::Token t{3}; return three(t.kind) + two(); }\n"),
    ] {
        program.passes(ALL, OPT_STAYS, [MOVED; 2]);
    }
}

/// Twelve readers of LLVM's `hash_combine` in one: a header with a kept call in
/// `acme`'s own text. `m.cpp` moves `Token`, `c.cpp` collides, and `e.cpp`
/// reads the header without anything of the old root, or, with `OWN` not
/// defined, without the part that changes.
#[test]
fn wp801_a_reader_with_nothing_to_move_does_not_keep_the_patch_back() {
    let twice = "namespace acme { template <class T> int twice(const T &v) \
                 { return acme::take<T>(v) + 1; } }\n";
    let main = "#include \"a.h\"\nint two();\nint four();\n\
        int main() { legacy::Token t{3}; return legacy::go(t) + two() + 20 * four(); }\n";
    let reader = "#include \"k.h\"\nstruct Pin { int kind; };\n\
        int four() { Pin p{2}; return acme::twice(p); }\n";
    let apart = Program::new("no-root", TAKE, TOKEN, GO)
        .with("k.h", format!("#pragma once\n#include \"dep/d.h\"\n{twice}"))
        .with("t.h", format!("#pragma once\n#include \"k.h\"\nnamespace legacy {{\n{TOKEN}}}\n"));
    let conditional = Program::new("some-movers", TAKE, TOKEN, GO)
        .with(
            "k.h",
            format!(
                "#pragma once\n#include \"dep/d.h\"\n#ifdef OWN\nnamespace legacy {{\n{TOKEN}}}\n\
                 #endif\n{twice}"
            ),
        )
        .with("t.h", "#pragma once\n#define OWN\n#include \"k.h\"\n");
    for program in [apart, conditional] {
        program
            .with("m.cpp", main)
            .with("e.cpp", reader)
            .value(68)
            .passes(ALL, OPT_STAYS, [MOVED; 2]);
    }
}

/// Here every reader has a selective move: `legacy::Old` is in the dependency
/// and stays, and nothing collides.
#[test]
fn wp801_the_same_where_every_reader_has_a_selective_move() {
    let with_old = |name, own: &str, go: &str| {
        let mut program = Program::new(name, TAKE, own, go);
        for (path, text) in &mut program.files {
            match *path {
                "dep/d.h" => text.push_str("namespace legacy { struct Old { int n; }; }\n"),
                "c.cpp" => *text = text.replace("Opt", "Own"),
                _ => {}
            }
        }
        program
    };
    with_old("old", TOKEN, GO).passes(ALL, WHOLE, [MOVED; 2]);
    let long = "template <class T> int take(const T &v, long = 0) { return v.kind + 9; }\n";
    let ambiguous = with_old("old-ambiguous", &format!("{TOKEN}{long}"), GO);
    ambiguous.by_hand(ALL, None);
    ambiguous.ambiguous(WHOLE);
    let better = with_old("old-better", TOKEN, &format!("{BETTER}{GO}"));
    better.by_hand(CONCEPTS, Some(17));
    for std in CONCEPTS {
        better.one_pass(std, &[], "", Lists(FINDS_ANOTHER_AT_5));
        better.ends_in(MODES[1], std, REFUSED);
    }
}

const BETTER: &str =
    "template <class T> requires (sizeof(T) > 1) int take(const T &v) { return v.kind + 9; }\n";
const ONE_TYPE: &str =
    "template <class T> requires (T::K == 3) int take(const T &v) { return v.kind + 9; }\n";
const PLAIN: &str = "inline int take(const Token &v) { return v.kind + 9; }\n";
const REFUSED: End = Nothing("base_verified");
/// The call of the template finds another function, and so does each instance.
const FINDS_ANOTHER_AT_5: &[&str] =
    &["Changed a.h:5", "DerivedChanged a.h:5", "digest_different a.h:4"];
const FINDS_ANOTHER_AT_7: &[&str] =
    &["Changed a.h:7", "DerivedChanged a.h:7", "digest_different a.h:4"];
const FINDS_ANOTHER_AT_8: &[&str] =
    &["Changed a.h:8", "DerivedChanged a.h:8", "digest_different a.h:4"];

impl Program {
    /// Nobody makes an instance of `go`.
    fn uninstantiated(self) -> Program {
        self.with("m.cpp", MAIN.replace("legacy::go(t)", "t.kind"))
    }

    /// Only `i.cpp` makes an instance of `go`.
    fn elsewhere(self) -> Program {
        self.with(
            "i.cpp",
            "#include \"a.h\"\n\
             int three(int k) { legacy::Token t{k}; return legacy::go(t); }\n",
        )
        .with(
            "m.cpp",
            "#include \"a.h\"\nint two();\nint three(int);\n\
             int main() { legacy::Token t{3}; return three(t.kind) + two(); }\n",
        )
    }

    /// Only `c.cpp` makes an instance of `go`. The program is 5 and what `go` gives.
    fn called_by_c(self) -> Program {
        self.with("m.cpp", MAIN.replace("legacy::go(t)", "t.kind")).with(
            "c.cpp",
            "#include \"a.h\"\nnamespace legacy { struct Opt { int x; }; }\n\
             int two() { legacy::Token t{3}; legacy::Opt o{2}; return o.x + legacy::go(t); }\n",
        )
    }

    fn report(&self, (mode, options): (&str, &[&str]), std: &str) -> Value {
        let root = test_root(&format!("kept-callee-{}-{mode}-only-{}", self.name, &std[3..]));
        let main = &self.files.iter().find(|(path, _)| *path == "m.cpp").unwrap().1;
        let files: Vec<_> = self
            .files
            .iter()
            .filter(|(path, _)| *path != "m.cpp")
            .map(|(path, text)| (*path, text.as_str()))
            .collect();
        run_fixture(&root, "20", main, "", &files, (options, std), |_| {})
    }

    /// The nodes that the refused images of the engine differ in.
    fn rows(&self, std: &str) -> BTreeSet<String> {
        let mut nodes = BTreeSet::new();
        collect(&self.report(MODES[0], std), &mut nodes);
        nodes
    }
}

/// The kind of each finding and the node it is at, `kind node`.
fn collect(value: &Value, nodes: &mut BTreeSet<String>) {
    if let Some(evidence) = get_field(value, "evidence") {
        let node = get_field(evidence, "post").and_then(|post| get_str(post, "node"));
        if let (Some(kind), Some(node)) = (get_str(evidence, "kind"), node) {
            nodes.insert(format!("{kind} {node}"));
        }
    }
    match value {
        Value::Array(items) => items.iter().for_each(|item| collect(item, nodes)),
        Value::Object(fields) => fields.iter().for_each(|(_, item)| collect(item, nodes)),
        _ => {}
    }
}

/// `legacy::take` lands before the kept call and is the better match: the
/// program goes from 8 to 17. The comparison refuses it by the call's lookup
/// in the template and by the function the instance calls.
#[test]
fn wp801_a_better_function_before_the_call_is_not_published() {
    let deduced = GO.replace("take<T>", "take");
    let plain: &[_] = &["Changed a.h:5", "DerivedChanged a.h:5", "digest_different a.h:5"];
    for (name, own, go, standards, causes) in [
        ("better", BETTER, GO, CONCEPTS, FINDS_ANOTHER_AT_5),
        ("better-deduced", BETTER, &deduced, CONCEPTS, FINDS_ANOTHER_AT_5),
        ("function", PLAIN, &deduced, ALL, plain),
    ] {
        let go = format!("{own}{go}");
        let program = Program::new(name, TAKE, TOKEN, &go);
        program.by_hand(standards, Some(17));
        program.refused(standards, causes, REFUSED);
    }
    let go = format!("{BETTER}{GO}");
    let program = Program::new("better-elsewhere", TAKE, TOKEN, &go).elsewhere();
    program.by_hand(CONCEPTS, Some(17));
    program.refused(CONCEPTS, FINDS_ANOTHER_AT_5, REFUSED);
}

/// Nobody makes an instance, so no value can change. The lookup in the
/// template is another one all the same, and its row alone refuses.
///
/// one pass publishes: see WP-1070. With `Opt` declared to stay it publishes this
/// image. The digest is equal, as no code comes from the template.
#[test]
fn wp801_a_better_function_is_refused_by_the_lookup_alone_where_nothing_calls_it() {
    let _back_out = back_out::back_out();
    let program =
        Program::new("better-unused", TAKE, TOKEN, &format!("{BETTER}{GO}")).uninstantiated();
    program.by_hand(CONCEPTS, Some(8));
    program.ends(CONCEPTS, [REFUSED; 2]);
    assert_eq!(program.rows("c++23"), ["Changed UnresolvedLookupExpr".to_owned()].into());
}

/// A function that is declared after a qualified call is not found by it.
#[test]
fn wp801_a_better_function_after_the_call_is_published() {
    let deduced = GO.replace("take<T>", "take");
    for (name, own, go, standards) in [
        ("after", BETTER, GO, CONCEPTS),
        ("after-deduced", BETTER, &deduced, CONCEPTS),
        ("after-function", PLAIN, &deduced, ALL),
    ] {
        let program = Program::new(name, TAKE, TOKEN, &format!("{go}{own}"));
        program.by_hand(standards, Some(8));
        program.passes(standards, OPT_STAYS, [ALL_MOVE; 2]);
    }
}

/// The function is a match for `Token` alone. The engine moves `Token` and
/// keeps the function and the caller. The ladders have no candidate for a
/// kept name and take everything back.
#[test]
fn wp801_a_function_for_one_type_stays_with_the_caller() {
    for (name, go) in
        [("one-type", GO.to_owned()), ("one-type-deduced", GO.replace("take<T>", "take"))]
    {
        let program = Program::new(name, TAKE, TOKEN, &format!("{ONE_TYPE}{go}"));
        program.by_hand(CONCEPTS, Some(17));
        let stays: Declared = (
            &[
                "Changed a.h:5",
                "DerivedChanged a.h:4",
                "DerivedChanged a.h:5",
                "digest_different a.h:4",
                "sema_no_member c.cpp:3",
                "sema_redefinition c.cpp:2",
            ],
            "stay legacy::Opt\nstay legacy::go\nstay legacy::take\n",
        );
        program.passes(CONCEPTS, stays, [TOKEN_ONLY, REFUSED]);
    }
}

/// `legacy::take` has the signature of the function the call finds. It stays,
/// also where only the dependency's own unit defines the other one, so that
/// the image would compile and be right by chance.
#[test]
fn wp801_a_function_of_the_same_signature_stays() {
    let same = format!("{TOKEN}template <class T> int take(const T &v) {{ return v.kind + 1; }}\n");
    let defined = Program::new("same", TAKE, &same, GO);
    defined.by_hand(ALL, None);
    let stays = "stay legacy::Opt\nstay legacy::take\n";
    let causes: &[_] =
        &["sema_no_member c.cpp:3", "sema_redefinition c.cpp:2", "sema_redefinition t.h:5"];
    defined.passes(ALL, (causes, stays), [TAKE_STAYS; 2]);

    let declared = "struct Raw { int kind; };\ntemplate <class T> int take(const T &v);\n\
        extern template int take<Raw>(const Raw &);\n";
    let go = "template <class T> struct Of { using type = acme::Raw; };\n\
        template <class T> int go(const T &v) {\n  \
        typename Of<T>::type r{v.kind};\n  \
        return acme::take<typename Of<T>::type>(r);\n}\n";
    let source = "#include \"d.h\"\nnamespace acme {\n\
        template <class T> int take(const T &v) { return v.kind + 10; }\n\
        template int take<Raw>(const Raw &);\n}\n";
    let program = Program::new("same-declared", declared, &same, go).with("dep/d.cpp", source);
    let causes: &[_] = &[
        "Changed dep/d.h:5",
        "Removed t.h:5",
        "digest_unknown t.h:5",
        "sema_no_member c.cpp:3",
        "sema_redefinition c.cpp:2",
    ];
    program.value(18).passes(ALL, (causes, stays), [TAKE_STAYS; 2]);
}

impl Program {
    /// `legacy::take` moves and makes the call ambiguous. The one pass lists the call
    /// and proposes that the caller stays. That alone cures nothing: the call names
    /// `acme` from there too. With `take` declared, which `--back-out` kept as well
    /// and no list proposes, the run publishes. `rest` is what else is wrong.
    fn ambiguous(&self, (rest, stays): Declared) {
        const CALL: &[&str] = &["sema_ovl_ambiguous_call a.h:4"];
        let mut causes = [CALL, rest].concat();
        causes.sort_unstable();
        let caller = format!("{stays}stay legacy::go\n");
        let both = format!("{caller}stay legacy::take\n");
        for std in ALL {
            self.one_pass(std, &causes, &caller, Lists(CALL));
            self.one_pass(std, &[], &both, TOKEN_ONLY);
            self.ends_in(MODES[1], std, TOKEN_ONLY);
        }
    }
}

/// The function would make the call ambiguous. It stays, and so does the caller.
#[test]
fn wp801_a_function_that_makes_the_call_ambiguous_stays() {
    let long = "template <class T> int take(const T &v, long = 0) { return v.kind + 9; }\n";
    let inline = format!("inline namespace v1 {{ {TAKE} }}\n");
    let ambiguous = format!("{TOKEN}{TAKE}");
    for program in [
        Program::new("ambiguous", TAKE, &format!("{TOKEN}{long}"), GO),
        // Not a redefinition: the one of the destination is in `acme::v1`.
        Program::new("ambiguous-inline", &inline, &ambiguous, GO),
    ] {
        program.by_hand(ALL, None);
        program.ambiguous(OPT_STAYS);
    }
}

/// The call finds the function through a using-declaration of the destination,
/// or in its inline namespace, and `legacy::take` would be a better match.
#[test]
fn wp801_a_better_function_beside_a_using_declaration_or_inline_namespace_is_not_published() {
    let own = format!("{TOKEN}{BETTER}");
    let inline = format!("inline namespace v1 {{ {TAKE} }}\n");
    let dep = format!(
        "#pragma once\nnamespace third {{ {TAKE} }}\nnamespace acme {{\n{OPT}using third::take;\n}}\n"
    );
    for program in [
        Program::new("better-using", TAKE, &own, GO).with("dep/d.h", dep),
        Program::new("better-inline", &inline, &own, GO),
    ] {
        program.by_hand(CONCEPTS, Some(17));
        let causes = &["Changed a.h:4", "DerivedChanged a.h:4", "digest_different t.h:5"];
        program.refused(CONCEPTS, causes, REFUSED);
    }
}

/// A friend that only its argument finds changes nothing for a qualified call.
#[test]
fn wp801_a_hidden_friend_moves_with_its_class() {
    let own = "struct Token { int kind; static constexpr int K = 3;\n  \
        friend int take(const Token &v) { return v.kind + 9; } };\n";
    for (name, go) in [("friend", GO.to_owned()), ("friend-deduced", GO.replace("take<T>", "take"))]
    {
        let program = Program::new(name, TAKE, own, &go);
        program.by_hand(ALL, Some(8));
        program.passes(ALL, OPT_STAYS, [MOVED; 2]);
    }
}

/// In `c.cpp` the set of the call has a function of the old root too, since
/// `acme` names it with a using-declaration there. That reader states no
/// other set than the others can, and the patch is kept back as before.
#[test]
fn wp801_a_reader_with_another_set_keeps_the_patch_back() {
    let other = "#pragma once\n#include \"t.h\"\nnamespace legacy {\n\
        template <class T> int take(const T *v) { return v->kind + 9; }\n}\n\
        namespace acme { using legacy::take; }\n";
    let reader = "#include \"v.h\"\n#include \"a.h\"\nnamespace legacy { struct Opt { int x; }; }\n\
        int two() { legacy::Token t{1}; legacy::Opt o{4}; return o.x + t.kind; }\n";
    let program =
        Program::new("another-set", TAKE, TOKEN, GO).with("v.h", other).with("c.cpp", reader);
    let causes: &[_] = &["sema_no_member c.cpp:4", "sema_redefinition c.cpp:3", "slot a.h:4"];
    let still = Lists(&["slot a.h:4"]);
    program.passes(ALL, (causes, OPT_STAYS.1), [still, Nothing("verify_rejected")]);
}

/// A set with a function of the old root is not in the destination: what
/// `acme` names with a using-declaration moves. The readers with a selective
/// move still state such a set, `c.cpp` does not, and the place counts as
/// unobserved, where a set of `acme` alone counts for nothing.
#[test]
fn wp801_a_set_with_a_function_of_the_old_root_is_still_stated() {
    let other = "template <class T> int take(const T *v) { return v->kind + 9; }\n";
    let own = format!("{TOKEN}{other}}}\nnamespace acme {{ using legacy::take;\n");
    let mixed = Program::new("mixed-set", TAKE, &own, GO);
    let another = &["slot a.h:4"];
    mixed.refused(ALL, another, Nothing("verify_rejected"));
    let unobserved = |program: &Program, end| {
        let root = program.one_pass("c++23", &[], OPT_STAYS.1, end);
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        get_u64(&summary, "m4.rq.judge.unobserved")
    };
    assert_eq!(unobserved(&mixed, Lists(another)), Some(1));
    assert_eq!(unobserved(&Program::new("own-set", TAKE, TOKEN, GO), MOVED), Some(0));
}

/// The kept text would find `acme::acme` once the caller is in `acme`. The
/// caller stays, and no run had another spelling to write for it.
#[test]
fn wp801_a_text_that_would_find_another_namespace_keeps_its_caller() {
    let inner = "template <class T> int take(const T &v) { return v.kind + 40; }";
    let wrong =
        Program::new("nested-root", &format!("{TAKE}namespace acme {{ {inner} }}\n"), TOKEN, GO);
    wrong.by_hand(ALL, Some(48));
    let stays = In(&[("struct Token", "acme"), ("int go(", "legacy")]);
    let both = "stay legacy::Opt\nstay legacy::go\n";
    let causes: &[_] = &[
        "Changed a.h:4",
        "DerivedChanged a.h:4",
        "digest_different dep/d.h:5",
        "sema_no_member c.cpp:3",
        "sema_redefinition c.cpp:2",
    ];
    wrong.passes(ALL, (causes, both), [stays; 2]);
    let empty = "namespace acme { struct none {}; }\n";
    let missing = Program::new("nested-root-empty", &format!("{TAKE}{empty}"), TOKEN, GO);
    missing.by_hand(ALL, None);
    let causes: &[_] = &[
        "sema_no_member a.h:4",
        "sema_no_member c.cpp:3",
        "sema_redefinition c.cpp:2",
        "sema_unexpected_typedef_ident a.h:4",
    ];
    missing.passes(ALL, (causes, both), [stays, REFUSED]);
}

const ISA: &str = "template <class To, class From> bool isa(const From &f) { return f.kind == To::K; }\n\
    inline int f(int a) { return a + 1; }\n";

/// `legacy` names two functions of `acme` with using-declarations, and they
/// move. Two calls that name `acme` itself keep their text: one in a template
/// that moves, one in `acme`'s own.
#[test]
fn wp801_a_call_beside_a_using_declaration_that_moves_is_published() {
    let using = "using acme::isa;\nusing acme::f;\n";
    let own = format!("{using}{TOKEN}");
    let go = "template <class T> int go(const T &v) { return acme::isa<Token>(v) + 1; }\n";
    Program::new("beside-using", ISA, &own, go).value(7).passes(ALL, OPT_STAYS, [MOVED; 2]);

    let late =
        "#pragma once\nnamespace acme {\nstruct Q { int kind; static constexpr int K = 3; };\n}\n";
    let header = "#pragma once\n#include \"t.h\"\n#include \"dep/late.h\"\nnamespace legacy {\n\
         template <class T> int go(const T &v) { return v.kind; }\n}\nnamespace acme {\n\
         template <class T> int use(const T &q) { return acme::isa<Q>(q) + isa<Q>(q) + f(q.kind); }\n\
         inline int use2() { return acme::f(1) + f(2); }\n}\n";
    let main = "#include \"a.h\"\nint two();\nint main() {\n  legacy::Token t{3};\n  acme::Q q{3};\n  \
        return legacy::go(t) + acme::use(q) + acme::use2() + two();\n}\n";
    Program::new("own-text", ISA, &own, "")
        .with("dep/late.h", late)
        .with("a.h", header)
        .with("m.cpp", main)
        .value(19)
        .passes(ALL, OPT_STAYS, [MOVED; 2]);
}

/// The call finds `third::isa` only through a using-directive of `acme`, and
/// `legacy` has a using-declaration of the same function, by the name in `acme`
/// or in `third`. All of it moves. The using-declaration then stands in `acme` and
/// answers the call before the using-directive does, with the same function
/// (WP-967). In the `-whole` programs no class collides.
///
/// The caller stayed before WP-967, and the ladders published nothing. The earlier
/// end rested on a refused construction of the move: the front end counted the
/// using-declaration as a collision, so a reader had no movement and no answer.
/// Now it has both, and the function is the one the source calls. Both modes publish
/// the same places, and the program keeps its value.
#[test]
fn wp801_a_call_that_a_using_directive_answers_moves_with_the_using_declaration() {
    let dep = format!(
        "#pragma once\nnamespace third {{ {ISA} }}\nnamespace acme {{ using namespace third; }}\n\
         namespace acme {{ {OPT} }}\n"
    );
    for (name, whole, using, moved) in [
        ("directive", "directive-whole", "using acme::isa;\n", USING_ACME_MOVED),
        ("directive-third", "directive-third-whole", "using third::isa;\n", USING_THIRD_MOVED),
    ] {
        let own = format!("{using}{TOKEN}");
        let partial = Program::new(name, "", &own, CALLS_ISA).with("dep/d.h", dep.clone()).value(7);
        partial.passes(ALL, OPT_STAYS, [moved; 2]);
        let whole = Program::new(whole, "", &own, CALLS_ISA).with("dep/d.h", dep.clone()).value(7);
        whole.with("c.cpp", "int two() { return 5; }\n").passes(ALL, WHOLE, [moved; 2]);
    }
}

const CALLS_ISA: &str =
    "template <class T> int go(const T &v) { return acme::isa<Token>(v) + 1; }\n";
/// The caller is found by its whole text, so the call is as it was.
const USING_ACME_MOVED: End = In(&[
    ("struct Token", "acme"),
    ("int go(const T &v) { return acme::isa<Token>(v) + 1; }", "acme"),
    ("using acme::isa;", "acme"),
]);
const USING_THIRD_MOVED: End = In(&[
    ("struct Token", "acme"),
    ("int go(const T &v) { return acme::isa<Token>(v) + 1; }", "acme"),
    ("using third::isa;", "acme"),
]);
const USING_MID_MOVED: End = In(&[
    ("struct Token", "acme"),
    ("int go(const T &v) { return acme::isa<Token>(v) + 1; }", "acme"),
    ("using mid::isa;", "acme"),
]);

/// `c.cpp` makes the instance and has a class that collides, so its reader has a
/// selective move and states what the call finds: `third::isa` itself, through a
/// using-directive. The image finds it through the using-declaration that moved.
/// That is the same choice. In `same-choice-chain` the using-declaration names
/// another one. `slip verify` accepts the image too.
#[test]
fn wp967_a_function_found_through_the_moved_using_declaration_is_the_same_choice() {
    let dep = format!(
        "#pragma once\nnamespace third {{ {ISA} }}\nnamespace mid {{ using third::isa; }}\n\
         namespace acme {{ using namespace third; }}\nnamespace acme {{ {OPT} }}\n"
    );
    for (name, using, moved) in [
        ("same-choice", "using third::isa;\n", USING_THIRD_MOVED),
        ("same-choice-chain", "using mid::isa;\n", USING_MID_MOVED),
    ] {
        let program = Program::new(name, "", &format!("{using}{TOKEN}"), CALLS_ISA)
            .with("dep/d.h", dep.as_str())
            .called_by_c()
            .value(7);
        program.by_hand(ALL, Some(7));
        program.passes(ALL, OPT_STAYS, [moved; 2]);
        let one_pass = [&["--placement-assumptions"][..], &ONE_PASS].concat();
        for (mode, steps) in [(("one-pass", &*one_pass), OPT_STAYS.1), (MODES[1], "")] {
            let tag = format!("kept-callee-{name}-{}-verified", mode.0);
            let (root, summary, _) = run_files(&tag, &program.files, steps, mode, "c++17");
            verified(&root, &summary, false, &tag);
        }
    }
}

/// The destination reaches two overloads through using-directives. The
/// using-declaration of the old root names one of them. In `acme` it would answer
/// the call alone and hide the other, which `second` has.
fn hides(name: &'static str, second: &str, value: i32) -> Program {
    let first = "template <class To, class From> bool isa(From &f) { return f.kind == To::K; }\n";
    let dep = format!(
        "#pragma once\nnamespace third {{\n{first}}}\nnamespace fourth {{\n{second}}}\n\
         namespace acme {{ using namespace third; using namespace fourth; }}\n\
         namespace acme {{ {OPT} }}\n"
    );
    let own = format!("using third::isa;\n{TOKEN}");
    let program =
        Program::new(name, "", &own, CALLS_ISA).with("dep/d.h", dep).called_by_c().value(value);
    program.by_hand(ALL, Some(7));
    program
}

/// The hidden one is the better match, and the program with all of the old root renamed by
/// hand gives 7 in place of 6.
#[test]
fn wp967_a_moved_using_declaration_that_hides_an_overload_is_not_published() {
    let better =
        "template <class To, class From> bool isa(const From &f) { return f.kind != To::K; }\n";
    let causes = &["denotes_other a.h:4", "digest_different dep/d.h:3"];
    // `m.cpp` refutes the name in the image that `c.cpp` does not parse with. Its digest is equal,
    // so the place is the item, and the others are of the plan that looks past the collision.
    hides("hides-better", better, 6).refused_with(ALL, &["slot a.h:4"], causes, REFUSED);
}

/// The hidden one takes a pointer, so the call never fits it. The name finds a smaller set and
/// the call the same function: each digest is equal, and that settles the name (WP-1128).
/// What is published gives 7 as before, with both compilers.
#[test]
fn wp1128_a_moved_using_declaration_that_hides_another_overload_is_published() {
    let pointer =
        "template <class To, class From> bool isa(const From *f) { return f->kind != To::K; }\n";
    // Before `Opt` is declared to stay the image is refused for `c.cpp`, and the place is open.
    let open =
        (&["sema_no_member c.cpp:3", "sema_redefinition c.cpp:2", "slot a.h:4"][..], OPT_STAYS.1);
    hides("hides-other", pointer, 7).passes(ALL, open, [USING_THIRD_MOVED, REFUSED]);
}

const CLOSER: &str = "template <class To> bool isa(const Token &f) { return f.kind != To::K; }\n";

/// `acme` has `third::isa` through a using-directive, and `fourth` has another `isa`.
fn directive(name: &'static str, own: &str) -> Program {
    let dep = format!(
        "#pragma once\nnamespace third {{ {ISA} }}\nnamespace acme {{ using namespace third; }}\n\
         namespace fourth {{ {} }}\nnamespace acme {{ {OPT} }}\n",
        ISA.replace("==", "!=")
    );
    Program::new(name, "", own, CALLS_ISA).with("dep/d.h", dep)
}

/// Only `c.cpp` reads the overload that fits better.
fn directive_reader() -> Program {
    let other = format!("#pragma once\n#include \"t.h\"\nnamespace legacy {{\n{CLOSER}}}\n");
    directive("directive-reader", &format!("using acme::isa;\n{TOKEN}"))
        .with("o.h", other)
        .with("m.cpp", MAIN.replace("legacy::go(t)", "t.kind"))
        .with(
            "c.cpp",
            "#include \"o.h\"\n#include \"a.h\"\nnamespace legacy { struct Opt { int x; }; }\n\
             int two() { legacy::Token t{3}; legacy::Opt o{3}; return o.x + legacy::go(t); }\n",
        )
}

/// The files of that program, for `outcome_digest/wp986_engine.rs`.
pub(super) fn directive_reader_files() -> Vec<(&'static str, String)> {
    directive_reader().files
}

/// Wrong twins of that program. The comparison of the two images has to refuse. `better`: the old
/// root has an overload that fits better, beside the using-declaration.
/// `hides`: the using-declaration that moves names another function than the
/// one the using-directive gives. `reader`: only `c.cpp` reads the overload.
///
/// The ladders of `reader` end `base_verified`, with both rows in their report, as
/// before WP-967. Between that and WP-986 they ended `verify_rejected`, without
/// them: the front end refused the partial moves of `legacy::isa` for what a
/// using-directive of `acme` shows, and no image that the ladders judge got as far.
/// It does not compare that any more. Old search only; not cured. Nothing is
/// published, as before.
#[test]
fn wp798_a_moved_using_declaration_that_answers_with_another_function_is_not_published() {
    const BY_THE_LOOKUP: &[&str] = &["denotes_other a.h:4", "digest_different dep/d.h:2"];
    // `d::isa` names another function too.
    const BY_BOTH: &[&str] =
        &["Added t.h:5", "Removed t.h:5", "denotes_other a.h:4", "digest_different dep/d.h:2"];
    let better = directive("directive-better", &format!("using acme::isa;\n{TOKEN}{CLOSER}"));
    let nested = format!("using fourth::isa;\nnamespace d {{ using acme::isa; }}\n{TOKEN}");
    let hides = directive("directive-hides", &nested);
    better.value(7).refused_by(6, BY_THE_LOOKUP);
    hides.value(7).refused_by(6, BY_BOTH);
    let reader = directive_reader();
    // `Opt` is one line further down there.
    let causes = &[
        "denotes_other a.h:4",
        "digest_different dep/d.h:2",
        "sema_no_member c.cpp:4",
        "sema_redefinition c.cpp:3",
    ];
    reader.by_hand(ALL, Some(7));
    reader.passes(ALL, (causes, OPT_STAYS.1), [Lists(BY_THE_LOOKUP), REFUSED]);
    reader.ladders_say_why();
}

impl Program {
    /// With all of the old root renamed by hand the program gives `wrong`. No mode
    /// publishes it, and the one pass names `causes`.
    fn refused_by(&self, wrong: i32, causes: &'static [&'static str]) {
        self.by_hand(ALL, Some(wrong));
        self.refused(ALL, causes, REFUSED);
        self.ladders_say_why();
    }

    /// The rows of the ladders: the lookup in the template, and the function that
    /// the instance calls.
    fn ladders_say_why(&self) {
        for std in ALL {
            let mut rows = BTreeSet::new();
            collect(&self.report(MODES[1], std), &mut rows);
            for row in ["Changed UnresolvedLookupExpr", "DerivedChanged DeclRefExpr"] {
                assert!(rows.contains(row), "{} {std}: {rows:?}", self.name);
            }
        }
    }
}

const OPERATORS: &str = "struct Out { int n; };\n\
    template <class A, class B> bool operator==(const A &a, const B &b) { return a.kind == b.kind; }\n\
    template <class S, class B> S &operator<<(S &s, const B &b) { s.n += b.kind; return s; }\n";
const OPERATOR_CALLS: &str = "template <class T> int go(const T &v) {\n  \
    T w = v;\n  acme::Out o{0};\n  acme::operator<<(o, w);\n  \
    return o.n * (acme::operator==(v, w) ? 1 : 20);\n}\n";

/// Operators called by name, and one that would be the better match.
#[test]
fn wp801_a_call_of_an_operator_by_its_name() {
    let using = "template <class T> int go(const T &v) {\n  using acme::operator==;\n  \
        T w = v;\n  return v.kind * (operator==(v, w) ? 1 : 20);\n}\n";
    Program::new("operator", OPERATORS, TOKEN, OPERATOR_CALLS).passes(ALL, OPT_STAYS, [MOVED; 2]);
    Program::new("operator-using", OPERATORS, TOKEN, using).passes(ALL, OPT_STAYS, [MOVED; 2]);
    let equal =
        "inline bool operator==(const Token &a, const Token &b) { return a.kind != b.kind; }\n";
    let shift = "inline acme::Out &operator<<(acme::Out &s, const Token &b) \
        { s.n += b.kind + 9; return s; }\n";
    for (name, own, wrong, causes) in [
        ("operator-equal", equal, 65, FINDS_ANOTHER_AT_8),
        ("operator-shift", shift, 17, FINDS_ANOTHER_AT_7),
    ] {
        let program = Program::new(name, OPERATORS, &format!("{TOKEN}{own}"), OPERATOR_CALLS);
        program.by_hand(ALL, Some(wrong));
        program.refused(ALL, causes, REFUSED);
    }
}

/// Only argument-dependent lookup finds the function, so the set at the
/// definition is empty. No reader has a key for an empty set, before or now.
#[test]
fn wp801_a_call_with_an_empty_set_is_left_to_the_comparison() {
    let go = "template <class T> int go(const T &v) { return pick(v); }\n";
    let own = format!("{TOKEN}inline int pick(const Token &v) {{ return v.kind; }}\n");
    Program::new("empty-set", "", &own, go).passes(ALL, OPT_STAYS, [MOVED; 2]);

    let better = "template <class T> requires (sizeof(T) > 1) int pick(const T &v) { return v.kind + 40; }\n";
    let own = format!("{TOKEN}template <class T> int pick(const T &v) {{ return v.kind; }}\n");
    let program = Program::new("empty-set-better", better, &own, go);
    program.by_hand(CONCEPTS, Some(48));
    // The ladders write a changed `c.cpp`, where `Opt` stays, and nothing else.
    let stays = In(&[("struct Token", "legacy"), ("int go(", "legacy")]);
    let causes = &["Changed a.h:4", "DerivedChanged a.h:4", "digest_different dep/d.h:4"];
    program.refused(CONCEPTS, causes, stays);
}

/// A known limit: the call finds the function of `acme` through a
/// using-declaration of the old root. Such a set is still stated, so the
/// readers of the engine do not agree, as in the first program before this
/// rule. The one pass lists the call and publishes nothing. The ladders publish.
#[test]
fn wp801_known_limit_the_engine_keeps_a_function_found_through_the_old_root() {
    let own = format!("{TOKEN}namespace ut {{ using acme::take; }}\n");
    let through = Program::new("through-old-root", TAKE, &own, &GO.replace("acme::", "ut::"));
    through.refused(ALL, &["slot a.h:4"], MOVED);
}

/// A known limit: the plan edits the call. Its qualifier is an alias of the old
/// root, and the function it finds is in `acme` already. The rule is for a call
/// that keeps its text, so the readers with a selective move state this set,
/// and `c.cpp`, whose own move collides, does not. The one pass lists the call,
/// and with the alias declared to stay it publishes what the ladders publish.
/// `--back-out` kept `Token` too, which nothing asks for: the call keeps its text
/// in both images.
#[test]
fn wp801_known_limit_the_engine_keeps_a_call_that_the_plan_edits() {
    let take = TAKE.replace("v.kind;", "v.kind + 1;");
    let own = format!("{TOKEN}namespace al = ::acme;\n");
    let go = format!("}}\nnamespace user {{\n{}", GO.replace("acme::", "legacy::al::"));
    let edited = Program::new("edited-alias", &take, &own, &go)
        .with("m.cpp", MAIN.replace("legacy::go", "user::go"))
        .value(9);
    let published = In(&[
        ("struct Token", "acme"),
        ("int go(const T &v) { return legacy::al::take<T>(v); }", "user"),
    ]);
    let kept = In(&[
        ("struct Token", "legacy"),
        ("int go(const T &v) { return legacy::al::take<T>(v); }", "user"),
    ]);
    let causes: &[_] = &[
        "sema_no_member c.cpp:3",
        "sema_redefinition c.cpp:2",
        "sema_undeclared_var_use a.h:6",
        "slot a.h:6",
    ];
    let stays = "stay legacy::Opt\nstay legacy::al\n";
    edited.passes(ALL, (causes, stays), [published; 2]);
    // What `--back-out` kept.
    for std in ALL {
        edited.one_pass(std, &[], &format!("{stays}stay legacy::Token\n"), kept);
    }
}

/// `legacy` has a using-declaration of a function of a third namespace, a template names
/// it as `legacy::isa`, and `acme` has that name too. Neither mode publishes anything, so
/// the program keeps its value. In `better-overload` that is needed: with all of the old
/// root renamed by hand the program gives 1.
///
/// The using-declaration moves with the rest. In `other-overload` and `better-overload`
/// the call then finds two functions in place of one. That is another set, and it is
/// refused as it has to be. In `same-using` and `same-directive` the set is the same, and
/// the comparison refuses the namespace in front of the name, `legacy` before and `acme`
/// after. The front end took no move of the using-declaration of `same-using` before
/// WP-978, and that of the other three before WP-967. So the ladders kept it back and
/// moved the rest.
///
/// one pass publishes: see WP-1070. It publishes `same-using` and `same-directive`,
/// where the value stays, and refuses the other two.
#[test]
fn wp801_a_call_by_the_old_name_beside_two_using_declarations_publishes_nothing() {
    const OTHER: &str = "#pragma once\nnamespace other {";
    let _back_out = back_out::back_out();
    let go = "template <class T> int go(const T &v) { return legacy::isa<Token>(v) + 1; }\n";
    let main = "#include \"a.h\"\nint main() { legacy::Token t{3}; return legacy::go(t); }\n";
    let own = format!("using other::isa;\n{TOKEN}");
    let program = |name, acme: &str| {
        Program::new(name, "", &own, go)
            .with("dep/d.h", format!("{OTHER} {ISA} }}\nnamespace acme {{ {acme} }}\n"))
            .with("m.cpp", main)
            .with("c.cpp", "int two() { return 5; }\n")
            .value(2)
    };
    // The ladders moved `Token` and `go`: old search only; not cured.
    program("same-using", "using other::isa;").ends(ALL, [REFUSED; 2]);
    program("same-directive", "using namespace other;").ends(ALL, [REFUSED; 2]);
    let unlike = "template <class To> bool isa(int f) { return f == To::K; }";
    program("other-overload", unlike).ends(ALL, [REFUSED; 2]);
    let better = "template <class To, class From> requires (sizeof(From) > 1) \
                  bool isa(const From &f) { return false; }";
    let better = program("better-overload", better);
    better.by_hand(CONCEPTS, Some(1));
    better.ends(CONCEPTS, [REFUSED; 2]);
}
