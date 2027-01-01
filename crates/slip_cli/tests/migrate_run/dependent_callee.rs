//! WP-973 (`spec/landed/migrate/WP-973.md`): the callee `name<...>` of a dependent call in a
//! template that moves is written with the path of what its definition found, and the judge
//! decides. The same for a plain `name` (`spec/landed/migrate/WP-1038.md`).
//!
//! The programs are reduced from real code. Each compiler reads them in turn, and builds the
//! sources and the image.
use super::conflict_list::{at, items, records, strings, what};
use super::could_find_rows::{judged, last_judged};
use super::emitted_images::{Compiler, Ran, clang};
use super::equal_undecided::{Case, compilers, moved, value};
use super::one_pass::{ONE_PASS, by_compiler};
use super::wp463_ladders::rows;
use super::*;
use slip_model::verdict::FindingKind;

const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
/// The judged pass, which a compiler judges.
const COMPILED: &[&str] = &["--judged-control"];
/// The pass in which the digest is asked first, and the compiler where it does not know.
const FIRST: &[&str] = &["--judged-control", "--outcome-digest", "first"];
const CONVERTS: &str = "constexpr operator long() const { return 1000; }";
const LIB: &str = "namespace legacy {\nstruct Nano {}; struct Micro {};\n\
                   template <class A, class B> constexpr long conv(long v) { return v / 1000; }\n}\n";
/// The path of the callee, with the template arguments, which have theirs without this rule.
const PATH: &str = "return ::legacy::conv<::legacy::Nano, ::legacy::Micro>(ns);";
const BARE: &str = "return conv<::legacy::Nano, ::legacy::Micro>(ns);";
const NOT_USED: &str = "long other() { return 1; }";

/// `m.cpp` after its include: the class template with `member`, `rest`, and what `main` returns.
fn program(member: &str, rest: &str, value: &str) -> String {
    format!(
        "namespace legacy {{ namespace proj {{\n\
         template <class T> struct Waiter {{ {member} constexpr auto f() const; }};\n\
         template <class T> constexpr auto Waiter<T>::f() const {{ return conv<Nano, Micro>(ns); }}\n\
         {rest}\n}} }}\nint main() {{ return (int)({value}); }}\n"
    )
}

/// The same with a function that is no `constexpr` one and has its type written.
fn plain(member: &str, rest: &str, value: &str) -> String {
    let text = program(member, rest, value);
    text.replace("constexpr auto", "long").replace(" const;", ";").replace(" const {", " {")
}

/// `text` in the namespace that moves, and what `use` returns.
fn whole(text: &str) -> String {
    format!(
        "namespace legacy {{ namespace proj {{\n{text}\n}} }}\n\
         int main() {{ return (int)legacy::proj::use(); }}\n"
    )
}

/// The library and a class whose namespace has a function of the name for it. `convert` is a
/// member of the class.
fn with_other(convert: &str) -> String {
    format!(
        "{LIB}namespace other {{\nstruct Tag {{ {convert} }};\n\
         template <class A, class B> constexpr long conv(Tag) {{ return 7; }}\n}}\n"
    )
}

struct Ended<'a> {
    code: i32,
    out: String,
    ran: Ran,
    by: (&'a Compiler, &'a str),
}

/// One run from `legacy` to `acme`. `lib` is the read-only `dep/lib.h`.
fn run<'a>(
    tag: &str,
    lib: &str,
    body: &str,
    by: (&'a Compiler, &'a str),
    options: &[&str],
) -> Ended<'a> {
    let lib = format!("#pragma once\n{lib}");
    let main = format!("#include \"dep/lib.h\"\n{body}");
    run_files(&format!("wp973-{tag}"), &[("dep/lib.h", &lib), ("m.cpp", &main)], by, options)
}

/// The same with these files. Each `.cpp` is a reader, and `m.cpp` is one of them.
fn run_files<'a>(
    tag: &str,
    files: &[(&'static str, &str)],
    by: (&'a Compiler, &'a str),
    options: &[&str],
) -> Ended<'a> {
    let case = Case::new(tag, files);
    let options = [options, &["--rounds-dir", "ROOT/rounds"]].concat();
    let (code, _, ran) = case.run_beside(by.0, by.1, &options, "\"-c\"", &[]);
    let out = fs::read_to_string(ran.root.join("stdout")).unwrap();
    Ended { code, out, ran, by }
}

