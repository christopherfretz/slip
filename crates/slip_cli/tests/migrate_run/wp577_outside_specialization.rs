//! WP-577 (`spec/landed/migrate/WP-577.md`): a specialization written outside its
//! namespace with a qualified name moves with its template, and the opening that
//! moves an entity names it, wherever the entity is declared.
use std::collections::BTreeMap;

use slip_model::EditSet;

use super::*;

/// A source file: `@` in its text is the case's number, so its names are its own. It
/// defines `int t@()`, which returns `value` in both images.
struct Case {
    name: &'static str,
    text: &'static str,
    value: i32,
    /// `None`: every `legacy` of the text becomes `acme`.
    image: Option<&'static str>,
}

const fn moves(name: &'static str, value: i32, text: &'static str) -> Case {
    Case { name, text, value, image: None }
}

const LADDERS: [&[&str]; 2] = [&[], &["--site-ladders", "--judge-rounds", "10"]];
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The namespace-scope entities the texts of [`FORMS`] and [`CONCEPT`] declare.
const FORMS_MOVED: u64 = 73;
const CONCEPT_MOVED: u64 = 3;

/// Builds and runs `units` of `root` with Clang and GCC.
fn runs(root: &Path, units: &[String], standard: &str) -> [i32; 2] {
    let gcc = proc::program("g++");
    [oracle::oracle().link(), gcc].map(|mut compiler| {
        let program = root.join("program");
        compiler.arg(format!("-std={standard}")).arg("-w").arg(format!("-I{}", root.display()));
        compiler.args(units.iter().map(|u| root.join(u))).arg("-o").arg(&program);
        let output = compiler.output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        proc::program(&program).status().unwrap().code().unwrap()
    })
}

/// The files `vfs` replaces.
fn replaced(vfs: &Path) -> Vec<(PathBuf, String)> {
    let Ok(bytes) = fs::read(vfs) else { return Vec::new() };
    let doc = json::parse(&bytes).unwrap();
    let mut out = Vec::new();
    for root in get_field(&doc, "roots").unwrap().as_array().unwrap() {
        let dir = Path::new(get_str(root, "name").unwrap());
        for file in get_field(root, "contents").unwrap().as_array().unwrap() {
            let text = fs::read_to_string(get_str(file, "external-contents").unwrap()).unwrap();
            out.push((dir.join(get_str(file, "name").unwrap()), text));
        }
    }
    out
}

/// A finished run whose program ended with the wanted result before and after.
struct Ran {
    root: case_scratch::Scratch,
    /// The image's files.
    image: BTreeMap<String, String>,
    /// The census: `(movers, stayers)`.
    counts: (u64, u64),
}

impl Ran {
    /// The names on the edit that rewrites `m.cpp`'s bytes from `at`, sorted.
    fn named_at(&self, at: u64) -> Vec<String> {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let summary = json::parse(&fs::read(self.root.join("summary.json")).unwrap()).unwrap();
        let overlay = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
        let bytes = store.read_object(Object::Overlay, &overlay).unwrap().unwrap();
        let edits = Overlay::from_bytes(&bytes).unwrap().edits;
        let bytes = store.read_object(Object::EditSet, &edits).unwrap().unwrap();
        let set = EditSet::from_bytes(&bytes).unwrap();
        let edit = set.edits.iter().find(|e| e.lo == at).unwrap();
        let name = |id| set.subjects.iter().find(|s| s.id == id).unwrap().display.clone();
        let mut names: Vec<String> = edit.subjects.iter().map(|&id| name(id)).collect();
        names.sort_unstable();
        names
    }
}

fn units(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        .map(|(path, _)| path.clone())
        .filter(|p| Path::new(p).extension().is_some_and(|e| e == "cpp"))
        .collect()
}

/// Migrates `files` (those under `dep/` are read-only), written to `src` and `post` of
/// `root`. Gives the exit code and the two outputs.
fn run(
    root: &Path,
    files: &[(String, String)],
    policy: &str,
    (standard, options): (&str, &[&str]),
) -> (i32, String, String) {
    let (src, post) = (root.join("src"), root.join("post"));
    for dir in [&src, &post] {
        fs::create_dir_all(dir.join("dep")).unwrap();
        for (path, text) in files {
            fs::write(dir.join(path), text).unwrap();
        }
    }
    let units = units(files);
    let names: Vec<&str> = units.iter().map(String::as_str).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &names, standard);
    let rules = root.join("policy");
    fs::write(&rules, policy).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--store", &root.join("store")),
        ("--policy", &rules),
        ("--patch", &root.join("final.patch")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(os(options));
    run_slip_env(&args, Some("1"))
}

