//! KNOWN WRONG, not wanted results: a published image in which one function
//! template has two symbols (`spec/migrate.md` §11.4, the first spelling of a
//! dependent type).
//!
//! Clang writes the operand of a dependent expression into a symbol as the
//! source spells it. Equal types are one type in a translation unit, and the
//! spelling that comes first there names every function with that type. `has.h`
//! stays and its qualifier is respelled, `k.h` moves as it is. `m.cpp` reads
//! both and `b.cpp` reads `k.h` alone, so `kas<int>` gets one symbol in each.
//! Its local static is there twice, or the instantiation that the other unit
//! has is not found. Every binding is the same as before, and that is what
//! `slip verify` compares. GCC writes the entity, so its symbols agree.
use super::built::with_linker;
use super::wp438_judge::run_with_standard;
use super::wp584_engine::verified_at;
use super::*;
use std::io::Write as _;
use std::process::{Command, Output};

type Mode = (&'static str, &'static [&'static str]);
const ORDINARY: Mode = ("4", &[]);
const LADDERS: Mode = ("20", &["--site-ladders"]);
const ENGINE: Mode = ("40", &["--judged-control"]);
const MODES: [Mode; 3] = [ORDINARY, LADDERS, ENGINE];

/// The class whose qualifier is respelled where it is named in what stays.
const INFO: &str = "template <class V> struct Info {
  static const int value = 4; using type = int; static int fn(V);
  template <class W> struct in { static const int value = 4; };
};";
/// The bodies of `has` and of `kas`.
const HAS: &str = "{ return 1 + m; }";
const KAS: &str = "{ static int n = 0; return n += m; }";

/// A name, what `detail` has besides `Info`, and the template. `@` is `has` in
/// the header that stays and `kas` in the one that moves, `BODY` the body, and
/// `TYPE` is [`TYPE`].
type Form = (&'static str, &'static str, &'static str);

/// Forms in which the symbol of `kas` splits.
const SPLIT: &[Form] = &[
    (
        "value",
        "",
        "template <class X> inline std::enable_if_t<detail::Info<X>::value == 4, int> @(int m) BODY",
    ),
    (
        "member_template",
        "",
        "template <class X> inline \
         std::enable_if_t<detail::Info<X>::template in<int>::value == 4, int> @(int m) BODY",
    ),
    (
        "alias_of_class",
        "template <class V> using Al = Info<V>;",
        "template <class X> inline std::enable_if_t<detail::Al<X>::value == 4, int> @(int m) BODY",
    ),
    (
        "variable_template",
        "template <class V> constexpr int var = 4;",
        "template <class X> inline std::enable_if_t<detail::var<X> == 4, int> @(int m) BODY",
    ),
    (
        "size_of",
        "",
        "template <class X> inline \
         std::enable_if_t<sizeof(detail::Info<X>::value) == 4, int> @(int m) BODY",
    ),
    (
        "static_member_call",
        "",
        "template <class X> inline decltype(detail::Info<X>::fn(X())) @(int m) BODY",
    ),
    (
        "trailing_return",
        "",
        "template <class X> inline auto @(int m) -> decltype(detail::Info<X>::fn(X())) BODY",
    ),
    (
        "template_call",
        "template <class V> int fun(V);",
        "template <class X> inline decltype(detail::fun(X())) @(int m) BODY",
    ),
    (
        "template_id_call",
        "template <class V> int fun(V);",
        "template <class X> inline decltype(detail::fun<X>(X())) @(int m) BODY",
    ),
    (
        "overloaded_call",
        "int fun(int); int fun(char);",
        "template <class X> inline decltype(detail::fun(X())) @(int m) BODY",
    ),
    (
        "array_bound",
        "",
        "template <class X> inline int @(int m, int (*)[detail::Info<X>::value] = nullptr) BODY",
    ),
    (
        "template_parameter",
        "",
        "template <class X, std::enable_if_t<detail::Info<X>::value == 4, int> = 0>
         inline int @(int m) BODY",
    ),
    (
        "class_argument",
        "template <int N> struct Box {};",
        "template <class X> inline \
         int @(int m, detail::Box<detail::Info<X>::value> * = nullptr) BODY",
    ),
    (
        "parameter_noexcept",
        "",
        "template <class X> inline \
         int @(int m, void (*)(X) noexcept(detail::Info<X>::value == 4) = nullptr) BODY",
    ),
    (
        "static_member_function",
        "",
        "struct @ { template <class X> static \
         std::enable_if_t<detail::Info<X>::value == 4, int> f(int m) BODY };",
    ),
];

/// The type that `kas` writes in its signature. What stays has it elsewhere.
const TYPE: &str = "std::enable_if_t<detail::Info<X>::value == 4, int>";

/// Where the header that stays has [`TYPE`], as `R`. All split.
const ELSEWHERE: &[(&str, &str)] = &[
    ("in_a_body", "template <class X> inline int has(int m) { using T = R; return T(1) + m; }"),
    (
        "in_an_alias_template",
        "template <class X> using Has = R;
         template <class X> inline Has<X> has(int m) { return 1 + m; }",
    ),
    (
        "in_a_data_member",
        "template <class X> struct Has { R n = 1; };
         template <class X> inline int has(int m) { return Has<X>().n + m; }",
    ),
    (
        "in_a_member_function",
        "template <class X> struct Has { R f() { return 1; } };
         template <class X> inline int has(int m) { return Has<X>().f() + m; }",
    ),
    (
        "in_a_variable_template",
        "template <class X> inline R Has = 1;
         template <class X> inline int has(int m) { return Has<X> + m; }",
    ),
    (
        "in_a_base",
        "template <class T> struct Id { int n = 1; };
         template <class X> struct Has : Id<R> {};
         template <class X> inline int has(int m) { return Has<X>().n + m; }",
    ),
];

/// Forms that keep one symbol, though the name in `has.h` is respelled in the
/// same way: the operand is a type, or no type of the signature has it. Those
/// that are in the symbol split with [`TYPE`] inside: [`INSIDE`].
const WHOLE: &[Form] = &[
    (
        "alias_of_whole",
        "template <class V> using En = std::enable_if_t<Info<V>::value == 4, int>;",
        "template <class X> inline detail::En<X> @(int m) BODY",
    ),
    (
        "one_function_call",
        "int fun(int);",
        "template <class X> inline decltype(detail::fun(X())) @(int m) BODY",
    ),
    (
        "own_noexcept",
        "",
        "template <class X> inline int @(int m) noexcept(detail::Info<X>::value == 4) BODY",
    ),
    (
        "default_argument",
        "",
        "template <class X, class = std::enable_if_t<detail::Info<X>::value == 4, int>>
         inline int @(int m) BODY",
    ),
    ("class_type", "", "template <class X> inline int @(int m, detail::Info<X> * = nullptr) BODY"),
    ("member_type", "", "template <class X> inline typename detail::Info<X>::type @(int m) BODY"),
];

/// [`WHOLE`] does no harm because its operand is a type or `kas` has its own.
/// Any of its forms that is in the symbol splits with [`TYPE`] inside: that
/// type is one in both templates, and its first spelling names it. One row for
/// each way in which it gets there: in a type, in what constrains the template
/// ([`INSIDE_20`]), and through an alias that `has` does not use
/// ([`Program::add_alias`]).
const INSIDE: Form = (
    "class_type_with_type",
    "",
    "template <class X> inline int @(int m, detail::Info<TYPE> * = nullptr) BODY",
);

const CONCEPT: &str = "template <class V> concept C = Info<V>::value == 4;";

const SPLIT_20: &[Form] = &[(
    "concept_operand",
    CONCEPT,
    "template <class X> inline std::enable_if_t<detail::C<X>, int> @(int m) BODY",
)];

const WHOLE_20: &[Form] = &[
    (
        "requires_value",
        "",
        "template <class X> requires (detail::Info<X>::value == 4) inline int @(int m) BODY",
    ),
    (
        "requires_concept",
        CONCEPT,
        "template <class X> requires detail::C<X> inline int @(int m) BODY",
    ),
    (
        "trailing_requires",
        "",
        "template <class X> inline int @(int m) requires (detail::Info<X>::value == 4) BODY",
    ),
    ("constrained", CONCEPT, "template <detail::C X> inline int @(int m) BODY"),
];

/// The forms of [`WHOLE_20`] with [`TYPE`] inside, and a lambda. All split.
const INSIDE_20: &[Form] = &[
    (
        "requires_type_argument",
        "",
        "template <class X> requires std::is_same_v<TYPE, int> inline int @(int m) BODY",
    ),
    (
        "trailing_requires_type_argument",
        "",
        "template <class X> inline int @(int m) requires std::is_same_v<TYPE, int> BODY",
    ),
    (
        "constrained_with_argument",
        "template <class A, class B> concept Same = std::is_same_v<A, B>;",
        "template <class X, detail::Same<TYPE> Y = int> inline int @(int m) BODY",
    ),
    // A lambda has a symbol with a signature of its own. One in the body of `kas`
    // splits too, but the linker takes one `kas<int>` and with it one lambda, so
    // the value depends on inlining (seen with `-O2`). That is not pinned.
    (
        "lambda",
        "",
        "template <class Y> inline auto @ = []<class X = Y>(int m, TYPE * = nullptr) BODY;",
    ),
];

/// GCC 13 has no symbol for these: "sorry, unimplemented: mangling".
const NOT_GCC_13: &[Form] = &[(
    "noexcept_operand",
    "",
    "template <class X> inline \
     std::enable_if_t<!noexcept(detail::Info<X>::fn(X())), int> @(int m) BODY",
)];
const NOT_GCC_13_20: &[Form] = &[(
    "requires_operand",
    "",
    "template <class X> inline \
     std::enable_if_t<requires { detail::Info<X>::value; }, int> @(int m) BODY",
)];
const WHOLE_NOT_GCC_13_20: &[Form] = &[(
    "requires_type_operand",
    "",
    "template <class X> inline std::enable_if_t<requires { typename detail::Info<X>::type; }, int>
     @(int m) BODY",
)];

/// One program with many forms. It writes what `kas<int>` returns for each.
///
/// Each form is in a namespace of its own, with its own `detail` and only the
/// helper that it needs. No two forms may share a type: a third template with
/// the type of a form, such as `using En = std::enable_if_t<...>` in `i.h`,
/// comes first in both units, and its spelling hides the split.
#[derive(Default)]
struct Program {
    info: String,
    has: String,
    kas: String,
    other: String,
    main: String,
    policy: String,
    /// The name of each form, and whether its symbol splits.
    forms: Vec<(&'static str, bool)>,
}

impl Program {
    fn add(&mut self, name: &'static str, detail: &str, stays: &str, moves: &str, splits: bool) {
        let inside = |text: &str| {
            format!("namespace legacy {{ namespace md {{ namespace {name} {{\n{text}\n}} }} }}\n")
        };
        self.info += &inside(&format!("namespace detail {{\n{INFO}\n{detail}\n}}"));
        self.has += &inside(stays);
        self.kas += &inside(moves);
        let at = format!("legacy::md::{name}");
        // `kas` may be a class with a member function template.
        let f = if moves.starts_with("struct") { "::f" } else { "" };
        writeln!(self.other, "  {at}::kas{f}<int>(5);").unwrap();
        writeln!(self.main, "  {at}::has{f}<int>(3);").unwrap();
        writeln!(self.main, "  printf(\"{name} %d\\n\", {at}::kas{f}<int>(2));").unwrap();
        for held in ["has", "Has", "Id"] {
            let names = [format!(" {held}("), format!(" {held} "), format!("using {held} ")];
            if names.iter().any(|name| stays.contains(name)) {
                writeln!(self.policy, "stay {at}::{held}").unwrap();
            }
        }
        self.forms.push((name, splits));
    }

    fn add_forms(&mut self, forms: &[Form], splits: bool) {
        for (name, detail, text) in forms {
            let text = text.replace("TYPE", TYPE);
            let [stays, moves] = [("has", HAS), ("kas", KAS)]
                .map(|(function, body)| text.replace('@', function).replace("BODY", body));
            self.add(name, detail, &stays, &moves, splits);
        }
    }

    /// An alias template that is the whole type does no harm if both templates
    /// use it ([`WHOLE`]). Here `kas` alone does, and its symbol splits.
    fn add_alias(&mut self) {
        let has = format!("template <class X> inline {TYPE} has(int m) {HAS}");
        let kas = format!(
            "template <class V> using En = {};\ntemplate <class X> inline En<X> kas(int m) {KAS}",
            TYPE.replace('X', "V")
        );
        self.add("alias_of_the_mover", "", &has, &kas, true);
    }

    fn files(&self) -> [(&'static str, String); 5] {
        let header = |first: &str, text: &str| format!("#pragma once\n#include {first}\n{text}");
        [
            ("i.h", header("<type_traits>", &self.info)),
            ("has.h", header("\"i.h\"", &self.has)),
            ("k.h", header("\"i.h\"", &(self.kas.clone() + "void other();\n"))),
            ("b.cpp", format!("#include \"k.h\"\nvoid other() {{\n{}}}\n", self.other)),
            (
                "m.cpp",
                format!(
                    "#include <cstdio>\n#include \"has.h\"\n#include \"k.h\"\n\
                     int main() {{\n  other();\n{}}}\n",
                    self.main
                ),
            ),
        ]
    }

    /// What the program writes: 5 + 2, or 2 where the static of a split
    /// symbol is there twice.
    fn output(&self, split: bool) -> String {
        let value = |splits| if split && splits { 2 } else { 7 };
        let mut out = String::new();
        for &(name, splits) in &self.forms {
            writeln!(out, "{name} {}", value(splits)).unwrap();
        }
        out
    }
}

/// Every form that GCC 13 can compile, for C++20.
fn all_forms() -> Program {
    let mut all = Program::default();
    all.add_forms(SPLIT, true);
    all.add_forms(SPLIT_20, true);
    all.add_forms(WHOLE, false);
    all.add_forms(WHOLE_20, false);
    all.add_forms(&[INSIDE], true);
    all.add_forms(INSIDE_20, true);
    all.add_alias();
    let moves = format!("template <class X> inline {TYPE} kas(int m) {KAS}");
    for (name, stays) in ELSEWHERE {
        all.add(name, "", &stays.replace('R', TYPE), &moves, true);
    }
    all
}

/// The forms that GCC 13 can't compile, for C++20.
fn forms_without_gcc_13() -> Program {
    let mut all = Program::default();
    all.add_forms(NOT_GCC_13, true);
    all.add_forms(NOT_GCC_13_20, true);
    all.add_forms(WHOLE_NOT_GCC_13_20, false);
    all
}

/// The first form, which carries the rule, those with a type inside, and the
/// newer ones if they are there.
fn one_form_at(standard: &str) -> Program {
    let mut all = Program::default();
    all.add_forms(&SPLIT[..1], true);
    all.add_forms(&[INSIDE], true);
    all.add_alias();
    if standard != "c++17" {
        all.add_forms(SPLIT_20, true);
        all.add_forms(INSIDE_20, true);
        all.add_forms(WHOLE_20, false);
    }
    all
}

/// A compiler, whether it is Clang, and how to start it.
type Compiler = (&'static str, bool, Box<dyn Fn() -> Command>);

/// Clang 19, and of Clang 22, GCC 13 and GCC 14 those that the host has.
fn compilers() -> Vec<Compiler> {
    let mut all: Vec<Compiler> = vec![("clang++-19", true, Box::new(|| oracle::oracle().link()))];
    for (name, clang) in [("clang++-22", true), ("g++-13", false)] {
        if let Some(found) = oracle::find_subject(&[name]) {
            all.push((name, clang, Box::new(move || with_linker(&found))));
        } else {
            said(&format!("SKIPPED: split symbols, the {name} half. Not on PATH."));
        }
    }
    if let Some(gcc) = built::gcc("split symbols") {
        all.push(("g++-14", false, Box::new(move || with_linker(&gcc))));
    }
    all
}

/// The test harness does not capture a direct write.
fn said(text: &str) {
    std::io::stderr().write_all(format!("\n*** {text} ***\n").as_bytes()).unwrap();
}

/// Builds `m.cpp` under `dir` and `other` to `prog`.
fn build(standard: &str, dir: &Path, other: &Path, compiler: &mut Command) -> Output {
    compiler.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(dir);
    compiler.arg(other).arg(dir.join("m.cpp"));
    compiler.arg("-o").arg(dir.join("prog")).output().unwrap()
}

/// What the program of `m.cpp` and `b.cpp` under `dir` returns and writes.
fn ran(at: &str, standard: &str, dir: &Path, compiler: &mut Command) -> (i32, String) {
    ran_with(at, standard, dir, &dir.join("b.cpp"), compiler)
}

/// `kas<int>` of the namespace `of` is not found.
fn not_linked(at: &str, dir: &Path, other: &Path, of: &str, compiler: &mut Command) {
    let out = build("c++20", dir, other, compiler);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{at}");
    let name = format!("{of}::md::kas<int>");
    assert!(err.contains("undefined") && err.contains(&name), "{at}: {err}");
}

fn ran_with(
    at: &str,
    standard: &str,
    dir: &Path,
    other: &Path,
    compiler: &mut Command,
) -> (i32, String) {
    let out = build(standard, dir, other, compiler);
    assert!(out.status.success(), "{at}: {}", String::from_utf8_lossy(&out.stderr));
    let out = proc::program(dir.join("prog")).output().unwrap();
    (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
}

/// Migrates `files`, `m.cpp` the last, and gives the summary and the directory
/// of the published files, if there are any.
fn migrated(
    root: &Path,
    standard: &str,
    (limit, mode): Mode,
    files: &[(&str, String)],
    policy: &str,
) -> (Value, Option<PathBuf>) {
    let (main, extra) = files.split_last().unwrap();
    let extra: Vec<_> = extra.iter().map(|(name, text)| (*name, text.as_str())).collect();
    let declared = root.join("declared.decl").into_os_string().into_string().unwrap();
    let options = [mode, &["--declared", &declared]].concat();
    let summary = run_with_standard(root, limit, &main.1, policy, &extra, &options, standard);
    let patch = root.join("final.patch");
    if fs::read_to_string(&patch).unwrap_or_default().is_empty() {
        return (summary, None);
    }
    let image = root.join("image");
    fs::create_dir_all(image.join("dep")).unwrap();
    for (name, _) in files {
        fs::copy(root.join("src").join(name), image.join(name)).unwrap();
    }
    let mut apply = proc::tool("patch");
    let status = apply.args(["-s", "-p0", "-d"]).arg(&image).arg("-i").arg(patch).status();
    assert!(status.unwrap().success());
    (summary, Some(image))
}

/// Which image a test publishes.
#[derive(Clone, Copy, PartialEq)]
enum Case {
    /// `has` stays, and `m.cpp` reads it first.
    Split,
    /// `has` stays, and `m.cpp` reads it after `kas`.
    KasFirst,
    /// Everything moves, so no name is respelled.
    AllMove,
    /// `detail` and `kas` are a read-only library's. `has` moves, and names
    /// `detail` in the old namespace from the new one.
    Library,
}

fn values(tag: &str, mode: Mode, case: Case, standard: &str, program: &Program) {
    let gcc_13 = program.forms[0].0 != NOT_GCC_13[0].0;
    let at = format!("split-symbols-{tag}-{standard}{}-{gcc_13}", mode.1.concat());
    let root = test_root(&at);
    let mut files = program.files();
    if case == Case::KasFirst {
        let main = &mut files.last_mut().unwrap().1;
        *main = main.replace(
            "#include \"has.h\"\n#include \"k.h\"\n",
            "#include \"k.h\"\n#include \"has.h\"\n",
        );
    }
    if case == Case::Library {
        for (name, text) in &mut files {
            match *name {
                "i.h" => *name = "dep/i.h",
                "k.h" => *name = "dep/k.h",
                "has.h" => *text = text.replace("\"i.h\"", "\"dep/i.h\""),
                _ => *text = text.replace("\"k.h\"", "\"dep/k.h\""),
            }
        }
    }
    let holds = matches!(case, Case::Split | Case::KasFirst);
    let policy = if holds { &program.policy } else { "" };
    let (summary, image) = migrated(&root, standard, mode, &files, policy);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {summary:?}");
    if matches!(case, Case::Split | Case::Library) {
        verified_at(&root, &summary);
    }
    let image = image.unwrap();
    let read = |name: &str| fs::read_to_string(image.join(name)).unwrap();
    let has = read("has.h");
    if case == Case::Library {
        assert!(has.contains("namespace acme"), "{at}: {has}");
        assert!(has.contains("legacy::md::"), "{at}: {has}");
    } else {
        let kas = read("k.h");
        assert!(!kas.contains("legacy"), "{at}: {kas}");
        assert_eq!(has.contains("legacy"), holds, "{at}: {has}");
    }
    for (name, clang, compiler) in &compilers() {
        let at = format!("{at}, {name}");
        if !gcc_13 && *name == "g++-13" {
            let names: Vec<_> = program.forms.iter().map(|(form, _)| *form).collect();
            said(&format!("{at}: can't mangle {} in the sources.", names.join(", ")));
            continue;
        }
        let before = ran(&at, standard, &root.join("src"), &mut compiler());
        assert_eq!(before, (0, program.output(false)), "{at}");
        let split = *clang && matches!(case, Case::Split | Case::Library);
        let after = ran(&at, standard, &image, &mut compiler());
        assert_eq!(after, (0, program.output(split)), "{at}");
    }
}

/// Among the forms are those of [`WHOLE`], which are right and are published.
fn all_split(mode: Mode) {
    values("all", mode, Case::Split, "c++20", &all_forms());
    values("all", mode, Case::Split, "c++20", &forms_without_gcc_13());
}

#[test]
fn known_wrong_a_respelled_type_splits_the_symbol_of_another_template_ordinary() {
    all_split(ORDINARY);
}

#[test]
fn known_wrong_a_respelled_type_splits_the_symbol_of_another_template_ladders() {
    all_split(LADDERS);
}

#[test]
fn known_wrong_a_respelled_type_splits_the_symbol_of_another_template_engine() {
    all_split(ENGINE);
}

/// The standard makes no difference.
#[test]
fn known_wrong_a_respelled_type_splits_a_symbol_at_every_standard() {
    for standard in ["c++17", "c++23"] {
        for mode in MODES {
            values("one", mode, Case::Split, standard, &one_form_at(standard));
        }
    }
}

/// The same without a policy: a template that moves away from a read-only
/// library splits the symbol of one that the library has.
#[test]
fn known_wrong_a_template_that_leaves_a_library_splits_a_symbol_of_the_library() {
    for mode in MODES {
        values("library", mode, Case::Library, "c++20", &all_forms());
    }
}

/// Controls. The respelled type does no harm where `kas` comes first in each
/// unit, and there is none where nothing stays.
#[test]
fn a_type_that_is_respelled_later_or_not_at_all_keeps_one_symbol() {
    values("kas-first", ORDINARY, Case::KasFirst, "c++20", &all_forms());
    for mode in MODES {
        values("all-move", mode, Case::AllMove, "c++20", &all_forms());
    }
}

fn md(text: &str) -> String {
    format!("namespace legacy {{ namespace md {{\n{text}\n}} }}\n")
}

/// The file that defines `Info` and `has.h`, for the programs below.
fn one_form(has: &str) -> [(&'static str, String); 2] {
    [
        (
            "i.h",
            "#pragma once\n#include <type_traits>\n".to_owned()
                + &md(&format!(
                    "namespace detail {{ {INFO} }}\ninline int apart() {{ return 8; }}"
                )),
        ),
        (
            "has.h",
            "#pragma once\n#include \"i.h\"\n".to_owned()
                + &md(&format!("template <class X> inline {TYPE} has(int m) {has}")),
        ),
    ]
}

/// KNOWN WRONG. The other unit has the only instantiation, and it has another
/// name than the reference: the program links before and not after.
#[test]
fn known_wrong_an_instantiation_in_another_unit_is_not_found() {
    let kas = format!("template <class X> {TYPE} kas(int m)");
    let int = TYPE.replace('X', "int");
    let [i, has] = one_form(HAS);
    let k = format!("{kas};\nextern template {int} kas<int>(int);");
    let b = format!("{kas} {{ return 100 + m; }}\ntemplate {int} kas<int>(int);");
    let main = "#include \"has.h\"\n#include \"k.h\"\nint main() {
  return legacy::md::has<int>(3) + legacy::md::kas<int>(2) + legacy::md::apart();\n}\n";
    let files = [
        i,
        has,
        ("k.h", "#pragma once\n#include \"i.h\"\n".to_owned() + &md(&k)),
        ("b.cpp", "#include \"k.h\"\n".to_owned() + &md(&b)),
        ("m.cpp", main.to_owned()),
    ];
    let found = compilers();
    for (limit, mode) in MODES {
        let at = format!("split-symbols-extern{}", mode.concat());
        let root = test_root(&at);
        let policy = "stay legacy::md::has\n";
        let (summary, image) = migrated(&root, "c++20", (limit, mode), &files, policy);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {summary:?}");
        verified_at(&root, &summary);
        let image = image.unwrap();
        for (name, clang, compiler) in &found {
            let at = format!("{at}, {name}");
            let before = ran(&at, "c++20", &root.join("src"), &mut compiler());
            assert_eq!(before.0, 114, "{at}");
            if *clang {
                not_linked(&at, &image, &image.join("b.cpp"), "acme", &mut compiler());
            } else {
                assert_eq!(ran(&at, "c++20", &image, &mut compiler()).0, 114, "{at}");
            }
        }
    }
}

/// KNOWN WRONG. A library that was built before the move has the symbol of
/// `kas<int>` as its own unit spells it, so one unit that reads the owned
/// header first is enough. An inline template is there twice, without a
/// diagnostic. One that the library alone instantiates is not found.
#[test]
fn known_wrong_a_symbol_of_a_library_built_before_the_move_is_not_the_programs() {
    let int = TYPE.replace('X', "int");
    let [(_, i), _] = one_form("");
    let has = format!(
        "template <class X> inline int has(int m) {{ using R = {TYPE}; return R(1) + m; }}"
    );
    let other = "int other() { return legacy::md::kas<int>(5); }\n";
    let main = "#include \"has.h\"\n#include \"dep/k.h\"\nint main() {
  other();\n  return legacy::md::has<int>(3) + legacy::md::kas<int>(2);\n}\n";
    let inline = format!("template <class X> inline {TYPE} kas(int m) {KAS}");
    let kas = format!("template <class X> {TYPE} kas(int m)");
    let declared = format!("{kas};\nextern template {int} kas<int>(int);");
    let defined = md(&format!("{kas} {KAS}\ntemplate {int} kas<int>(int);"));
    let found = compilers();
    for (tag, k, unit) in [("inline", inline, String::new()), ("extern", declared, defined)] {
        let files = [
            ("dep/i.h", i.clone()),
            ("dep/k.h", "#pragma once\n#include \"i.h\"\nint other();\n".to_owned() + &md(&k)),
            ("has.h", "#pragma once\n#include \"dep/i.h\"\n".to_owned() + &md(&has)),
            ("m.cpp", main.to_owned()),
        ];
        for (limit, mode) in MODES {
            let at = format!("split-symbols-prebuilt-{tag}{}", mode.concat());
            let root = test_root(&at);
            let (summary, image) = migrated(&root, "c++20", (limit, mode), &files, "");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {summary:?}");
            verified_at(&root, &summary);
            let image = image.unwrap();
            let source = root.join("src");
            let library = root.join("lib.cpp");
            fs::write(&library, format!("#include \"dep/k.h\"\n{unit}{other}")).unwrap();
            for (name, clang, compiler) in &found {
                let at = format!("{at}, {name}");
                let object = root.join("lib.o");
                let mut built = compiler();
                built.args(["-std=c++20", "-w", "-c", "-I"]).arg(&source).arg(&library);
                assert!(built.arg("-o").arg(&object).status().unwrap().success(), "{at}");
                let before = ran_with(&at, "c++20", &source, &object, &mut compiler());
                assert_eq!(before.0, 11, "{at}");
                if *clang && tag == "extern" {
                    not_linked(&at, &image, &object, "legacy", &mut compiler());
                    continue;
                }
                let after = ran_with(&at, "c++20", &image, &object, &mut compiler());
                assert_eq!(after.0, if *clang { 6 } else { 11 }, "{at}");
            }
        }
    }
}

/// KNOWN WRONG in the ordinary mode, without a policy: a macro of a read-only
/// header holds `has`. Site ladders and the engine publish nothing here.
#[test]
fn known_wrong_a_template_held_by_a_read_only_macro_splits_the_symbol_of_another() {
    let [i, has] = one_form("{ return THING()().n + m; }");
    let kas = format!("template <class X> inline {TYPE} kas(int m) {KAS}");
    let files = [
        ("dep/dep.h", "#pragma once\nnamespace legacy { struct Thing { int n = 1; }; }\n#define THING() Thing\n".to_owned()),
        (i.0, i.1.replace("#include <type_traits>", "#include <type_traits>\n#include \"dep/dep.h\"")),
        has,
        ("k.h", format!("#pragma once\n#include \"i.h\"\nnamespace legacy {{ namespace md {{\n{kas}\n}} }}\nint other();\n")),
        ("b.cpp", "#include \"k.h\"\nint other() { return legacy::md::kas<int>(5); }\n".to_owned()),
        ("m.cpp", "#include \"has.h\"\n#include \"k.h\"\nint main() {\n  other();\n  return legacy::md::has<int>(3) + legacy::md::kas<int>(2) + legacy::md::apart();\n}\n".to_owned()),
    ];
    let found = compilers();
    for ((limit, mode), stop) in
        MODES.into_iter().zip(["refusal_free", "base_verified", "rejected"])
    {
        let at = format!("split-symbols-macro{}", mode.concat());
        let root = test_root(&at);
        let (summary, image) = migrated(&root, "c++20", (limit, mode), &files, "");
        assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{at}: {summary:?}");
        assert_eq!(image.is_some(), mode.is_empty(), "{at}");
        for (name, clang, compiler) in &found {
            let at = format!("{at}, {name}");
            let before = ran(&at, "c++20", &root.join("src"), &mut compiler());
            assert_eq!(before.0, 19, "{at}");
            if let Some(image) = &image {
                let after = ran(&at, "c++20", image, &mut compiler());
                assert_eq!(after.0, if *clang { 14 } else { 19 }, "{at}");
            }
        }
    }
}

/// KNOWN WRONG. The two programs of `rq_wp4464_dependent_operand_refused`
/// (`slip_refactor`). The planner alone refuses to spell `Y::g`, because no
/// record says what an unresolved call finds. A whole run looks the name up in
/// the image and publishes it.
#[test]
fn known_wrong_the_shape_that_the_planner_refuses_is_published() {
    let sig2 = "#pragma once\n#include \"y.h\"\nnamespace legacy {
template <class T> int &sig2(decltype(Y::g(T{}))) { static int n = 0; return n; }\n}\n";
    let body2 = "#include \"dep/y.h\"\nnamespace legacy {
template <class T> bool body2() { using R = decltype(Y::g(T{})); return R{}; }\n}
#include \"dep/k.h\"
int a() { ++legacy::sig2<int>(true); return legacy::body2<int>() ? 0 : 0; }\n";
    let main =
        "#include \"dep/k.h\"\nint a();\nint main() { a(); return legacy::sig2<int>(true) + 6; }\n";
    let overloads =
        "constexpr bool g(int) { return true; } constexpr bool g(long) { return true; }";
    let template = "template <class U> constexpr bool g(U) { return true; }";
    let found = compilers();
    for (tag, g) in [("overloads", overloads), ("template", template)] {
        let files = [
            ("dep/y.h", format!("#pragma once\nnamespace legacy {{ namespace Y {{ {g} }} }}\n")),
            ("dep/k.h", sig2.to_owned()),
            ("b.cpp", body2.to_owned()),
            ("m.cpp", main.to_owned()),
        ];
        for (limit, mode) in MODES {
            let at = format!("split-symbols-planner-{tag}{}", mode.concat());
            let root = test_root(&at);
            let (summary, image) = migrated(&root, "c++20", (limit, mode), &files, "");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}: {summary:?}");
            let image = image.unwrap();
            for (name, clang, compiler) in &found {
                let at = format!("{at}, {name}");
                let before = ran(&at, "c++20", &root.join("src"), &mut compiler());
                assert_eq!(before.0, 7, "{at}");
                let after = ran(&at, "c++20", &image, &mut compiler());
                assert_eq!(after.0, if *clang { 6 } else { 7 }, "{at}");
            }
        }
    }
}