impl Ended<'_> {
    /// The image is published with `text`, and returns `value` like the sources.
    #[track_caller]
    fn writes(&self, text: &str, value: i32) -> [PathBuf; 2] {
        let patch = &self.ran.patch;
        assert_eq!(self.code, 0, "{}: {}", self.ran.at, self.out);
        assert!(patch.lines().any(|l| l.starts_with('+') && l.contains(text)), "{text}\n{patch}");
        moved(&self.ran, self.by.0, self.by.1, [value; 2])
    }

    /// The image is published, no line with a call of `swab` is changed in it, and it returns 0
    /// like the sources.
    #[track_caller]
    fn keeps_swab(&self) {
        let patch = &self.ran.patch;
        assert_eq!(self.code, 0, "{}: {}", self.ran.at, self.out);
        let changed = |l: &str| l.starts_with(['+', '-']) && l.contains("swab(");
        assert!(!patch.lines().any(changed), "{}: {patch}", self.ran.at);
        moved(&self.ran, self.by.0, self.by.1, [0; 2]);
    }

    /// Only the template differs, and verify marks its row and does not accept it.
    #[track_caller]
    fn marked(&self) {
        let (counters, findings) = last_judged(&self.ran, "/m.cpp");
        assert_eq!(counters.get("sets_only"), Some(&1), "{}: {counters:?}", self.ran.at);
        assert!(
            matches!(&findings[..], [(FindingKind::Changed, _)]),
            "{}: {findings:?}",
            self.ran.at
        );
    }

    /// The first image has the path. An instantiation has another row there, so none is marked.
    #[track_caller]
    fn unmarked(&self) {
        let (counters, findings) = judged(&self.ran, "/m.cpp");
        assert_eq!(counters.get("sets_only"), None, "{}: {counters:?}", self.ran.at);
        let derived = findings.iter().any(|(kind, _)| *kind == FindingKind::DerivedChanged);
        assert!(derived, "{}: {findings:?}", self.ran.at);
    }

    /// Nothing is published. What is listed.
    #[track_caller]
    fn refused(&self, value_before: i32) -> Value {
        assert_eq!((self.code, &*self.ran.patch), (1, ""), "{}: {}", self.ran.at, self.out);
        let src = self.ran.root.join("src");
        assert_eq!(value(self.by.0, self.by.1, &src, "-O0"), value_before, "{}", self.ran.at);
        json::parse(&fs::read(self.ran.root.join("rounds/conflicts.json")).unwrap()).unwrap()
    }

    /// The one item is at the call and has both forms, each with what refused it.
    #[track_caller]
    fn lists_both(&self, value_before: i32) {
        let list = self.refused(value_before);
        let [item] = items(&list) else { panic!("{}: {list:?}", self.ran.at) };
        assert_eq!((at(item).0, at(item).1), ("m.cpp", 4), "{}: {item:?}", self.ran.at);
        let tried = rows(item, "tried");
        assert!(tried.iter().all(|t| !strings(t, "refuted_by").is_empty()), "{item:?}");
        let tried: Vec<_> = tried.iter().map(|t| get_str(t, "spelling").unwrap()).collect();
        assert_eq!(tried, ["::legacy::conv", "conv"], "{}", self.ran.at);
    }

    /// Each item is an error of the last image in the line of the call, at the name or at the
    /// argument. It has both forms, each with what refused it.
    #[track_caller]
    fn lists_swab(&self, value_before: i32) {
        let list = self.refused(value_before);
        assert!(!items(&list).is_empty(), "{}: {list:?}", self.ran.at);
        for item in items(&list) {
            // The call is where the records find it, in an item of the digest (WP-1084).
            let of_records: Vec<_> = records(item).iter().map(at).collect();
            let own = [at(item)];
            let places = if of_records.is_empty() { &own[..] } else { &of_records };
            assert!(places.iter().all(|at| (at.0, at.1) == ("m.cpp", 4)), "{places:?}: {item:?}");
            let tried = rows(item, "tried");
            assert!(tried.iter().all(|t| !strings(t, "refuted_by").is_empty()), "{item:?}");
            let tried: Vec<_> = tried.iter().map(|t| get_str(t, "spelling").unwrap()).collect();
            assert_eq!(tried, ["swab", "::legacy::swab"], "{}", self.ran.at);
        }
    }

    /// The bare name is published, but before C++20 GCC takes no image with it: a bare name that
    /// finds no template is none (`[temp.names]`).
    #[track_caller]
    fn goes_back(&self, value: i32) {
        if self.by.0.name == "clang" || self.by.1 != "c++17" {
            self.writes(BARE, value);
            return;
        }
        let list = self.refused(value);
        let [item] = items(&list) else { panic!("{}: {list:?}", self.ran.at) };
        assert_eq!(what(item)[1], "compiled/image_rejected", "{}: {item:?}", self.ran.at);
    }
}

/// `each` for every compiler with every standard.
fn everywhere(each: impl Fn((&Compiler, &str))) {
    for compiler in compilers() {
        for standard in STANDARDS {
            each((&compiler, standard));
        }
    }
}

fn instantiated() -> String {
    plain("T ns = 5000;", "long use() { return Waiter<long>().f(); }", "legacy::proj::use()")
}

fn uninstantiated() -> String {
    plain("T ns = 5000;", NOT_USED, "legacy::proj::other() - 1")
}

/// §1: an instantiation calls what the definition found.
#[test]
fn wp973_the_callee_of_an_instantiated_template_gets_its_path() {
    everywhere(|by| {
        let ended = run("instantiated", LIB, &instantiated(), by, ONE_PASS);
        ended.marked();
        ended.writes(PATH, 5);
    });
}

/// §1 and §3: nothing instantiates the template, so no judgment could ask for the path later. GCC
/// refuses the bare name in the image where it stands. The digest settles the row, so it is not
/// listed as one that no reader compiles.
#[test]
fn wp973_the_callee_of_a_template_without_an_instance_gets_its_path() {
    everywhere(|by| {
        let ended = run("uninstantiated", LIB, &uninstantiated(), by, ONE_PASS);
        ended.marked();
        ended.writes(PATH, 0);
        assert_eq!(get_u64(&ended.ran.summary, "decided_by_digest"), Some(1), "{}", ended.out);
        assert!(!ended.out.contains("compiled_by_no_reader"), "{}", ended.out);
    });
}

/// §1: nothing instantiates the member, so with C++20's rule its bare name would compile in the
/// image, and the first instantiation after the move would not. The published file has the path,
/// and compiles with one.
#[test]
fn wp973_the_published_template_takes_a_later_instantiation() {
    let lib = "namespace legacy { struct Nano {}; struct Micro {};\n\
               template <class A, class B> long conv(long v) { return v / 1000; } }\n";
    let body = "namespace legacy { namespace proj {\n\
                template <class T> struct Waiter { T ns = 5000; long f(); };\n\
                template <class T> long Waiter<T>::f() { return conv<Nano, Micro>(ns); }\n\
                long other() { return 1; }\n} }\n\
                int main() { return (int)legacy::proj::other() - 1; }\n";
    everywhere(|by| {
        let ended = run("later", lib, body, by, ONE_PASS);
        ended.marked();
        let [_, image] = ended.writes(PATH, 0);
        let file = image.join("m.cpp");
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains(PATH) && !text.contains(BARE), "{text}");
        let later = format!("{text}template long acme::proj::Waiter<long>::f();\n");
        let compiles = |text: &str| {
            fs::write(&file, text).unwrap();
            let mut build = (by.0.build)();
            build.arg(format!("-std={}", by.1)).args(["-w", "-I"]).arg(&image).arg(&file);
            build.arg("-o").arg(image.join("later")).output().unwrap().status.success()
        };
        assert!(compiles(&later), "{}: {later}", ended.ran.at);
        assert!(!compiles(&later.replace(PATH, BARE)), "{}: {later}", ended.ran.at);
    });
}

/// §1: the path is the one that the callee has where no argument is dependent. That one is
/// written as before, with the same patch.
#[test]
fn wp973_a_callee_without_a_dependent_argument_is_written_as_before() {
    let body = plain("long ns = 5000;", NOT_USED, "legacy::proj::other() - 1");
    let patch = "--- m.cpp\n+++ m.cpp\n@@ -1,7 +1,7 @@\n #include \"dep/lib.h\"\n\
                 -namespace legacy { namespace proj {\n+namespace acme { namespace proj {\n \
                 template <class T> struct Waiter { long ns = 5000; long f(); };\n\
                 -template <class T> long Waiter<T>::f() { return conv<Nano, Micro>(ns); }\n\
                 +template <class T> long Waiter<T>::f() \
                 { return ::legacy::conv<::legacy::Nano, ::legacy::Micro>(ns); }\n \
                 long other() { return 1; }\n } }\n\
                 -int main() { return (int)(legacy::proj::other() - 1); }\n\
                 +int main() { return (int)(acme::proj::other() - 1); }\n";
    for compiler in compilers() {
        let ended = run("not-dependent", LIB, &body, (&compiler, "c++17"), ONE_PASS);
        assert!(judged(&ended.ran, "/m.cpp").1.is_empty(), "{}", ended.ran.at);
        ended.writes(PATH, 0);
        assert_eq!(ended.ran.patch, patch);
    }
}