/// Runs `files` and checks that the program ends with `result` with both compilers before
/// and after, and that the census has a reason for every stayer.
fn migrated(
    tag: &str,
    files: &[(String, String)],
    policy: &str,
    result: i32,
    (standard, options): (&str, &[&str]),
) -> Ran {
    let mode = if options.is_empty() { "ordinary" } else { "ladders" };
    let tag = format!("wp577-{tag}-{mode}-{standard}");
    let root = test_root(&tag);
    let (code, out, err) = run(&root, files, policy, (standard, options));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let (src, post) = (root.join("src"), root.join("post"));
    let units = units(files);
    for (path, text) in replaced(&root.join("vfs.json")) {
        fs::write(post.join(path.strip_prefix(&src).unwrap()), text).unwrap();
    }
    // The source is the same in both modes.
    if options.is_empty() {
        assert_eq!(runs(&src, &units, standard), [result; 2], "{tag}: before");
    }
    assert_eq!(runs(&post, &units, standard), [result; 2], "{tag}: after");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let census = get_field(&summary, "stayer_census").unwrap();
    assert_eq!(get_u64(census, "unexplained").unwrap_or(0), 0, "{tag}");
    let image = files
        .iter()
        .map(|(path, _)| (path.clone(), fs::read_to_string(post.join(path)).unwrap()))
        .collect();
    let counts = ["movers", "stayers"].map(|key| get_u64(census, key).unwrap());
    Ran { root, image, counts: (counts[0], counts[1]) }
}

/// Every mode at every standard over `cases`, one source file each in one run: a form
/// that stopped the run would stop it for all.
fn all_modes(tag: &str, cases: &[&Case], headers: &[(&str, &str)], standards: &[&str], moved: u64) {
    let numbered = |i: usize, text: &str| text.replace('@', &i.to_string());
    let mut main = String::new();
    let mut calls = String::new();
    let mut files: Vec<(String, String)> =
        headers.iter().map(|&(path, text)| (path.to_owned(), text.to_owned())).collect();
    for (i, case) in cases.iter().enumerate() {
        files.push((format!("{}.cpp", case.name), numbered(i, case.text)));
        writeln!(main, "int t{i}();").unwrap();
        writeln!(calls, "if (t{i}() != {}) return {};", case.value, i + 1).unwrap();
    }
    files.push(("main.cpp".to_owned(), format!("{main}int main() {{\n{calls}return 0;\n}}\n")));
    for standard in standards {
        for options in LADDERS {
            let ran = migrated(tag, &files, "", 0, (standard, options));
            for (i, case) in cases.iter().enumerate() {
                let expected = case.image.map_or_else(
                    || numbered(i, case.text).replace("legacy", "acme"),
                    |text| numbered(i, text),
                );
                assert_eq!(ran.image[&format!("{}.cpp", case.name)], expected, "{}", case.name);
            }
            assert_eq!(ran.counts, (moved, 0), "{standard} {options:?}");
        }
    }
}

/// The programs first seen to stop a run, each beside a file that only has to survive it.
#[test]
fn wp577_one_specialization_does_not_end_the_run() {
    let class = "namespace legacy { template <class T> struct V { static int k() { return 1; } }; }\n\
                 template <> struct legacy::V<int> { static int k() { return 5; } };\n\
                 int main() { return legacy::V<int>::k() * 10 + legacy::V<long>::k(); }\n";
    let function = "namespace legacy { template <class T> int k(T) { return 1; } }\n\
                    template <> int legacy::k<int>(int) { return 5; }\n\
                    int main() { return legacy::k(0) * 10 + legacy::k(0L); }\n";
    let other = "namespace legacy { int other() { return 0; } }\n";
    for (tag, text) in [("class", class), ("function", function)] {
        let files = [("m.cpp", text), ("other.cpp", other)].map(|(p, t)| (p.into(), t.into()));
        for standard in STANDARDS {
            for options in LADDERS {
                let ran = migrated(tag, &files, "", 51, (standard, options));
                for (path, before) in &files {
                    assert_eq!(ran.image[path], before.replace("legacy", "acme"));
                }
                assert_eq!(ran.counts, (3, 0));
            }
        }
    }
}

const HEADERS: &[(&str, &str)] = &[
    ("dep/dest.h", "#pragma once\nnamespace acme { struct Dest { int v = 2; }; }\n"),
    (
        "dep/both.h",
        "#pragma once\nnamespace legacy { struct Dep { int v = 2; }; \
         template <class T> struct DepT { int v = 1; }; }\nnamespace acme { struct Both {}; }\n",
    ),
];

