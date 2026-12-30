//! WP-998, `spec/landed/edits/WP-998.md`: `slip rename --kind namespace`.
//!
//! In every program `@` marks a place where the renamed namespace
//! `legacy::format` is named: the tree is the text with `format` there, and
//! what a rename must write is the text with `format_legacy`. A plain
//! `format` names something else, and stays. Both texts are compiled, linked
//! and run by the reference compiler, and both programs exit with 0, so a
//! wrong mark is seen too.
use std::path::Path;
use std::time::Duration;

use super::{BOUND, Out, SLIP, Tree, last_state, oracle, proc, run_bounded};

pub type File = (&'static str, &'static str);

pub const OLD: &str = "format";
pub const NEW: &str = "format_legacy";
pub const STD: &str = "-std=gnu++23";

pub fn image(text: &str, name: &str) -> String {
    text.replace('@', name)
}

/// The files that are compiled: all but the headers.
pub fn units(files: &[File]) -> Vec<&'static str> {
    let source = |p: &&str| Path::new(p).extension().is_some_and(|e| e != "h");
    files.iter().map(|f| f.0).filter(source).collect()
}

/// The tree of `files` before the rename, compiled with `flags`.
pub fn tree_with(name: &str, files: &[File], flags: &str) -> Tree {
    let t = Tree::new(&format!("wp998-{name}"));
    for (path, text) in files {
        t.write(path, &image(text, OLD));
    }
    let dir = t.root.to_str().unwrap().to_owned();
    let driver = oracle::oracle().as_command_word().to_str().unwrap();
    let rows: Vec<String> = units(files)
        .iter()
        .map(|u| {
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \
                 \"{driver} {STD} -I. {flags} -c {u}\"}}"
            )
        })
        .collect();
    t.write("cdb.json", &format!("[\n{}\n]\n", rows.join(",\n")));
    t
}

fn tree(name: &str, files: &[File]) -> Tree {
    tree_with(name, files, "")
}

/// `slip rename --from legacy::format --to format_legacy --kind namespace
/// <more> --write` over the files of `src`, every build there is.
fn rename_to(t: &Tree, to: &str, more: &[&str]) -> Out {
    rename_within(BOUND, t, to, more)
}