/// §1: a template that stays in `legacy` keeps the bare name of a callee that moves, in its
/// signature, its constraint and the types of its body. The patches are those that were
/// published before a callee had a path.
#[test]
fn wp973_a_callee_in_the_signature_of_a_template_that_stays_is_published() {
    let lib = "#pragma once\nnamespace legacy { struct Nano {}; }\n";
    let used = "(int)legacy::stays(legacy::Tag{})";
    let cases = [
        ("result", "template <class T> decltype(conv<int>(T{})) stays(T) { return 1; }", "3", 3),
        (
            "parameter",
            "template <class T> long stays(char (&)[sizeof(conv<int>(T{}))]) { return 1; }",
            "3",
            3,
        ),
        (
            "requires",
            "template <class T> requires (sizeof(conv<int>(T{})) > 0) long stays(T) { return 1; }",
            "3",
            3,
        ),
        (
            "member",
            "template <class T> struct stays { decltype(conv<int>(T{})) f(); };\n\
             template <class T> decltype(conv<int>(T{})) stays<T>::f() { return 5; }",
            "(int)legacy::stays<legacy::Tag>{}.f()",
            5,
        ),
        (
            "local",
            "template <class T> long stays(T t) { decltype(conv<int>(t)) r = 1; return r; }",
            "3",
            3,
        ),
        (
            "argument",
            "template <class T> decltype(conv<int>(T{})) stays(T t) { return conv<int>(t); }",
            used,
            5,
        ),
    ];
    let compiler = clang();
    let options = [ONE_PASS, &["--rounds-dir", "ROOT/rounds"]].concat();
    for (tag, stays, returned, result) in cases {
        let main = format!(
            "#include \"dep/lib.h\"\nnamespace legacy {{\n\
             struct Tag {{ constexpr operator long() const {{ return 5; }} }};\n\
             template <class A> constexpr long conv(long v) {{ return v; }}\n\
             {stays}\n}}\nint main() {{ return {returned}; }}\n"
        );
        let files = [("dep/lib.h", lib), ("m.cpp", &*main)];
        let policy = "stay legacy::stays\n";
        let case = Case::with_policy(&format!("wp973-stays-{tag}"), policy, &files);
        let (code, out, ran) = case.run_beside(&compiler, "gnu++23", &options, "\"-c\"", &[]);
        assert_eq!(code, 0, "{}: {out}", ran.at);
        let old = stays.replace('\n', "\n-");
        let new = stays.replace('\n', "\n+");
        let call = format!("int main() {{ return {returned}; }}\n");
        let call = match call.replace("legacy::Tag", "acme::Tag") {
            new if new == call => format!(" {call}"),
            new => format!("-{call}+{new}"),
        };
        let count = 6 + stays.lines().count();
        let patch = format!(
            "--- m.cpp\n+++ m.cpp\n@@ -1,{count} +1,{count} @@\n #include \"dep/lib.h\"\n\
             -namespace legacy {{\n+namespace acme {{\n \
             struct Tag {{ constexpr operator long() const {{ return 5; }} }};\n \
             template <class A> constexpr long conv(long v) {{ return v; }}\n\
             -{old}\n+}} namespace legacy {{ {new} }} namespace acme {{\n }}\n{call}"
        );
        assert_eq!(ran.patch, patch, "{}", ran.at);
        moved(&ran, &compiler, "gnu++23", [result; 2]);
    }
}

/// §1: the argument of a call that is not dependent finds the function in the image too, so its
/// name is written as before.
#[test]
fn wp973_a_callee_that_only_a_known_argument_finds_keeps_its_name() {
    let lib = "namespace legacy {\nstruct Nano {};\n\
               template <class A, class T> long pick(const T &t) { return t.v; }\n}\n";
    let body = "namespace legacy {\ntemplate <class X> struct Box { long v = 3; };\n\
                namespace proj {\ntemplate <class A> long pick(char *) { return 0; }\n\
                inline long use() { return pick<int>(Box<Nano>{}); }\n} }\n\
                int main() { return (int)legacy::proj::use(); }\n";
    let compiler = clang();
    for options in [ONE_PASS, COMPILED] {
        let ended = run("known-argument", lib, body, (&compiler, "gnu++23"), options);
        ended.writes("{ return pick<int>(Box<::legacy::Nano>{}); }", 3);
    }
}

/// §1: one file is read as code and in a macro argument, and the call is dependent in both. The
/// path is written once and serves both readings.
#[test]
fn wp973_a_callee_that_a_macro_argument_also_reads_gets_its_path() {
    let main = "#include \"dep/lib.h\"\nnamespace legacy { namespace proj {\n\
                inline long NAME(long v) { return v; }\n\
                template <class T> long code(T v) { return\n#include \"names.def\"\n; }\n\
                #define NAME(...) template <class T> long argument(T v) { return __VA_ARGS__; }\n\
                #include \"names.def\"\n\
                long use() { return code(5000L) + argument(2000L); }\n} }\n\
                int main() { return (int)legacy::proj::use(); }\n";
    let lib = format!("#pragma once\n{LIB}");
    let files =
        [("dep/lib.h", &*lib), ("names.def", "NAME(conv<Nano, Micro>(v))\n"), ("m.cpp", main)];
    let options = [ONE_PASS, &["--rounds-dir", "ROOT/rounds"]].concat();
    for compiler in compilers() {
        let case = Case::new("wp973-two-readings", &files);
        let (code, _, ran) = case.run_beside(&compiler, "gnu++23", &options, "\"-c\"", &[]);
        assert_eq!(code, 0, "{}", ran.at);
        let path = "+NAME(::legacy::conv<::legacy::Nano, ::legacy::Micro>(v))\n";
        assert!(ran.patch.contains(path), "{}", ran.patch);
        moved(&ran, &compiler, "gnu++23", [7; 2]);
    }
}