const FORMS: &[Case] = &[
    // Specializations of a namespace-scope template.
    moves(
        "partial",
        51,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         template <class T> struct legacy::S@<T *> { int v = 5; };\n\
         int t@() { return legacy::S@<int *>{}.v * 10 + legacy::S@<int>{}.v; }\n",
    ),
    moves(
        "variable",
        51,
        "namespace legacy { template <class T> constexpr int c@ = 1; }\n\
         template <> constexpr int legacy::c@<int> = 5;\n\
         int t@() { return legacy::c@<int> * 10 + legacy::c@<long>; }\n",
    ),
    moves(
        "variable_partial",
        51,
        "namespace legacy { template <class T> constexpr int c@ = 1; }\n\
         template <class T> constexpr int legacy::c@<T *> = 5;\n\
         int t@() { return legacy::c@<int *> * 10 + legacy::c@<int>; }\n",
    ),
    moves(
        "deduced",
        5,
        "namespace legacy { template <class T> int k@(T) { return 1; } }\n\
         template <> int legacy::k@(int) { return 5; }\n\
         int t@() { return legacy::k@(0); }\n",
    ),
    // Where it is written.
    moves(
        "nested_namespace",
        5,
        "namespace legacy { namespace in { template <class T> struct S@ { int v = 1; }; } }\n\
         template <> struct legacy::in::S@<int> { int v = 5; };\n\
         int t@() { return legacy::in::S@<int>{}.v; }\n",
    ),
    moves(
        "enclosing_namespace",
        5,
        "namespace legacy { namespace in { template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct in::S@<int> { int v = 5; }; }\n\
         int t@() { return legacy::in::S@<int>{}.v; }\n",
    ),
    moves(
        "inline_namespace",
        5,
        "namespace legacy { inline namespace v1 { template <class T> struct S@ { int v = 1; }; } }\n\
         template <> struct legacy::S@<int> { int v = 5; };\n\
         int t@() { return legacy::S@<int>{}.v; }\n",
    ),
    moves(
        "unnamed_namespace",
        5,
        "namespace legacy { namespace { template <class T> struct S@ { int v = 1; }; } }\n\
         template <> struct legacy::S@<int> { int v = 5; };\n\
         int t@() { return legacy::S@<int>{}.v; }\n",
    ),
    moves(
        "linkage_block",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         extern \"C++\" { template <> struct legacy::S@<int> { int v = 5; }; }\n\
         int t@() { return legacy::S@<int>{}.v; }\n",
    ),
    moves(
        "declared_outside_defined_outside",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct legacy::S@<int>;\n\
         template <> struct legacy::S@<int> { int v = 5; };\n\
         int t@() { return legacy::S@<int>{}.v; }\n",
    ),
    moves(
        "declared_inside_defined_outside",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; template <> struct S@<int>; }\n\
         template <> struct legacy::S@<int> { int v = 5; };\n\
         int t@() { return legacy::S@<int>{}.v; }\n",
    ),
    moves(
        "declared_outside_defined_inside",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct legacy::S@<int>;\n\
         namespace legacy { template <> struct S@<int> { int v = 5; }; }\n\
         int t@() { return legacy::S@<int>{}.v; }\n",
    ),
    // Its head needs no write: only the opening of its template moves it.
    moves(
        "through_using_declaration",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         namespace w@ { using legacy::S@; }\n\
         template <> struct w@::S@<int> { int v = 5; };\n\
         int t@() { return legacy::S@<int>{}.v; }\n",
    ),
    moves(
        "through_using_directive",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         namespace w@ { using namespace legacy; }\n\
         template <> struct w@::S@<int> { int v = 5; };\n\
         int t@() { return legacy::S@<int>{}.v; }\n",
    ),
    // What it names.
    moves(
        "moving_argument",
        5,
        "namespace legacy { struct X@ {}; template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct legacy::S@<legacy::X@> { int v = 5; };\n\
         int t@() { return legacy::S@<legacy::X@>{}.v; }\n",
    ),
    moves(
        "local_argument",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         namespace { struct X@ { int v = 5; }; }\n\
         template <> struct legacy::S@<X@> { X@ x; };\n\
         int t@() { return legacy::S@<X@>{}.x.v; }\n",
    ),
    moves(
        "closure_argument",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         namespace { auto l@ = [] { return 1; }; }\n\
         template <> struct legacy::S@<decltype(l@)> { int v = 5; };\n\
         int t@() { return legacy::S@<decltype(l@)>{}.v; }\n",
    ),
    moves(
        "body_names",
        15,
        "namespace legacy { struct X@ { int v = 5; }; inline int h@() { return 5; }\n\
         template <class T> X@ k@(T) { return {1}; } }\n\
         #define H@ h@()\n\
         template <> legacy::X@ legacy::k@<int>(int) { X@ x; return {x.v + H@ + legacy::h@()}; }\n\
         int t@() { return legacy::k@(0).v; }\n",
    ),
    Case {
        name: "read_only_names",
        value: 8,
        text: "#include \"dep/both.h\"\n\
         namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct legacy::S@<legacy::Dep> { Dep d; int v = 6; };\n\
         int t@() { legacy::S@<legacy::Dep> s; return s.v + s.d.v; }\n",
        image: Some(
            "#include \"dep/both.h\"\n\
         namespace acme { template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct acme::S@<legacy::Dep> { ::legacy::Dep d; int v = 6; };\n\
         int t@() { acme::S@<legacy::Dep> s; return s.v + s.d.v; }\n",
        ),
    },
    moves(
        "destination_open",
        7,
        "#include \"dep/dest.h\"\n\
         namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct legacy::S@<int> { int v = 5; };\n\
         int t@() { return legacy::S@<int>{}.v + acme::Dest{}.v; }\n",
    ),
    // Specializations that are members, and members of specializations.
    moves(
        "members",
        1111,
        "namespace legacy { template <class T> struct A@ { int k(); static int s; struct N { int v = 0; };\n\
         enum class E; template <class U> int m(U) { return 0; } };\n\
         template <class T> int A@<T>::k() { return 0; } template <class T> int A@<T>::s = 0; }\n\
         template <> int legacy::A@<int>::k() { return 1; }\n\
         template <> int legacy::A@<int>::s = 10;\n\
         template <> struct legacy::A@<int>::N { int v = 100; };\n\
         template <> enum class legacy::A@<int>::E { e = 0 };\n\
         template <> template <> int legacy::A@<int>::m<int>(int) { return 1000; }\n\
         int t@() { legacy::A@<int> a; return a.k() + a.s + legacy::A@<int>::N{}.v + a.m(0) + int(legacy::A@<int>::E::e); }\n",
    ),
    moves(
        "members_of_specializations",
        13,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct legacy::S@<int> { int f(); static int s; };\n\
         template <class T> struct legacy::S@<T *> { int f(); };\n\
         int legacy::S@<int>::f() { return 5; }\n\
         int legacy::S@<int>::s = 3;\n\
         template <class T> int legacy::S@<T *>::f() { return 5; }\n\
         int t@() { return legacy::S@<int>{}.f() + legacy::S@<int>::s + legacy::S@<int *>{}.f(); }\n",
    ),
    // Beside it.
    moves(
        "instantiations",
        7,
        "namespace legacy { template <class T> struct S@ { int v = 1; };\n\
         template <class T> int k@(T) { return 1; } }\n\
         template <> struct legacy::S@<int> { int v = 5; };\n\
         extern template struct legacy::S@<long>;\n\
         template struct legacy::S@<long>;\n\
         template struct legacy::S@<int>;\n\
         template int legacy::k@<long>(long);\n\
         int t@() { return legacy::S@<int>{}.v + legacy::S@<long>{}.v + legacy::k@(0L); }\n",
    ),
    moves(
        "befriended",
        5,
        "struct Z@; namespace legacy { template <class T> int k@(T &) { return 1; } }\n\
         struct Z@ { friend int legacy::k@<Z@>(Z@ &); private: int v = 5; };\n\
         template <> int legacy::k@<Z@>(Z@ &z) { return z.v; }\n\
         int t@() { Z@ z; return legacy::k@(z); }\n",
    ),
    // Other entities that no opening holds.
    moves(
        "hidden_friend_of_specialization",
        5,
        "namespace legacy { template <class T> struct S@ { int v = 1; }; }\n\
         template <> struct legacy::S@<int> { int v = 5; friend int q@(S@ s) { int z@(int); return s.v; } };\n\
         int t@() { return q@(legacy::S@<int>{}); }\n",
    ),
    moves(
        "block_scope",
        4,
        "namespace legacy { inline int f@() { int g@(int); extern int x@; return 1; }\n\
         struct B@ { int m() { int h@(int); return 1; } };\n\
         inline auto l@ = [] { int j@(int); return 1; }; int o@(); }\n\
         int legacy::o@() { int n@(int); return 1; }\n\
         int t@() { return legacy::f@() + legacy::B@{}.m() + legacy::l@() + legacy::o@(); }\n",
    ),
    moves(
        "block_scope_in_specialization",
        5,
        "namespace legacy { template <class T> int k@(T) { return 1; } }\n\
         template <> int legacy::k@<int>(int) { int g@(int); return 5; }\n\
         int t@() { return legacy::k@(0); }\n",
    ),
    // Declared outside, but redeclaring what an opening holds: these never stopped a run.
    moves(
        "out_of_line",
        18,
        "namespace legacy { struct A@ { struct N; enum class E; int f(); }; int g@(); extern int x@;\n\
         template <class T> struct G@ { int v; G@(T); }; G@(const char *) -> G@<int>;\n\
         template <class T> G@<T>::G@(T) : v(3) {} }\n\
         struct legacy::A@::N { int v = 5; };\n\
         enum class legacy::A@::E { e = 1 };\n\
         int legacy::A@::f() { return 2; }\n\
         int legacy::g@() { return 3; }\n\
         int legacy::x@ = 4;\n\
         struct F@ { friend int legacy::g@(); };\n\
         int t@() { return legacy::A@::N{}.v + int(legacy::A@::E::e) + legacy::A@{}.f() + legacy::g@() + legacy::x@ + legacy::G@(1).v; }\n",
    ),
];