pub fn rename_within(bound: Duration, t: &Tree, to: &str, more: &[&str]) -> Out {
    let plan = t.slip(&["plan", "--closed-world", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(plan.code(), Some(0), "{plan:?}");
    let plan = plan.value("plan").unwrap().to_owned();
    let mut args = vec!["rename", "--plan", &plan, "--from", "legacy::format", "--to", to];
    args.extend(["--kind", "namespace", "--owned", "src", "--store", "store"]);
    args.extend(["--relative-to", ".", "--write"]);
    args.extend(more);
    t.slip_within(bound, &args)
}

pub fn rename(t: &Tree, more: &[&str]) -> Out {
    rename_to(t, NEW, more)
}

/// Compiles, links and runs what the tree holds, read through `vfs` when one
/// is given: it must exit with 0.
fn builds(t: &Tree, name: &str, files: &[File], flags: &[&str], vfs: Option<&Path>) {
    let mut c = oracle::oracle().link();
    c.env("TMPDIR", t.path("")).current_dir(t.path("")).args([STD, "-I.", "-w", "-o", "m"]);
    if let Some(vfs) = vfs {
        c.arg("-ivfsoverlay").arg(vfs);
    }
    c.args(flags).args(units(files));
    let out = run_bounded(c);
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    let ran = run_bounded(proc::built(&t.path("m")));
    assert_eq!(ran.code(), Some(0), "{name}: {ran:?}");
}

/// The rename is verified and writes exactly the marked places.
fn renamed(name: &str, files: &[File], more: &[&str]) -> (Tree, Out) {
    let t = tree(name, files);
    builds(&t, name, files, &[], None);
    let out = rename(&t, more);
    assert_eq!(last_state(&out), Some("verified"), "{name}: {out:?}");
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    for (path, text) in files {
        assert_eq!(t.read(path), image(text, NEW), "{name}: {path}");
    }
    builds(&t, name, files, &[], None);
    (t, out)
}

/// The program builds, the rename to `to` ends with status 1 and each of
/// `lines`, and nothing is written.
fn refused_to(name: &str, files: &[File], to: &str, more: &[&str], lines: &[&str]) -> Out {
    let t = tree(name, files);
    builds(&t, name, files, &[], None);
    let before = t.snapshot();
    let out = rename_to(&t, to, more);
    for line in lines {
        assert!(out.has_line(line), "{name}: no line `{line}`: {out:?}");
    }
    assert_eq!(out.code(), Some(1), "{name}: {out:?}");
    assert!(!out.has_line("written "), "{name}: {out:?}");
    assert_eq!(t.snapshot(), before, "{name}");
    out
}

fn refused(name: &str, files: &[File], more: &[&str], lines: &[&str]) -> Out {
    refused_to(name, files, NEW, more, lines)
}

/// The brief's program P1.
pub const P1: &[File] = &[
    (
        "dep/d.h",
        "#pragma once\nnamespace acme { template <class T> int format(T) { return 1; } }\n",
    ),
    (
        "src/f.h",
        "#pragma once\nnamespace legacy { namespace @ { inline int width() { return 3; } \
         struct Style { int w; }; } }\n",
    ),
    (
        "src/g.h",
        "#pragma once\n#include \"f.h\"\n\
         namespace legacy { namespace @ { inline int height() { return 2; } } \
         using @::Style; }\n",
    ),
    (
        "src/a.cpp",
        "#include \"dep/d.h\"\n#include \"g.h\"\n\
         namespace legacy { int run() { @::Style s{1}; return @::width() + s.w; } }\n\
         int main() { return legacy::run() + legacy::@::height() + acme::format(0) - 7; }\n",
    ),
    ("src/b.cpp", "#include \"f.h\"\nint g() { return ::legacy::@::width(); }\n"),
];

pub const F: File = (
    "src/f.h",
    "#pragma once\nnamespace legacy { namespace @ { inline int width() { return 3; } \
     struct Style { int w; }; } }\n",
);

/// V1.
#[test]
fn wp998_v1_every_opening_and_every_reference() {
    let (_, out) = renamed("v1", P1, &["--free-in", "acme"]);
    assert!(out.has_line("written 4 file(s)"), "{out:?}");
}

/// V2: the middle part of a nested opening; the parts beside it stay.
#[test]
fn wp998_v2_a_nested_opening() {
    renamed(
        "v2",
        &[
            F,
            (
                "src/a.cpp",
                "#include \"f.h\"\n\
                 namespace legacy::@::detail { int deep() { return width() - 3; } }\n\
                 namespace legacy::@ { int low() { return detail::deep(); } }\n\
                 namespace legacy::@::inline v2 { int in() { return @::low(); } }\n\
                 int main() { return legacy::@::detail::deep() + legacy::@::in(); }\n",
            ),
        ],
        &[],
    );
}

/// V3: an inline namespace, named by its references and left out by them.
#[test]
fn wp998_v3_an_inline_namespace() {
    renamed(
        "v3",
        &[
            (
                "src/f.h",
                "#pragma once\nnamespace legacy { inline namespace @ { inline int width() \
                 { return 3; } } }\n",
            ),
            (
                "src/a.cpp",
                "#include \"f.h\"\nnamespace legacy { namespace @ { int two() { return 2; } } }\n\
                 int main() { return legacy::width() - legacy::@::width() + legacy::two() - 2; }\n",
            ),
        ],
        &[],
    );
}

/// V4: a using-directive, at namespace scope and in a block.
#[test]
fn wp998_v4_a_using_directive() {
    renamed(
        "v4",
        &[
            F,
            (
                "src/a.cpp",
                "#include \"f.h\"\nusing namespace legacy::@;\n\
                 namespace legacy { int in() { using namespace @; return width(); } }\n\
                 int main() { Style s{3}; return width() - s.w + legacy::in() - 3; }\n",
            ),
        ],
        &[],
    );
}

/// V5: the target of an alias. The alias and its uses stay, one that is
/// called like the namespace too.
#[test]
fn wp998_v5_a_namespace_alias() {
    renamed(
        "v5",
        &[
            F,
            (
                "src/a.cpp",
                "#include \"f.h\"\nnamespace lf = legacy::@;\nnamespace format = ::legacy::@;\n\
                 namespace lg = lf;\n\
                 int main() { namespace in = legacy::@; lf::Style s{3};\n\
                 return lf::width() - s.w + format::width() - in::width() + lg::width() - 3; }\n",
            ),
        ],
        &[],
    );
}

/// V6: templates, a default argument, a trailing return type, a `requires`.
#[test]
fn wp998_v6_a_template_and_a_default_argument() {
    renamed(
        "v6",
        &[
            F,
            (
                "src/a.cpp",
                "#include \"f.h\"\nnamespace legacy {\n\
                 template <class T> int get(T t) { @::Style s{t}; return @::width() - s.w; }\n\
                 template <class T> int never(T t) { return @::width() + t; }\n\
                 template <class T = @::Style> struct Box { T v; int w = @::width(); };\n\
                 template <class T> auto k(T) -> decltype(@::width()) \
                 requires (sizeof(@::Style) > 0) { return 0; }\n\
                 int def(int a = @::width()) { return a - 3; }\n}\n\
                 int main() { legacy::Box<> b{{1}}; return legacy::get(3) + legacy::def() + \
                 b.w - 3 + b.v.w - 1 + legacy::k(0); }\n",
            ),
        ],
        &[],
    );
}

/// V7: a macro argument, substituted once, twice, and through another macro.
#[test]
fn wp998_v7_a_macro_argument() {
    renamed(
        "v7",
        &[
            F,
            (
                "src/a.cpp",
                "#include \"f.h\"\n#define CALL(x) (x)\n#define TWICE(x) (x + CALL(x))\n\
                 #define OPEN(n) namespace n {\n\
                 namespace legacy { OPEN(@) int z() { return 0; } } }\n\
                 int main() { return CALL(legacy::@::width()) - 3 + \
                 TWICE(legacy::@::width()) - 6 + legacy::@::z(); }\n",
            ),
        ],
        &[],
    );
}

/// V8 and what else a macro's body writes: the opening, a reference, a name
/// it pastes. Each refuses, nothing is written.
#[test]
fn wp998_v8_a_macro_body() {
    for (name, main, line) in [
        (
            "v8-opening",
            "#define OPEN namespace format {\n#define CLOSE }\n\
             namespace legacy { OPEN int z() { return 0; } CLOSE }\n\
             int main() { return legacy::format::z() + legacy::format::width() - 3; }\n",
            "refusal site_refused macro_body: ",
        ),
        (
            "v8-reference",
            "#define WIDTH legacy::format::width()\nint main() { return WIDTH - 3; }\n",
            "refusal site_refused macro_body: ",
        ),
        (
            "v8-pasted",
            "#define NS(a, b) a##b\nint main() { return legacy::NS(for, mat)::width() - 3; }\n",
            "refusal site_refused pasted: ",
        ),
        (
            "v8-pasted-opening",
            "#define NS(a, b) a##b\nnamespace legacy { namespace NS(for, mat) { int z() \
             { return 0; } } }\nint main() { return legacy::format::z(); }\n",
            "refusal site_refused pasted: ",
        ),
    ] {
        let text: &'static str = Box::leak(format!("#include \"f.h\"\n{main}").into_boxed_str());
        refused(name, &[F, ("src/a.cpp", text)], &[], &["state refused", line]);
    }
}

/// An operand of `#` that is no reference: the text is left and listed, or
/// it goes with the argument it is.
#[test]
fn wp998_text_that_is_no_reference() {
    // In a comment and a string: a mention, which the write leaves.
    let (_, out) = renamed(
        "mention",
        &[
            F,
            (
                "src/a.cpp",
                "#include \"f.h\"\n// legacy::format\n\
              int main() { const char *s = \"format\"; return s[0] - 'f'; }\n",
            ),
        ],
        &[],
    );
    assert!(out.has_line("residue mention: "), "{out:?}");
}

/// `#if 0`: no reader compiles it. In a closed world it is left and listed.
#[test]
fn wp998_text_no_build_compiles_is_left() {
    let files = [
        F,
        (
            "src/a.cpp",
            "#include \"f.h\"\n#if 0\nint dead() { return legacy::format::width(); }\n#endif\n\
             int main() { return legacy::@::width() - 3; }\n",
        ),
    ];
    let t = tree("if-0", &files);
    let out = rename(&t, &[]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.has_line("place src/a.cpp:3:29: other, left"), "{out:?}");
    assert_eq!(t.read("src/a.cpp"), image(files[1].1, NEW), "{out:?}");
    builds(&t, "if-0", &files, &[], None);
}

/// V9 and V10: the new name in the enclosing namespace, whatever it is, also
/// where only a reader without the target sees it.
#[test]
fn wp998_v9_v10_the_new_name_is_taken() {
    for (name, decl) in [
        ("v9-function", "inline int format_legacy() { return 0; }"),
        ("v10-namespace", "namespace format_legacy { inline int other() { return 0; } }"),
        ("v10-alias", "namespace any { } namespace format_legacy = any;"),
        ("v10-class", "struct format_legacy { };"),
        ("v10-inline", "inline namespace v1 { namespace format_legacy { } }"),
    ] {
        let main = format!(
            "#include \"f.h\"\nnamespace legacy {{ {decl} }}\n\
             int main() {{ return legacy::format::width() - 3; }}\n"
        );
        let main: &'static str = Box::leak(main.into_boxed_str());
        let out = refused(name, &[F, ("src/a.cpp", main)], &[], &["refusal name_taken: "]);
        assert_eq!(last_state(&out), Some("refused"), "{name}: {out:?}");
        // `src/b.cpp` alone sees it.
        let other: &'static str = Box::leak(format!("namespace legacy {{ {decl} }}\n").into());
        let plain = "#include \"f.h\"\nint main() { return legacy::format::width() - 3; }\n";
        let apart = format!("{name}-apart");
        let files = [F, ("src/a.cpp", plain), ("src/b.cpp", other)];
        refused(&apart, &files, &[], &["state refused", "refusal name_taken: "]);
    }
}

/// V11: the new name is taken in the destination of a later move.
#[test]
fn wp998_v11_the_new_name_is_taken_in_the_destination() {
    let main = "#include \"f.h\"\nnamespace acme { int format_legacy() { return 0; } }\n\
                int main() { return legacy::format::width() - 3; }\n";
    let files = [F, ("src/a.cpp", main)];
    let more = ["--free-in", "acme"];
    let out = refused("v11", &files, &more, &["state refused", "refusal name_taken: "]);
    assert!(out.has_line("report note: src/a.cpp:2:22: `format_legacy` is declared in `acme`"));
    let free = "#include \"f.h\"\nnamespace acme { int format_legacy() { return 0; } }\n\
                int main() { return legacy::@::width() - 3; }\n";
    renamed("v11-without", &[F, ("src/a.cpp", free)], &[]);
}

/// V12: an opening in a file that is not owned.
#[test]
fn wp998_v12_an_opening_in_a_read_only_file() {
    let dep = ("dep/o.h", "#pragma once\nnamespace legacy { namespace format { int o(); } }\n");
    let main = "#include \"dep/o.h\"\n#include \"f.h\"\n\
                int main() { return legacy::format::width() - 3; }\n";
    let lines = ["state refused", "refusal subject_read_only: "];
    refused("v12", &[F, dep, ("src/a.cpp", main)], &[], &lines);
}

/// A reference, not an opening, in a file that is not owned.
#[test]
fn wp998_v12_a_reference_in_a_read_only_file() {
    let dep = ("dep/o.h", "#pragma once\ninline int o() { return legacy::format::width(); }\n");
    let main = "#include \"f.h\"\n#include \"dep/o.h\"\nint main() { return o() - 3; }\n";
    let lines = ["state refused", "refusal site_refused"];
    refused("v12-reference", &[F, dep, ("src/a.cpp", main)], &[], &lines);
}

/// V13: an argument that `NDEBUG` drops.
#[test]
fn wp998_v13_a_dropped_argument() {
    let files: &[File] = &[
        F,
        (
            "dep/check.h",
            "#pragma once\nvoid fail();\n#ifdef NDEBUG\n#define check(e) ((void)0)\n#else\n\
             #define check(e) ((e) ? (void)0 : fail())\n#endif\n",
        ),
        (
            "src/a.cpp",
            "#include \"dep/check.h\"\n#include \"f.h\"\nvoid fail() { __builtin_trap(); }\n\
             int main() { check(legacy::@::width() == 3); return legacy::@::width() - 3; }\n",
        ),
    ];
    let t = tree_with("v13", files, "-DNDEBUG");
    builds(&t, "v13", files, &["-DNDEBUG"], None);
    let out = rename(&t, &["--write-unjudged"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(
        out.has_line("place src/a.cpp:4:28: dropped_argument, not judged, compiled in no build"),
        "{out:?}"
    );
    assert_eq!(t.read("src/a.cpp"), image(files[2].1, NEW), "{out:?}");
    // Both builds, the one no plan had too.
    builds(&t, "v13", files, &["-DNDEBUG"], None);
    builds(&t, "v13", files, &[], None);
}

/// V14: definitions outside the namespace, qualified by it.
#[test]
fn wp998_v14_an_out_of_line_definition() {
    renamed(
        "v14",
        &[
            (
                "src/f.h",
                "#pragma once\nnamespace legacy { namespace @ { struct Style { int get(); \
                 static int n; struct In; }; int far(); template <class T> struct V \
                 { int v(); }; } }\n",
            ),
            (
                "src/a.cpp",
                "#include \"f.h\"\nnamespace legacy {\n\
                 int @::Style::get() { return n; }\nint @::Style::n = 0;\n\
                 struct @::Style::In { int i = 0; };\nint @::far() { return 0; }\n\
                 template <class T> int @::V<T>::v() { return 0; }\n\
                 template <> int @::V<char>::v() { return 0; }\n}\n\
                 template struct legacy::@::V<int>;\n\
                 int main() { legacy::@::Style s; legacy::@::V<char> v; \
                 legacy::@::Style::In i; return s.get() + legacy::@::far() + v.v() + i.i; }\n",
            ),
        ],
        &[],
    );
}

/// V15: a call that finds a function of the namespace by its argument.
#[test]
fn wp998_v15_an_argument_dependent_call() {
    renamed(
        "v15",
        &[
            (
                "src/f.h",
                "#pragma once\nnamespace legacy { namespace @ { struct Style { int w; }; \
                 inline int size(Style s) { return s.w; } \
                 inline Style operator+(Style a, Style b) { return {a.w + b.w}; } } }\n",
            ),
            (
                "src/a.cpp",
                "#include \"f.h\"\ntemplate <class T> int by(T t) { return size(t); }\n\
                 int main() { legacy::@::Style s{2}; return size(s) + by(s) - size(s + s); }\n",
            ),
        ],
        &[],
    );
}

/// The new name hides, or is hidden by, another entity where the namespace is
/// named: the image does not resolve as before, and nothing is written.
#[test]
fn wp998_a_reference_that_would_resolve_otherwise() {
    for (name, main) in [
        // The class's own name is found first.
        (
            "hidden-by-class",
            "struct format_legacy { static int width() { return 3; } };\n\
             namespace legacy { struct S { struct format_legacy { static int width() \
             { return 4; } }; int f() { return format::width(); } }; }\n\
             int main() { legacy::S s; return s.f() - 3; }\n",
        ),
        // The renamed namespace hides the global one.
        (
            "hides-a-namespace",
            "namespace format_legacy { int width() { return 0; } }\n\
             namespace legacy { int f() { return format_legacy::width(); } }\n\
             int main() { return legacy::f() + legacy::format::width() - 3; }\n",
        ),
        // A local class of the new name.
        (
            "hidden-by-local",
            "namespace legacy { int f() { struct format_legacy { static int width() \
             { return 4; } }; return format::width(); } }\nint main() { return legacy::f() - 3; }\n",
        ),
    ] {
        let text: &'static str = Box::leak(format!("#include \"f.h\"\n{main}").into_boxed_str());
        let out = refused(name, &[F, ("src/a.cpp", text)], &[], &[]);
        assert_eq!(last_state(&out), Some("not_verified"), "{name}: {out:?}");
    }
}

/// An operand of `#`: the place is written, the string is another one, and
/// the verifier refuses. Of `##`: refused before that (V8).
#[test]
fn wp998_an_argument_that_is_also_a_string() {
    let main = "#include \"f.h\"\n#define SHOWN(x) (#x[8] - 'f' + (x))\n\
                int main() { return SHOWN(legacy::format::width()) - 3; }\n";
    let out = refused("string", &[F, ("src/a.cpp", main)], &[], &["finding changed main("]);
    assert_eq!(last_state(&out), Some("not_verified"), "{out:?}");
}

/// Another entity called `format` in the enclosing namespace's neighbours, and
/// a member of the namespace itself: untouched.
#[test]
fn wp998_other_entities_of_the_old_name_stay() {
    renamed(
        "others",
        &[(
            "src/a.cpp",
            "namespace other { namespace format { int f() { return 1; } } }\n\
             namespace format { int f() { return 2; } }\n\
             namespace legacy { namespace @ { int format() { return 3; } namespace in \
             { namespace format { int f() { return 4; } } } } }\n\
             struct S { int format; };\n\
             int main() { S s{0}; return other::format::f() + format::f() + \
             legacy::@::format() + legacy::@::in::format::f() + s.format - 10; }\n",
        )],
        &[],
    );
}

/// The other places that name a namespace, one of each.
#[test]
fn wp998_every_other_place_that_names_it() {
    renamed(
        "places",
        &[
            (
                "src/f.h",
                "#pragma once\nnamespace legacy { namespace [[maybe_unused]] @ { enum class E { a }; \
                 struct S { int v = 0; S() {} ~S() {} int m() { return 0; } }; \
                 template <class T> concept C = sizeof(T) > 0; template <class T> struct V {}; \
                 template <class T> constexpr int k = 0; int far(); \
                 inline S operator-(S s) { return s; } using I = int; \
                 extern \"C\" int linked(); } }\n",
            ),
            (
                "src/a.cpp",
                "#include \"f.h\"\n\
                 inline void *operator new(decltype(sizeof(0)), legacy::@::S *s) \
                 { return s; }\n\
                 int legacy::@::far() { return 0; }\n\
                 int legacy::@::linked() { return 0; }\n\
                 template <legacy::@::C T, template <class> class X = legacy::@::V> \
                 int con(T) { return 0; }\n\
                 struct B : legacy::@::S { B() : legacy::@::S() {} friend int legacy::@::far(); \
                 operator legacy::@::E() { return legacy::@::E::a; } };\n\
                 template <> struct legacy::@::V<char> { int c = 0; };\n\
                 template <class T> int dep(T t) { return t.legacy::@::S::m() + \
                 legacy::@::k<T> + requires { legacy::@::far(); } - 1; }\n\
                 namespace legacy { using @::V; using enum @::E; }\n\
                 int main() { using legacy::@::S; B b; S s; \
                 int (legacy::@::S::*p)() = &legacy::@::S::m;\n\
                 alignas(legacy::@::S) char buf[sizeof(legacy::@::S)]; \
                 auto *q = new (&s) legacy::@::S;\n\
                 auto l = [](legacy::@::I i = legacy::@::far()) -> legacy::@::I { return i; };\n\
                 legacy::@::operator-(s); b.legacy::@::S::m(); (void)q; (void)buf; legacy::V<char> v;\n\
                 return (b.*p)() + con(s) + dep(b) + l() + legacy::@::linked() + v.c + \
                 int(b.operator legacy::@::E()) + int(legacy::a); }\n",
            ),
        ],
        &[],
    );
}

/// The namespace at the global scope: its rename is the move, not this.
#[test]
fn wp998_a_root_namespace_is_refused() {
    let main = "namespace old { int f() { return 0; } }\nint main() { return old::f(); }\n";
    let t = tree("root", &[("src/a.cpp", main)]);
    let plan = t.plan("store");
    let mut args = vec!["rename", "--plan", &plan, "--from", "old", "--to", "neu"];
    args.extend(["--kind", "namespace", "--owned", "src", "--store", "store", "--write"]);
    let out = t.slip(&args);
    assert!(out.has_line("refusal subject_unsupported: old"), "{out:?}");
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(t.read("src/a.cpp"), main);
}

/// §2: the scope is one that some reader declares, or the request is wrong.
#[test]
fn wp998_a_scope_that_nothing_declares_is_an_input_error() {
    let t = tree("scope", &[F, ("src/a.cpp", "#include \"f.h\"\nint main() { return 0; }\n")]);
    let mut args = vec!["rename", "--db", "cdb.json", "--from", "legcy::format", "--to", NEW];
    args.extend(["--kind", "namespace", "--owned", "src", "--write"]);
    args.extend(["--store", "store"]);
    let out = t.slip(&args);
    let said = "slip: free-in: no observer declares the namespace `legcy`";
    assert!(out.stderr.lines().any(|l| l == said), "{out:?}");
    assert_eq!(out.code(), Some(3), "{out:?}");
    assert_eq!(t.read("src/f.h"), image(F.1, OLD));
}

/// No other `--kind` takes in a namespace, and this one takes in nothing else.
#[test]
fn wp998_the_kind_is_asked_for_by_name() {
    let t = tree("kind", &[F, ("src/a.cpp", "#include \"f.h\"\nint main() { return 0; }\n")]);
    let before = t.snapshot();
    let plan = t.plan("store");
    for kind in [&[][..], &["--kind", "class"], &["--kind", "function"]] {
        let mut args = vec!["rename", "--plan", &plan, "--from", "legacy::format", "--to", NEW];
        args.extend(["--owned", "src", "--store", "store", "--write"]);
        args.extend(kind);
        let out = t.slip(&args);
        assert!(out.has_line("refusal subject_unsupported: "), "{kind:?}: {out:?}");
        assert_eq!(out.code(), Some(1), "{kind:?}: {out:?}");
    }
    for from in ["legacy::format::Style", "legacy::format::width"] {
        let mut args = vec!["rename", "--plan", &plan, "--from", from, "--to", "other"];
        args.extend(["--kind", "namespace", "--owned", "src", "--store", "store", "--write"]);
        let out = t.slip(&args);
        assert!(out.has_line("refusal subject_unsupported: "), "{from}: {out:?}");
        assert_eq!(out.code(), Some(1), "{from}: {out:?}");
    }
    assert_eq!(t.snapshot(), before);
}

/// V16: after V1 the migration publishes, with the line that says the rename
/// was done; before V1 the same line ends it.
#[test]
fn wp998_v16_the_move_after_the_rename() {
    let t = tree("v16", P1);
    t.write("steps", "rename legacy::format format_legacy namespace\n");
    let run = || {
        let mut args = vec!["migrate", "run", "--from", "legacy", "--to", "acme"];
        args.extend(["--closed-world", "--judged-control", "--outcome-digest", "only"]);
        args.extend(["--steps", "steps", "--db", "cdb.json", "--owned", "src"]);
        args.extend(["--store", "moved", "--rounds-dir", "rounds", "--summary", "summary.json"]);
        args.extend(["--relative-to", ".", "--patch", "final.patch", "--vfs", "vfs.json"]);
        let mut slip = proc::program(SLIP);
        slip.args(&args).current_dir(t.path("")).env("SLIP_HARNESS", "1");
        run_bounded(slip)
    };
    let before = run();
    assert_eq!(before.code(), Some(3), "{before:?}");
    let command = "slip rename --from legacy::format --to format_legacy --kind namespace ";
    let printed = before.stdout.lines().chain(before.stderr.lines());
    assert!(printed.into_iter().any(|l| l.starts_with(command)), "{before:?}");
    assert!(!t.path("final.patch").exists(), "{before:?}");

    let out = rename(&t, &["--free-in", "acme"]);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let after = run();
    assert_eq!(after.code(), Some(0), "{after:?}");
    let checked = "checked: rename legacy::format format_legacy namespace";
    assert!(after.has_line(checked), "{after:?}");
    let patch = t.read("final.patch");
    assert!(patch.contains("acme"), "{patch}");
    builds(&t, "v16", P1, &[], Some(&t.path("vfs.json")));
}