/// §2: one instantiation needs the path and the other the bare name, so neither form is right.
/// The item is at the call and has both.
#[test]
fn wp973_a_callee_that_needs_two_forms_is_listed_with_both() {
    let two = "long use() { return Waiter<long>{5000}.f() + Waiter<other::Tag>{}.f(); }";
    let body = plain("T ns;", two, "legacy::proj::use()");
    everywhere(|by| {
        run("two-forms", &with_other(""), &body, by, ONE_PASS).lists_both(12);
        let ended = run("two-forms-that-compile", &with_other(CONVERTS), &body, by, ONE_PASS);
        ended.unmarked();
        ended.lists_both(12);
    });
}

/// §2: the path would compile and call another function, which returns another value. The judge
/// refuses it, and the bare name is next.
#[test]
fn wp973_a_callee_that_the_argument_finds_goes_back_to_its_name() {
    // digest accepts: see WP-1020.
    let _judge = by_compiler();
    let body =
        plain("T ns;", "long use() { return Waiter<other::Tag>{}.f(); }", "legacy::proj::use()");
    everywhere(|by| {
        let ended = run("by-argument", &with_other(CONVERTS), &body, by, ONE_PASS);
        ended.unmarked();
        ended.goes_back(7);
    });
}

/// §3: the instantiation that takes the function of its argument's class is needed only where no
/// code shows it. With the path the image compiles to the same code, so the records alone refuse
/// it. The compiler and the front end's digest are not asked about the row.
#[test]
fn wp973_an_instance_that_no_code_shows_is_refused_by_its_records() {
    let of = |rest: &str| program("T ns;", rest, "legacy::proj::use()");
    let lambda = "long use() { auto g = [](auto x) { return conv<Nano, Micro>(x); };";
    let tag = "Waiter<other::Tag>{}.f()";
    let cases = [
        ("sizeof", of(&format!("long use() {{ return sizeof({tag}); }}")), 8),
        ("decltype", of(&format!("decltype({tag}) use() {{ return 3; }}")), 3),
        ("assert", of(&format!("static_assert({tag} > 0);\nlong use() {{ return 3; }}")), 3),
        ("lambda", whole(&format!("{lambda} return sizeof(g(other::Tag{{}})); }}")), 8),
        (
            "variable",
            whole(
                "template <class T> constexpr long V = conv<Nano, Micro>(T{});\n\
                 static_assert(V<other::Tag> > 0);\nlong use() { return 3; }",
            ),
            3,
        ),
        (
            "member",
            whole(
                "template <class T> struct S { static constexpr long v = conv<Nano, Micro>(T{}); };\n\
                 static_assert(S<other::Tag>::v > 0);\nlong use() { return 3; }",
            ),
            3,
        ),
        (
            "branch",
            whole(
                "template <class T> constexpr auto h(T t) {\n\
                 if constexpr (conv<Nano, Micro>(T{}) > 0) return 1L; else return 2L; }\n\
                 long use() { return sizeof(h(other::Tag{})); }",
            ),
            8,
        ),
    ];
    let requires = whole(
        "template <class T> constexpr auto h(T t) { return requires { conv<Nano, Micro>(t); }; }\n\
         long use() { return sizeof(h(other::Tag{})); }",
    );
    for compiler in [clang(), compilers().remove(0)] {
        let by = (&compiler, "gnu++23");
        for options in [ONE_PASS, FIRST] {
            let check = |tag: &str, lib: &str, body: &str, value: i32| {
                let ended = run(tag, lib, body, by, options);
                ended.unmarked();
                ended.writes("conv<::legacy::Nano, ::legacy::Micro>(", value);
                assert!(!ended.ran.patch.contains("::legacy::conv"), "{}", ended.ran.patch);
            };
            for (tag, body, value) in &cases {
                check(tag, &with_other(CONVERTS), body, *value);
            }
            // The path finds nothing for the class, so the requirement has another answer.
            check("requires", &with_other(""), &requires, 1);
        }
    }
}

/// §3: the size of a variable whose type is written needs no initializer, so nothing instantiates
/// the call, and the path is right.
#[test]
fn wp973_a_variable_whose_initializer_nothing_needs_has_no_instance() {
    let body = whole(
        "template <class T> constexpr long V = conv<Nano, Micro>(T{});\n\
         long use() { return sizeof(V<other::Tag>); }",
    );
    for compiler in compilers() {
        let by = (&compiler, "gnu++23");
        let ended = run("variable-size", &with_other(CONVERTS), &body, by, ONE_PASS);
        ended.marked();
        ended.writes("::legacy::conv<::legacy::Nano, ::legacy::Micro>(T{})", 8);
    }
}

/// §3: the comparison of the compiled code decides the row under the conditions of WP-799 only.
/// Where they do not hold the path is refused, and the bare name is tried next.
#[test]
fn wp973_without_the_conditions_of_the_comparison_the_path_is_refused() {
    let held: &[&str] = &["--judged-control", "--hold-unseen-rows"];
    everywhere(|by| {
        run("held", LIB, &instantiated(), by, held).lists_both(5);
    });
}

/// §3: the front end's digest decides the marked row like that of any other lookup.
#[test]
fn wp973_the_digest_of_the_outcome_decides_the_row() {
    for compiler in [clang(), compilers().remove(0)] {
        let by = (&compiler, "c++17");
        for mode in ["first", "only"] {
            let digest = ["--judged-control", "--outcome-digest", mode];
            for (tag, body, value) in
                [("digest", instantiated(), 5), ("digest-none", uninstantiated(), 0)]
            {
                let ended = run(tag, LIB, &body, by, &digest);
                ended.marked();
                ended.writes(PATH, value);
                assert_eq!(get_u64(&ended.ran.summary, "decided_by_digest"), Some(1));
            }
            let held = ["--judged-control", "--outcome-digest", mode, "--hold-unseen-rows"];
            run("digest-held", LIB, &instantiated(), by, &held).lists_both(5);
        }
    }
}