const CONCEPT: Case = moves(
    "constrained",
    5,
    "namespace legacy { template <class T> concept I@ = sizeof(T) > 1; template <class T> struct S@ { int v = 1; }; }\n\
     template <legacy::I@ T> struct legacy::S@<T> { int v = 5; };\n\
     int t@() { return legacy::S@<int>{}.v; }\n",
);

#[test]
fn wp577_every_form_moves_with_its_template() {
    let mut cases: Vec<&Case> = FORMS.iter().collect();
    all_modes("forms-17", &cases, HEADERS, &["c++17"], FORMS_MOVED);
    cases.push(&CONCEPT);
    all_modes("forms", &cases, HEADERS, &["c++20", "c++23"], FORMS_MOVED + CONCEPT_MOVED);
}

/// Runs one program at every standard in every mode. It ends with `result` before and
/// after; `image` and the `(movers, stayers)` are the image's `m.cpp` and its census.
fn held(
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    result: i32,
    image: &str,
    counts: (u64, u64),
) {
    let files: Vec<_> = files.iter().map(|&(p, t)| (p.to_owned(), t.to_owned())).collect();
    for standard in STANDARDS {
        for options in LADDERS {
            let ran = migrated(tag, &files, policy, result, (standard, options));
            assert_eq!(ran.image["m.cpp"], image, "{tag} {standard} {options:?}");
            assert_eq!(ran.counts, counts, "{tag} {standard} {options:?}");
        }
    }
}

/// A pinned template keeps its specialization, and the opening does not name what stays:
/// `free` is the one mover, in the opening that also declares the template.
#[test]
fn wp577_a_specialization_stays_with_its_template() {
    let source = "namespace legacy { template <class T> struct S { int v = 1; }; int free(); }\n\
                  template <> struct legacy::S<int> { int v = 5; friend int q(S s) { return s.v; } };\n\
                  int main() { return q(legacy::S<int>{}); }\n";
    let image = "namespace acme { } namespace legacy { template <class T> struct S { int v = 1; }; } namespace acme { int free(); }\n\
                 template <> struct legacy::S<int> { int v = 5; friend int q(S s) { return s.v; } };\n\
                 int main() { return q(legacy::S<int>{}); }\n";
    held("pinned", &[("m.cpp", source)], "stay legacy::S\n", 5, image, (1, 3));
}

/// The names in the body of a specialization that moves away from what they name.
#[test]
fn wp577_a_moving_specialization_names_what_stays() {
    let source = "namespace legacy { inline int h() { return 5; } template <class T> struct S { int v = 1; }; }\n\
                  template <> struct legacy::S<int> { int g() { return h(); } };\n\
                  int main() { return legacy::S<int>{}.g(); }\n";
    let image = "namespace acme { } namespace legacy { inline int h() { return 5; } } namespace acme { template <class T> struct S { int v = 1; }; }\n\
                 template <> struct acme::S<int> { int g() { return ::legacy::h(); } };\n\
                 int main() { return acme::S<int>{}.g(); }\n";
    held("body", &[("m.cpp", source)], "stay legacy::h\n", 5, image, (2, 1));
}

/// Owned code specializes a read-only template: nothing of it is respelled.
#[test]
fn wp577_a_specialization_of_a_read_only_template_stays() {
    let source = "#include \"dep/d.h\"\nnamespace legacy { int free(); }\n\
                  template <> struct legacy::S<int> { int v = 5; };\n\
                  int main() { return legacy::S<int>{}.v; }\n";
    let image = source.replacen("legacy { int free", "acme { int free", 1);
    let dep = "#pragma once\nnamespace legacy { template <class T> struct S { int v = 1; }; }\n\
               namespace acme { struct D {}; }\n";
    held("read-only", &[("m.cpp", source), ("dep/d.h", dep)], "", 5, &image, (1, 0));
}

/// The template in one owned file, its specializations in two others.
#[test]
fn wp577_specializations_in_other_files_than_the_template() {
    let files = [
        ("t.h", "#pragma once\nnamespace legacy { template <class T> struct S { int v = 1; }; }\n"),
        (
            "a.h",
            "#pragma once\n#include \"t.h\"\ntemplate <> struct legacy::S<int> { int v = 5; };\n",
        ),
        (
            "b.h",
            "#pragma once\n#include \"t.h\"\ntemplate <class T> struct legacy::S<T *> { int v = 6; };\n",
        ),
        ("a.cpp", "#include \"a.h\"\nint fa() { return legacy::S<int>{}.v; }\n"),
        ("b.cpp", "#include \"b.h\"\nint fb() { return legacy::S<int *>{}.v; }\n"),
        (
            "m.cpp",
            "#include \"t.h\"\nint fa(); int fb();\nint main() { return fa() * 10 + fb() + legacy::S<char>{}.v; }\n",
        ),
    ];
    let image = files[5].1.replace("legacy", "acme");
    held("files", &files, "", 57, &image, (3, 0));
}