/// §4: a call in the signature of a template, or in the arguments of a specialization, is a part
/// of its key. With the path each image has a declaration that the other has not, and no place in
/// it differs. The name is next there too.
#[test]
fn wp973_a_callee_in_a_signature_keeps_its_name() {
    let cases = [
        (
            "result",
            "template <class T> auto g(T t) -> decltype(conv<Nano, Micro>(t)) { return 1; }\n\
             long use() { return 3; }",
            3,
        ),
        (
            "overload",
            "template <class T> auto g(T t, int) -> decltype(conv<Nano, Micro>(t)) { return 1; }\n\
             template <class T> long g(T, long) { return 2; }\n\
             long use() { return g(other::Tag{}, 0); }",
            1,
        ),
        (
            "requires",
            "template <class T> requires (conv<Nano, Micro>(T{}) > 0) long g(T) { return 1; }\n\
             long use() { return g(other::Tag{}); }",
            1,
        ),
        (
            "partial",
            "template <class T, class = void> struct D { static constexpr int v = 1; };\n\
             template <class T> struct D<T, decltype((void)conv<Nano, Micro>(T{}))>\n\
             { static constexpr int v = 2; };\nlong use() { return D<other::Tag>::v; }",
            2,
        ),
    ];
    for compiler in [clang(), compilers().remove(0)] {
        for (tag, text, value) in cases {
            let by = (&compiler, "gnu++23");
            let tag = format!("signature-{tag}");
            let ended = run(&tag, &with_other(CONVERTS), &whole(text), by, ONE_PASS);
            ended.writes("conv<::legacy::Nano, ::legacy::Micro>(", value);
            assert!(!ended.ran.patch.contains("::legacy::conv"), "{}", ended.ran.patch);
        }
    }
}

/// §4: the declarations of one entity agree in the callee of its signature. So the one in the
/// class and the one behind it go back to the name together, and so do two declarations of a
/// function, a friend's among them.
#[test]
fn wp973_an_out_of_line_member_with_a_callee_in_its_signature_is_published() {
    const E: &str = "conv<Nano, Micro>(T{})";
    let cases = [
        (
            "result",
            "template <class T> struct S { decltype(E) f(); };\n\
             template <class T> decltype(E) S<T>::f() { return 1; }",
        ),
        (
            "trailing",
            "template <class T> struct S { auto f() -> decltype(E); };\n\
             template <class T> auto S<T>::f() -> decltype(E) { return 1; }",
        ),
        (
            "parameter",
            "template <class T> struct S { long f(char (&)[sizeof(E)]); };\n\
             template <class T> long S<T>::f(char (&)[sizeof(E)]) { return 1; }",
        ),
        (
            "member",
            "template <class T> struct S { static const decltype(E) m; };\n\
             template <class T> const decltype(E) S<T>::m = 1;",
        ),
        (
            "partial",
            "template <class T, class = void> struct D { long f(); };\n\
             template <class T> struct D<T, decltype((void)E)> { long f(); };\n\
             template <class T> long D<T, decltype((void)E)>::f() { return 1; }",
        ),
        (
            "requires",
            "template <class T> requires (sizeof(E) > 0) struct S { long f(); };\n\
             template <class T> requires (sizeof(E) > 0) long S<T>::f() { return 1; }",
        ),
        (
            "function",
            "template <class T> decltype(E) g(T);\n\
             template <class T> decltype(E) g(T) { return 1; }",
        ),
        (
            "friend",
            "template <class T> decltype(E) g(T);\n\
             struct F { template <class T> friend decltype(E) g(T); };\n\
             template <class T> decltype(E) g(T) { return 1; }",
        ),
        (
            "specialization",
            "template <class T> struct S { template <class U> long f(U); };\n\
             template <> struct S<int> { template <class T> decltype(E) f(T); };\n\
             template <class T> decltype(E) S<int>::f(T) { return 1; }",
        ),
    ];
    // Behind the namespace, where the record of the file has no place for the declaration.
    let behind = "namespace legacy { namespace proj {\n\
                  template <class T> struct S { auto f() -> decltype(conv<Nano, Micro>(T{})); };\n\
                  long use() { return 3; }\n} }\n\
                  template <class T> auto legacy::proj::S<T>::f() \
                  -> decltype(conv<Nano, Micro>(T{})) { return 1; }\n\
                  int main() { return (int)legacy::proj::use(); }\n";
    let compiler = clang();
    let check = |tag: &str, body: &str, standard: &str, options: &[&str]| {
        let ended = run(&format!("redeclared-{tag}"), LIB, body, (&compiler, standard), options);
        assert_eq!(ended.code, 0, "{}: {}", ended.ran.at, ended.out);
        // The digest of the first image of the friend is equal, which settles the name of the
        // function (WP-1128). So the callee keeps its path, in each of the three.
        let paths = ended.ran.patch.matches("::legacy::conv").count();
        let first = tag == "friend" && options == ONE_PASS;
        assert_eq!(paths, if first { 3 } else { 0 }, "{}", ended.ran.patch);
        ended.writes("conv<::legacy::Nano, ::legacy::Micro>(T{})", 3);
    };
    for (tag, text) in cases {
        let text = format!("{}\nlong use() {{ return 3; }}", text.replace('E', E));
        for options in [ONE_PASS, COMPILED] {
            check(tag, &whole(&text), "gnu++23", options);
        }
        if tag == "result" || tag == "trailing" {
            check(tag, &whole(&text), "c++17", ONE_PASS);
        }
    }
    check("behind", behind, "gnu++23", ONE_PASS);
}

/// §5: a row without a place says only which declaration it is in. So the callee in the body goes
/// back to its name with the one in the signature, although it could keep its path.
#[test]
fn limit_wp973_a_callee_in_the_signature_takes_the_path_of_the_body_with_it() {
    let body = whole(
        "template <class T> auto g(T t) -> decltype(conv<Nano, Micro>(t))\n\
         { return conv<Nano, Micro>(t); }\nlong use() { return 3; }",
    );
    let compiler = clang();
    let ended = run("signature-and-body", LIB, &body, (&compiler, "gnu++23"), ONE_PASS);
    ended.writes(" return conv<::legacy::Nano, ::legacy::Micro>(t);", 3);
    assert!(!ended.ran.patch.contains("::legacy::conv"), "{}", ended.ran.patch);
}

/// §1: what the definition found is in two namespaces, or on both sides of the move. No one
/// path has all of it, so none is tried.
#[test]
fn wp973_a_set_in_two_namespaces_or_on_two_sides_has_no_path() {
    let more = "template <class A, class B> long conv(const char *) { return 3; }";
    let two =
        format!("{LIB}namespace legacy {{ namespace two {{ {more} }} using namespace two; }}\n");
    let sides = format!("namespace legacy {{ {more} }}\n{}", instantiated());
    everywhere(|by| {
        for (tag, lib, body) in [("namespaces", &*two, &instantiated()), ("sides", LIB, &sides)] {
            let ended = run(&format!("two-{tag}"), lib, body, by, ONE_PASS);
            let list = ended.refused(5);
            let [item] = items(&list) else { panic!("{}: {list:?}", ended.ran.at) };
            let tried = rows(item, "tried").iter().map(|t| get_str(t, "spelling").unwrap());
            assert!(!tried.collect::<String>().contains("legacy"), "{item:?}");
        }
    });
}