/// Two units specialize a header's template, one in an opening and one outside: only the
/// second has a mover that no opening holds.
#[test]
fn wp577_one_of_two_units_specializes_a_headers_template_outside() {
    let files = [
        ("h.h", "namespace legacy { template<class T> struct H{ static int v(){return 1;} }; }\n"),
        (
            "m.cpp",
            "#include \"h.h\"\nnamespace legacy { template<> struct H<int>{ static int v(){return 2;} }; }\n\
             int g(); int main(){return legacy::H<int>::v()*10+g();}\n",
        ),
        (
            "b.cpp",
            "#include \"h.h\"\nstruct Z{}; template<> struct legacy::H<Z>{ static int v(){return 3;} };\n\
             int g(){return legacy::H<Z>::v();}\n",
        ),
    ]
    .map(|(path, text)| (path.to_owned(), text.to_owned()));
    for standard in STANDARDS {
        for options in LADDERS {
            let ran = migrated("two-units", &files, "", 23, (standard, options));
            for (path, text) in &files {
                assert_eq!(ran.image[path], text.replace("legacy", "acme"), "{path} {standard}");
            }
            assert_eq!(ran.counts, (3, 0), "{standard} {options:?}");
        }
    }
}

/// An opening names what it moves and nothing else, wherever it is declared: not a unit
/// that stays, what only its body or its specialization declares, a block's
/// using-declaration, an entity of another namespace, or a specialization that another
/// opening holds.
#[test]
fn wp577_an_opening_names_only_what_it_moves() {
    let source = "namespace other { inline int g() { return 1; } inline int o() { int p(int); extern int q; return 2; } }\n\
                  namespace legacy {\n\
                  inline int h() { return 3; }\n\
                  inline int stays() { int stays_too(int); extern int stays_as_well; return 4; }\n\
                  template <class T> struct R { int v = 1; };\n\
                  template <class T> struct S { int v = 1; };\n\
                  inline int f() { using other::g; using legacy::h; int block(int); extern int local; return g() + h(); }\n\
                  }\n\
                  template <> struct legacy::R<int> { int v = 5; };\n\
                  template <> struct legacy::S<int> { int v = 6; };\n\
                  template struct legacy::S<char>;\n\
                  namespace legacy { template <> struct S<long> { int v = 7; }; }\n\
                  int main() { extern int global; int also(int);\n\
                  return other::o() + legacy::stays() + legacy::f() + legacy::R<int>{}.v + legacy::S<int>{}.v + legacy::S<long>{}.v; }\n";
    let policy = "stay legacy::h\nstay legacy::stays\nstay legacy::R\n";
    let opening = source.find("legacy {").unwrap() as u64;
    let files = [("m.cpp".to_owned(), source.to_owned())];
    for standard in STANDARDS {
        for options in LADDERS {
            let ran = migrated("named", &files, policy, 28, (standard, options));
            assert_eq!(
                ran.named_at(opening),
                [
                    "legacy::S",
                    "legacy::S<int>",
                    "legacy::block(int)",
                    "legacy::f()",
                    "legacy::local"
                ],
                "{standard} {options:?}"
            );
            let head = source.find("legacy::S<int> {").unwrap() as u64;
            assert_eq!(
                ran.named_at(head),
                ["legacy::S", "legacy::S<int>"],
                "{standard} {options:?}"
            );
            let second = source.rfind("legacy { template <> struct S<long>").unwrap() as u64;
            assert_eq!(ran.named_at(second), ["legacy::S<long>"], "{standard} {options:?}");
            assert_eq!(ran.counts, (6, 6), "{standard} {options:?}");
        }
    }
}

/// The names in a specialization's body are looked up from its template's namespace, as
/// they are when it is written inside. `sub` is a namespace of both sides here.
#[test]
fn wp577_a_directive_in_the_body_is_read_from_the_templates_side() {
    let inside = "namespace legacy { namespace sub { inline int h() { return 5; } struct X {}; } template <class T> struct S { int v = 1; }; struct U {}; }\n\
                  namespace legacy { template <> struct S<int> { int g() { using namespace sub; return h(); } }; }\n\
                  int main() { return legacy::S<int>{}.g(); }\n";
    let outside = inside
        .replace(
            "namespace legacy { template <> struct S<int>",
            "template <> struct legacy::S<int>",
        )
        .replace("return h(); } }; }", "return h(); } };");
    for (tag, source) in [("directive-inside", inside), ("directive-outside", &outside)] {
        let files = [("m.cpp".to_owned(), source.to_owned())];
        for standard in STANDARDS {
            for (options, counts) in LADDERS.into_iter().zip([(2, 3), (4, 1)]) {
                let ran = migrated(tag, &files, "stay legacy::sub::h\n", 5, (standard, options));
                assert_eq!(ran.counts, counts, "{tag} {standard} {options:?}");
            }
        }
    }
}

/// A name in the body that cannot be respelled (the alias finds a namespace of both
/// sides) pins the specialization, and its template with it. The ladders move the rest,
/// which the body goes on finding.
/// A known limit: the ordinary mode gives the file up, as it does for a function defined
/// out of line with this body. Written inside the opening, the same body is no problem.
#[test]
fn wp577_a_name_that_cannot_be_written_pins_the_specialization() {
    let source = "namespace legacy { namespace sub { inline int h() { return 5; } struct X { int v = 3; }; } inline int h2() { return 2; } struct U { int v = 4; }; }\n\
                  namespace legacy { template <class T> struct S { int v = 7; }; }\n\
                  template <> struct legacy::S<int> { int g() { namespace q = sub; return q::h() * 10; } int k() { return U{}.v + h2(); } sub::X x; };\n\
                  int main() { return legacy::S<int>{}.g() + legacy::S<int>{}.k() + legacy::S<int>{}.x.v + legacy::S<long>{}.v + legacy::sub::h() + legacy::h2() + legacy::U{}.v + legacy::sub::X{}.v; }\n";
    let files = [("m.cpp".to_owned(), source.to_owned())];
    for standard in STANDARDS {
        for (options, counts) in LADDERS.into_iter().zip([(0, 6), (3, 3)]) {
            let ran =
                migrated("alias-body", &files, "stay legacy::sub::h\n", 80, (standard, options));
            assert_eq!(ran.counts, counts, "{standard} {options:?}");
            assert!(ran.image["m.cpp"].contains("template <> struct legacy::S<int>"));
        }
    }
}

/// A lambda in a specialization written outside: the unit that holds its text is the
/// specialization (WP-569), and the side of that unit is its template's. A name in the
/// lambda that cannot be written after the move pins the two and nothing else; with a name
/// that can be written, all move. The closure of a variable's initializer belongs to the
/// namespace, that of a member function's body to the class.
#[test]
fn wp577_a_lambda_in_a_specialization_outside_is_held_by_it() {
    let dep = "#pragma once\nnamespace legacy { struct B { static constexpr int k() { return 4; } }; struct S : B {}; }\n#define DEPK() B::k()\n";
    let program = |plain: &str, generic: &str| {
        format!(
            "#include \"dep/dep.h\"\n\
             namespace legacy {{ template <class T> inline int v = 1; template <class T> struct V {{ static int k() {{ return 1; }} }}; }}\n\
             template <> inline int legacy::v<int> = [] {{ return {plain}; }}();\n\
             template <class T> inline int legacy::v<T *> = [] {{ return {plain}; }}();\n\
             template <> struct legacy::V<int> {{ static int k() {{ return [](auto *p) {{ return {generic}; }}(static_cast<S *>(nullptr)); }} }};\n\
             template <class T> struct legacy::V<T *> {{ static int k() {{ return [](auto *p) {{ return {generic}; }}(static_cast<S *>(nullptr)); }} }};\n\
             namespace legacy {{ int free() {{ return 4; }} }}\n\
             int main() {{ return legacy::v<int> + legacy::v<int *> + legacy::v<long> + legacy::V<int>::k() + legacy::V<int *>::k() + legacy::V<long>::k() + legacy::free(); }}\n"
        )
    };
    let files = |source| [("dep/dep.h", dep), ("m.cpp", source)];
    let pinned = program("DEPK()", "p->B::k()");
    let image = pinned
        .replace("namespace legacy { int free", "namespace acme { int free")
        .replace("legacy::free", "acme::free");
    held("lambda-pin", &files(&pinned), "", 22, &image, (1, 6));
    let free = program("S::k()", "p->k()");
    let image = free.replace("legacy", "acme").replace("S::k()", "::legacy::S::k()");
    let image = image.replace("<S *>", "<::legacy::S *>");
    held("lambda", &files(&free), "", 22, &image, (7, 0));
}

/// An explicit instantiation written outside is no unit of its own, and what it holds is
/// read from file scope, as before this change: the parameter's name is written in full.
#[test]
fn wp577_an_explicit_instantiation_is_read_from_file_scope() {
    let source = "namespace legacy { struct X { int v = 5; }; template <class T> int k(T t) { return t.v; } }\n\
                  template int legacy::k(X);\n\
                  int main() { return legacy::k(legacy::X{}); }\n";
    let image = source.replace("legacy::k(X)", "acme::k(::acme::X)").replace("legacy", "acme");
    held("instantiation", &[("m.cpp", source)], "", 5, &image, (2, 0));
}