/// §5: a callee in a type of the body is part of a type. The path makes another type, and the
/// bare name does not compile where an instantiation needs the path, as without this rule.
#[test]
fn limit_wp973_a_callee_in_a_local_type_is_listed() {
    let body = whole(
        "template <class T> long g(T t) { decltype(conv<Nano, Micro>(t)) r = 1; return r; }\n\
         long use() { return g(5000L) + 2; }",
    );
    let compiler = clang();
    let ended = run("local-type", LIB, &body, (&compiler, "gnu++23"), ONE_PASS);
    let list = ended.refused(3);
    let [item] = items(&list) else { panic!("{}: {list:?}", ended.ran.at) };
    let tried = rows(item, "tried");
    assert!(tried.iter().all(|t| !strings(t, "refuted_by").is_empty()), "{item:?}");
    let tried: Vec<_> = tried.iter().map(|t| get_str(t, "spelling").unwrap()).collect();
    assert_eq!(tried, ["::legacy::conv", "conv"], "{}", ended.ran.at);
}

/// §5: a template that stays keeps the bare name of a callee that moves, and an instantiation
/// that needs the path does not compile with it.
#[test]
fn limit_wp973_a_callee_that_needs_its_path_in_text_that_stays_is_listed() {
    let main = "#include \"dep/lib.h\"\nnamespace legacy {\n\
                template <class A> constexpr long conv(long v) { return v; }\n\
                template <class T> long stays(T t) { return conv<int>(t); }\n}\n\
                int main() { return (int)legacy::stays(3L); }\n";
    let files =
        [("dep/lib.h", "#pragma once\nnamespace legacy { struct Nano {}; }\n"), ("m.cpp", main)];
    let case = Case::with_policy("wp973-stays-needs-path", "stay legacy::stays\n", &files);
    let options = [ONE_PASS, &["--rounds-dir", "ROOT/rounds"]].concat();
    let (code, out, ran) = case.run_beside(&clang(), "gnu++23", &options, "\"-c\"", &[]);
    assert_eq!((code, &*ran.patch), (1, ""), "{}: {out}", ran.at);
    let list = json::parse(&fs::read(ran.root.join("rounds/conflicts.json")).unwrap()).unwrap();
    let [item] = items(&list) else { panic!("{}: {list:?}", ran.at) };
    assert_eq!((at(item).0, at(item).1), ("m.cpp", 4), "{}: {item:?}", ran.at);
    assert_eq!(what(item)[1], "sema_undeclared_var_use", "{}: {item:?}", ran.at);
}

/// One plain function, overloads, and a template: what the definition of `rank` can find.
const SWABS: [(&str, &str); 3] = [
    ("one", "namespace legacy {\ninline int swab(int v) { return v; }\n}\n"),
    (
        "overloads",
        "namespace legacy {\ninline int swab(int v) { return v; }\n\
         inline long swab(long v) { return v; }\n}\n",
    ),
    ("template", "namespace legacy {\ntemplate <class U> U swab(U v) { return v; }\n}\n"),
];
const OWN: &str = "struct Own { int n; };";
const OWN_SWAB: &str = "inline Own swab(Own o) { return Own{o.n + 1}; }";
const RANK: &str = "template <class T> T rank(T v) { return swab(v); }";
const OF_OWN: &str = "rank(legacy::proj::Own{1}).n";

/// `m.cpp` after its include: `text` in the namespace that moves, from line 3 on.
fn ranks(text: &str, value: &str) -> String {
    format!(
        "namespace legacy {{ namespace proj {{\n{text}\n}} }}\nint main() {{ return {value}; }}\n"
    )
}

/// WP-1038: the plain callee of a dependent call gets the path of what its definition found
/// where an instantiation selected it. The argument can be a member.
#[test]
fn wp1038_a_plain_callee_gets_its_path() {
    let member = "template <class T> struct W { T spun = 5; T f(); };\n\
                  template <class T> T W<T>::f() { return swab(spun); }";
    let cases = [
        ("used", ranks(RANK, "legacy::proj::rank(1) - 1"), "return ::legacy::swab(v);"),
        ("member", ranks(member, "legacy::proj::W<int>().f() - 5"), "return ::legacy::swab(spun);"),
    ];
    everywhere(|by| {
        for (set, lib) in SWABS {
            for (tag, body, path) in &cases {
                let ended = run(&format!("plain-{tag}-{set}"), lib, body, by, ONE_PASS);
                ended.marked();
                ended.writes(path, 0);
            }
        }
    });
}

/// WP-1038: every instantiation selected a function that only its argument found, so the first
/// form is the bare name, and it is published. The template can stand before that function.
#[test]
fn wp1038_a_plain_callee_that_only_the_argument_finds_keeps_its_name() {
    let value = format!("legacy::proj::{OF_OWN} - 2");
    let last = ranks(&format!("{OWN}\n{RANK}\n{OWN_SWAB}"), &value);
    let first =
        ranks(&format!("{OWN}\n{OWN_SWAB}\nnamespace in {{\n{RANK}\n}} using in::rank;"), &value);
    everywhere(|by| {
        for (set, lib) in SWABS {
            for (tag, body) in [("last", &last), ("first", &first)] {
                let ended = run(&format!("plain-own-{tag}-{set}"), lib, body, by, ONE_PASS);
                assert_eq!(ended.code, 0, "{}: {}", ended.ran.at, ended.out);
                // The digest asked for no other form of the call.
                assert!(judged(&ended.ran, "/m.cpp").1.is_empty(), "{}", ended.ran.at);
                assert!(!ended.ran.patch.contains("::swab"), "{}", ended.ran.patch);
                moved(&ended.ran, by.0, by.1, [0; 2]);
            }
        }
    });
}

/// A class of `legacy`, so that the arguments of each call find what the definition finds. The
/// function is one or has an overload, and is no template.
const TAGS: [(&str, &str); 2] = [
    (
        "one",
        "namespace legacy {\nstruct Tag { int n; };\ninline int swab(Tag t) { return t.n; }\n}\n",
    ),
    (
        "overloads",
        "namespace legacy {\nstruct Tag { int n; };\ninline int swab(Tag t) { return t.n; }\n\
         inline int swab(int v) { return v; }\n}\n",
    ),
];