/// A known limit, with or without a specialization: a namespace alias at file scope keeps
/// everything in place.
#[test]
fn wp577_known_limit_a_namespace_alias_at_file_scope_keeps_everything() {
    let plain = "namespace legacy { int f(); }\nnamespace L = legacy;\nint L::f() { return 5; }\nint main() { return L::f(); }\n";
    held("alias", &[("m.cpp", plain)], "", 5, plain, (0, 1));
    let class = "namespace legacy { template <class T> struct S { int v = 1; }; }\nnamespace L = legacy;\n\
                 template <> struct L::S<int> { int v = 5; };\nint main() { return L::S<int>{}.v; }\n";
    held("alias-class", &[("m.cpp", class)], "", 5, class, (0, 2));
}

/// A known limit of the site ladders, no specialization in it: `legacy::Q` meets the
/// target's `Q`, its pin takes back the wrap of `legacy::M` that the policy asked for,
/// and the check of the final writes stops the run before it publishes `M` moved.
#[test]
fn wp577_known_limit_a_pin_beside_a_policy_stay_stops_the_ladders() {
    let source = "namespace acme { struct Q { int n = 0; }; }\n\
                  namespace legacy { struct M; struct N; struct Q { int n = 5; }; }\n\
                  int main() { return legacy::Q{}.n; }\n";
    for standard in STANDARDS {
        let files = [("m.cpp".to_owned(), source.to_owned())];
        let ordinary = migrated("clash", &files, "stay legacy::M\n", 5, (standard, LADDERS[0]));
        assert_eq!((ordinary.image["m.cpp"].as_str(), ordinary.counts), (source, (0, 3)));
        let root = test_root(&format!("wp577-clash-stop-{standard}"));
        let (code, _, err) = run(&root, &files, "stay legacy::M\n", (standard, LADDERS[1]));
        assert_eq!(code, 3, "{err}");
        assert!(err.contains("2 reported movers, 1 covered by final writes"), "{err}");
        assert!(!root.join("final.patch").exists());
    }
}

/// What a template's body declares at block scope moves with the template, and the census
/// of every mode counts it so. It has no digest unit, so the ladders once listed it as a
/// stayer with no reason.
#[test]
fn wp577_what_a_template_body_declares_is_counted_where_it_goes() {
    let source = "namespace legacy { template <class T> int p(T) { int i(int); extern int v; return 5; }\n\
                  template <class T> struct S { int p() { int j(int); return 6; } }; }\n\
                  int main() { return legacy::p(0) * 10 + legacy::S<int>{}.p(); }\n";
    let image = source.replace("legacy", "acme");
    held("template-body", &[("m.cpp", source)], "", 56, &image, (5, 0));
}

/// A known stop, older than this change (WP-646): a template that stays declares a
/// function at block scope that nothing else declares, and another unit moves.
#[test]
fn wp577_known_limit_a_template_body_that_stays_stops_the_run() {
    let source = "namespace legacy { template <class T> int q(T) { int i(int); return 6; } }\n\
                  int main() { return 0; }\n";
    let other = "namespace legacy { int other() { return 3; } }\n";
    let files = [("m.cpp", source), ("b.cpp", other)].map(|(p, t)| (p.to_owned(), t.to_owned()));
    for standard in STANDARDS {
        for (mode, options) in LADDERS.into_iter().enumerate() {
            let root = test_root(&format!("wp577-body-stays-{mode}-{standard}"));
            let (code, out, err) = run(&root, &files, "stay legacy::q\n", (standard, options));
            assert_eq!(code, 3, "{standard} {options:?}: {out}\n{err}");
            assert!(err.contains("declared: no unit"), "{err}");
        }
    }
}

/// A known stop, with or without a specialization (WP-640): the body of a class written
/// outside its namespace first declares another class, `legacy::Y`, which has no unit.
#[test]
fn wp577_known_limit_a_class_first_declared_in_a_body_outside_stops_the_run() {
    let member = "namespace legacy { struct A { struct N; }; }\nstruct legacy::A::N { struct Y *p; int v = 5; };\n\
                  int main() { return legacy::A::N{}.v; }\n";
    let specialization = "namespace legacy { template <class T> struct S { int v = 1; }; }\n\
                          template <> struct legacy::S<int> { struct Y *p; int v = 5; };\n\
                          int main() { return legacy::S<int>{}.v; }\n";
    for (tag, source) in [("member", member), ("specialization", specialization)] {
        for standard in STANDARDS {
            for (mode, options) in LADDERS.into_iter().enumerate() {
                let root = test_root(&format!("wp577-elaborated-{tag}-{mode}-{standard}"));
                let files = [("m.cpp".to_owned(), source.to_owned())];
                let (code, out, err) = run(&root, &files, "", (standard, options));
                assert_eq!(code, 1, "{out}\n{err}");
                assert!(err.contains("unit_unknown: unit legacy::Y"), "{err}");
                if mode == 0 {
                    assert_eq!(runs(&root.join("src"), &units(&files), standard), [5; 2]);
                }
            }
        }
    }
}