const TYPED: &str = "template <class T> int rank(T v) { int a = swab(v); \
                     using R = decltype(swab(v)); R r = swab(v); return a + r; }";
const REQUIRED: &str = "template <class T> int rank(T v) { int a = swab(v); \
                        if constexpr (requires { swab(v); }) a += swab(v); return a; }";
const SUM: &str = "template <class T> int rank(T v) { return swab(v) + swab(v); }";
const OF_TAG: &str = "legacy::proj::rank(legacy::Tag{3})";

/// WP-1038: both lookups found what each instantiation selected, so the bare name keeps it, and
/// it is the first form and the published one. The calls in a type and in a requirement are in
/// one unit with the others, and an image with two forms of them would not compare equal.
#[test]
fn wp1038_a_plain_callee_that_the_arguments_find_too_keeps_its_name() {
    let value = format!("{OF_TAG} - 6");
    for compiler in compilers() {
        for (set, lib) in TAGS {
            for (tag, text) in [("typed", TYPED), ("required", REQUIRED)] {
                for options in [ONE_PASS, COMPILED] {
                    let by = (&compiler, "gnu++23");
                    let tag = format!("plain-both-{tag}-{set}-{}", options.len());
                    let ended = run(&tag, lib, &ranks(text, &value), by, options);
                    ended.keeps_swab();
                }
            }
        }
    }
}

/// WP-1038: the callee stands in an assertion of a class template, whose key and whose place in
/// the class change with the form.
#[test]
fn wp1038_a_plain_callee_in_an_assertion_of_a_class_gets_its_path() {
    let text = "template <class T> struct W { static_assert(swab(T{}) == 0); int n = 0; };";
    for compiler in compilers() {
        for (set, lib) in SWABS {
            let lib = lib.replace("inline", "constexpr").replace("> U", "> constexpr U");
            let by = (&compiler, "gnu++23");
            let tag = format!("plain-assertion-{set}");
            let ended = run(&tag, &lib, &ranks(text, "legacy::proj::W<int>{}.n"), by, ONE_PASS);
            ended.writes("static_assert(::legacy::swab(T{}) == 0);", 0);
        }
    }
}

/// WP-1038: both lookups find the function, but the new namespace has a function that the bare
/// name would find too. The judged image refuses the name, and its path is the next form.
#[test]
fn wp1038_a_name_that_the_image_refuses_gets_its_path() {
    let value = "legacy::proj::rank(legacy::Tag{3}) - 3";
    let text = "template <class T> int rank(T v) { return swab(v); }";
    for compiler in compilers() {
        for (set, lib) in TAGS {
            let lib = format!(
                "{lib}namespace acme {{ inline int swab(legacy::Tag t) {{ return t.n + 1; }} }}\n"
            );
            let by = (&compiler, "gnu++23");
            let tag = format!("plain-rival-{set}");
            let ended = run(&tag, &lib, &ranks(text, value), by, ONE_PASS);
            ended.writes("return ::legacy::swab(v);", 0);
        }
    }
}

/// WP-1038: one instantiation selected what the definition found and the other what its argument
/// found. No form is right for both, and the item at the call has both. The path of one plain
/// function is refused at the argument, or by what the other instantiation then calls.
#[test]
fn wp1038_a_plain_callee_that_needs_two_forms_is_listed_with_both() {
    let value = format!("legacy::proj::rank(1) + legacy::proj::{OF_OWN} - 3");
    let late = ranks(&format!("{OWN}\n{RANK}\n{OWN_SWAB}"), &value);
    let converts = ranks(
        "struct Own { int n; operator int() const { return 100; } };\n\
         template <class T> int rank(T v) { return swab(v); }\n\
         inline int swab(Own o) { return o.n + 1; }",
        "legacy::proj::rank(1) + legacy::proj::rank(legacy::proj::Own{1}) - 3",
    );
    everywhere(|by| {
        for (set, lib) in SWABS {
            for (tag, body) in [("late", &late), ("converts", &converts)] {
                let ended = run(&format!("plain-two-{tag}-{set}"), lib, body, by, ONE_PASS);
                ended.lists_swab(0);
            }
        }
    });
}

/// WP-1038: a name in the argument or in the body of a macro is not plain text of the file, so
/// it has no path. The item has no form, as before.
#[test]
fn wp1038_a_plain_callee_in_a_macro_has_no_path() {
    let compiler = clang();
    for (tag, name, call) in [
        ("argument", "#define SAME(x) x", "SAME(swab(v))"),
        ("body", "#define SWAB(x) swab(x)", "SWAB(v)"),
    ] {
        let rank = RANK.replace("swab(v)", call);
        let body = ranks(&format!("{name}\n{rank}"), "legacy::proj::rank(1) - 1");
        let by = (&compiler, "gnu++23");
        let ended = run(&format!("plain-macro-{tag}"), SWABS[0].1, &body, by, ONE_PASS);
        let list = ended.refused(0);
        let [item] = items(&list) else { panic!("{}: {list:?}", ended.ran.at) };
        assert!(rows(item, "tried").is_empty(), "{}: {item:?}", ended.ran.at);
    }
}

/// WP-1038: an error at the argument of a nested call is put on the inner callee. The outer
/// one is right with its path, and so is a call beside them.
#[test]
fn wp1038_an_error_at_an_argument_leads_to_the_inner_callee() {
    let lib = "namespace legacy {\ninline int swab(int v) { return v; }\n\
               template <class U> int outer(U) { return 1; }\n}\n";
    let body = ranks(
        &format!(
            "{OWN}\ntemplate <class T> int rank(T v) {{ return outer(swab(v)); }}\n{OWN_SWAB}"
        ),
        "legacy::proj::rank(1) + legacy::proj::rank(legacy::proj::Own{1}) - 2",
    );
    let compiler = clang();
    let ended = run("plain-nested", lib, &body, (&compiler, "gnu++23"), ONE_PASS);
    ended.lists_swab(0);
}

/// `text` in the namespace that moves, in the header `r.h`. Each of `readers` is a file with what
/// stands behind the include of it.
fn run_header<'a>(
    tag: &str,
    lib: &str,
    text: &str,
    readers: &[(&'static str, &str)],
    by: (&'a Compiler, &'a str),
) -> Ended<'a> {
    let lib = format!("#pragma once\n{lib}");
    let header = format!(
        "#pragma once\n#include \"dep/lib.h\"\nnamespace legacy {{ namespace proj {{\n{text}\n}} }}\n"
    );
    let readers = readers.iter().map(|(file, text)| (*file, format!("#include \"r.h\"\n{text}\n")));
    let readers: Vec<_> = readers.collect();
    let mut files = vec![("dep/lib.h", lib.as_str()), ("r.h", &header)];
    files.extend(readers.iter().map(|(file, text)| (*file, text.as_str())));
    run_files(&format!("wp1038-{tag}"), &files, by, ONE_PASS)
}

const NO_INSTANCE: &str = "int other() { return 0; }";

/// WP-1038 §1: a reader that includes the template and instantiates nothing says nothing about
/// the first form. The instances of the other reader keep the name, so all calls keep it.
#[test]
fn wp1038_a_reader_without_an_instance_does_not_ask_for_the_path() {
    let friend = "struct Own { int n; operator int() const { return n; }\n\
                  friend long long swab(Own o) { return o.n; } };\n\
                  template <class T> int rank(T v) { return (int)sizeof(swab(v)) + swab(v); }";
    let of_own = "legacy::proj::rank(legacy::proj::Own{1}) - 9";
    let of_tag = format!("{OF_TAG} - 6");
    for compiler in compilers() {
        for (tag, lib, text, value) in [
            ("typed", TAGS[0].1, TYPED, &*of_tag),
            ("required", TAGS[0].1, REQUIRED, &of_tag),
            ("sum", TAGS[0].1, SUM, &of_tag),
            ("friend", SWABS[0].1, friend, of_own),
        ] {
            let main = format!("int main() {{ return {value}; }}");
            let readers = [("a.cpp", NO_INSTANCE), ("m.cpp", &main)];
            let tag = format!("silent-{tag}");
            run_header(&tag, lib, text, &readers, (&compiler, "gnu++23")).keeps_swab();
        }
    }
}

/// WP-1038 §1: of three readers one needs the path, one can keep the name, and one has no
/// instance. The path is right for all, and each call of the template has it.
#[test]
fn wp1038_one_reader_that_needs_the_path_gets_it_for_all() {
    let user = format!("int other() {{ return {OF_TAG} - 6; }}");
    let main = "int other();\nint main() { return other() + legacy::proj::rank(2) - 4; }";
    let readers = [("a.cpp", &*user), ("c.cpp", "int third() { return 0; }"), ("m.cpp", main)];
    for compiler in compilers() {
        let by = (&compiler, "gnu++23");
        let ended = run_header("three-readers", TAGS[1].1, SUM, &readers, by);
        ended.writes("return ::legacy::swab(v) + ::legacy::swab(v);", 0);
    }
}

/// WP-1038 §1: the definition alone found the function, and the name finds it after the move as
/// well, by a directive or a declaration that is no part of the moved code. So the name stays,
/// also where the declarations of a member are in two files and one of them has no instance.
#[test]
fn wp1038_a_name_that_is_found_after_the_move_too_stays() {
    let of_int = "int main() { return legacy::proj::rank(3) - 6; }";
    let member = "template <class T> struct S { int f(T v) noexcept(noexcept(swab(v))); };";
    let behind = "namespace legacy::proj {\ntemplate <class T> int S<T>::f(T v) \
                  noexcept(noexcept(swab(v))) { return swab(v); }\n}";
    let asks = "int main() { return noexcept(legacy::proj::S<int>{}.f(3)) ? 1 : 0; }";
    for compiler in compilers() {
        for (tag, more) in [
            ("directive", "using namespace legacy;"),
            ("declaration", "using legacy::swab;"),
            ("in-acme", "namespace acme { using legacy::swab; }"),
        ] {
            let lib = format!("{}\n{more}\n", SWABS[0].1);
            for (what, text, readers) in [
                ("sum", SUM, &[("a.cpp", NO_INSTANCE), ("m.cpp", of_int)][..]),
                ("split", member, &[("a.cpp", behind), ("m.cpp", asks)]),
            ] {
                let tag = format!("found-{tag}-{what}");
                run_header(&tag, &lib, text, readers, (&compiler, "gnu++23")).keeps_swab();
            }
        }
    }
}

/// A member with the callee in its exception specification, in the class and again behind it.
const NOEXCEPT: &str = "template <class T> struct S { int f(T v) noexcept(noexcept(swab(v))); };\n\
                        template <class T> int S<T>::f(T v) noexcept(noexcept(swab(v))) \
                        { return swab(v) + swab(v); }";

/// WP-1038 §1: the front end records an instance at one declaration of a member. The other one
/// has the same form, since the two have to match.
#[test]
fn wp1038_the_declarations_of_a_member_have_one_form() {
    let unused = "template <class T> struct S { int used(T v) { return swab(v); }\n\
                  auto unused(T v) -> decltype(swab(v)); };\n\
                  template <class T> auto S<T>::unused(T v) -> decltype(swab(v)) \
                  { return swab(v); }";
    let object = "legacy::proj::S<legacy::Tag>{}";
    for compiler in compilers() {
        for (tag, text, value) in [
            ("noexcept", NOEXCEPT, format!("{object}.f(legacy::Tag{{3}}) - 6")),
            ("result", unused, format!("{object}.used(legacy::Tag{{3}}) - 3")),
        ] {
            let by = (&compiler, "gnu++23");
            let tag = format!("plain-declarations-{tag}");
            run(&tag, TAGS[0].1, &ranks(text, &value), by, ONE_PASS).keeps_swab();
        }
    }
}

/// WP-1038 §1: no reader has an instance, so nothing asks for the path, and every call keeps the
/// name. So does an unused member of a class template that is used.
#[test]
fn wp1038_a_plain_callee_without_an_instance_keeps_its_name() {
    let class = "template <class T> struct S { static constexpr bool q = noexcept(swab(T{}));\n\
                 int f(T v) noexcept(noexcept(swab(v))); };\n\
                 template <class T> int S<T>::f(T v) noexcept(noexcept(swab(v))) \
                 { return swab(v); }";
    let member = "template <class T> struct S { int used(T) { return 0; }\n\
                  int unused(T v) { return swab(v); } };";
    for compiler in compilers() {
        for (tag, text, value) in [
            ("plain", RANK, "0"),
            ("typed", TYPED, "0"),
            ("class", class, "0"),
            ("member", member, "legacy::proj::S<int>{}.used(1)"),
        ] {
            let by = (&compiler, "gnu++23");
            let tag = format!("plain-no-instance-{tag}");
            run(&tag, TAGS[1].1, &ranks(text, value), by, ONE_PASS).keeps_swab();
        }
    }
}
