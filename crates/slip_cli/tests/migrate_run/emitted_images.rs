//! What the comparison of the emitted code adds to a ladder run
//! (`spec/landed/migrate/WP-713.md`). In the first two tests no name of the
//! image selects anything else: verify accepts it, and the ordinary mode,
//! which has no comparison, publishes it.

use super::built::{gcc, with_linker};
use super::wp438_judge::{run_configured, run_text};
use super::wp463_ladders::rows;
use super::wp584_compilers::{code_at, published};
use super::*;

const LADDERS: [&str; 2] = ["--site-ladders", "--judged-control"];
const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const SAID: &str = "the compiler emits something else";
/// No program of this name exists.
const ABSENT: &str = "/nowhere/bin/clang++-19";

/// The compiler of the database and how to build with it.
struct Compiler {
    name: &'static str,
    path: PathBuf,
    build: Box<dyn Fn() -> std::process::Command>,
}

fn clang() -> Compiler {
    let path = oracle::oracle().as_command_word().to_owned();
    Compiler { name: "clang", path, build: Box::new(|| oracle::oracle().link()) }
}

/// GCC 14, which the gate has, and GCC 13 where it is installed.
fn gccs(what: &str) -> Vec<Compiler> {
    let of = |name, gcc: oracle::Subject| Compiler {
        name,
        path: gcc.path().to_owned(),
        build: Box::new(move || with_linker(&gcc)),
    };
    let old = oracle::find_subject(&["g++-13"]).map(|gcc| of("gcc-13", gcc));
    old.into_iter().chain(gcc(what).map(|gcc| of("gcc-14", gcc))).collect()
}

/// Sets the first word of every command.
fn compiled_by(db: &Path, compiler: &str) {
    let own = format!("[\"{}\"", oracle::oracle().as_command_word().display());
    let raw = fs::read_to_string(db).unwrap();
    assert!(raw.contains(&own), "{raw}");
    fs::write(db, raw.replace(&own, &format!("[\"{compiler}\""))).unwrap();
}

struct Program<'a> {
    tag: &'a str,
    dep: &'a str,
    main: &'a str,
}

impl Program<'_> {
    /// A run whose database names `compiler`. `mode` is empty for the
    /// ordinary mode.
    fn run(&self, compiler: &Compiler, standard: &str, mode: &str) -> Ran {
        let at = format!("wp713-{}-{}-{standard}{mode}", self.tag, compiler.name);
        let root = test_root(&at);
        let options: &[&str] = if mode.is_empty() { &[] } else { &[mode] };
        let extra = [("dep/dep.h", self.dep)];
        let main = format!("#include \"dep/dep.h\"\n{}", self.main);
        let summary = run_configured(&root, "40", &main, "", &extra, options, |db| {
            compiled_by(db, compiler.path.to_str().unwrap());
            let raw = fs::read_to_string(db).unwrap();
            fs::write(db, raw.replace("c++20", standard)).unwrap();
        });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let said = fs::read_to_string(root.join("summary.json")).unwrap();
        Ran { at, root, summary, patch, said }
    }
}

struct Ran {
    at: String,
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
    said: String,
}

impl Ran {
    /// The program is published, and returns `values` before and after.
    fn published(&self, compiler: &Compiler, standard: &str, values: [i32; 2]) {
        let at = format!("{}, built by {}", self.at, compiler.name);
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"), "{at}");
        assert!(self.patch.contains("namespace acme"), "{at}: {}", self.patch);
        let files = [self.root.join("src/m.cpp"), published(&self.root)];
        for (file, value) in files.iter().zip(values) {
            let code = code_at(standard, &self.root, (compiler.build)(), file);
            assert_eq!(code, Some(value), "{at}: {}", file.display());
        }
    }

    /// Nothing is published, and the comparison is named as the reason.
    fn refused(&self, mode: &str) {
        let stop = if mode == "--judged-control" { "rejected" } else { "reader_not_accepted" };
        assert_eq!(get_str(&self.summary, "stop_reason"), Some(stop), "{}", self.at);
        assert_eq!(self.patch, "", "{}", self.at);
        assert!(self.said.contains(SAID), "{}: {}", self.at, self.said);
    }
}

/// §1: a wrong image that every record of names and types calls equal. The
/// class moves, and an overload beside it in its new namespace makes the
/// compiler instantiate one of two templates earlier: their variables are
/// initialised in the other order. Both compilers build the wrong value.
#[test]
fn wp713_an_image_that_changes_the_start_up_order_is_refused() {
    let common = "
template <class T, class U> struct second { using type = U; };
template <class T> T &&value();
template <bool B> struct holds { using type = int; };
inline int n = 7;
template <class T> struct S { static int v; };
template <class T> int S<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> int vt = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> auto touch() { return &vt<T>; }
template <class T> struct Other { };
int hit(...);
int hit(const Other<int> &);
";
    let member = "template <class T> struct K {
  static constexpr int *p = &S<typename second<T, long>::type>::v;
  char c[p ? 1 : 2];
};
";
    let variable = "template <class T> struct K {
  char c[sizeof(touch<typename second<T, long>::type>())];
};
";
    let declared = "namespace acme { int hit(const K<int> &); }\n";
    let defined = "namespace acme { inline constexpr int hit(const K<int> &) { return 1; } }\n";
    let found = "template <class T> auto q(T) -> holds<(requires (T t) { hit(t); })>;
template <class T> concept C = requires (T t) { q(t); };
";
    let size = "template <class U> constexpr int size = sizeof(hit(value<U>()));
struct M { M(); template <class U> requires (size<U> == 77) M(const U &); };
template <class T> concept C = !requires (T t) { M(t); };
";
    let class = "namespace legacy { struct E { int v; }; }\n";
    let check = "static_assert(C<legacy::E>);\n";
    let plain = "inline int q = sizeof(hit(legacy::E{}));\n";
    let of_member = "int *a = &S<int>::v;\nint *b = &S<long>::v;\n";
    let of_variable = "int *a = &vt<int>;\nint *b = &vt<long>;\n";
    let last = "int z = sizeof(K<int>);\nint main() { return n; }\n";
    let programs = [
        ("constructor", [member, size, declared], [check, of_member]),
        ("plain-call", [member, "", declared], [plain, of_member]),
        ("return-member", [member, found, defined], [check, of_member]),
        ("return-variable", [variable, found, defined], [check, of_variable]),
    ];
    let mut compilers = gccs("the order at start-up");
    compilers.push(clang());
    for (tag, dep, main) in programs {
        let dep = format!("#pragma once\n{common}{}", dep.concat());
        let main = format!("{class}{}{last}", main.concat());
        let program = Program { tag, dep: &dep, main: &main };
        for compiler in &compilers {
            for standard in STANDARDS {
                // KNOWN WRONG: a run without ladders has no comparison.
                let ran = program.run(compiler, standard, "");
                ran.published(compiler, standard, [7, 50]);
                for mode in LADDERS {
                    program.run(compiler, standard, mode).refused(mode);
                }
            }
        }
    }
}

/// §1 and §5: GCC accepts the operand of `alignof` that Clang refuses, and
/// goes on to `hit(t)`, so only GCC instantiates `S<int>` earlier in the
/// image. The compiler of the database decides: with GCC the image is
/// refused, with Clang it is published and keeps its value there.
#[test]
fn wp713_the_compiler_of_the_database_decides() {
    let dep = "#pragma once
inline int n = 7;
template <class T> struct S { static int v; };
template <class T> int S<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&S<T>::v ? 1 : 2]; };
template <class T> struct Id { using type = T; };
namespace acme { int hit(const K<int> &); }
template <class T> concept C =
    requires (T t) { alignof(typename Id<int(T)>::type); hit(t); };
";
    let main = "namespace legacy { struct E { int v; }; }
bool q = C<legacy::E>;
int *b = &S<long>::v;
int *a = &S<int>::v;
int main() { return n; }
";
    let program = Program { tag: "goes-on", dep, main };
    let gccs = gccs("a requirement that only GCC accepts");
    for standard in STANDARDS {
        for gcc in &gccs {
            for mode in LADDERS {
                program.run(gcc, standard, mode).refused(mode);
            }
            // KNOWN WRONG: a run without ladders has no comparison.
            program.run(gcc, standard, "").published(gcc, standard, [7, 50]);
        }
        for mode in LADDERS {
            let ran = program.run(&clang(), standard, mode);
            ran.published(&clang(), standard, [7, 7]);
            // The limit that §5 states: GCC builds another program of it.
            for gcc in &gccs {
                ran.published(gcc, standard, [7, 50]);
            }
        }
    }
}

const RIGHT: &str = "namespace legacy { struct E { int v; }; }
int main() { return legacy::E{7}.v; }
";

/// What a run left behind: its exit code, output, patch and summary.
struct Left {
    code: i32,
    said: String,
    patch: String,
    summary: Option<Value>,
}

impl Left {
    fn summary(&self) -> &Value {
        self.summary.as_ref().unwrap_or_else(|| panic!("no summary: {}", self.said))
    }
}

/// A ladder run with a database that names [`ABSENT`].
fn absent(tag: &str, limit: &str, main: &str, dep: &str, options: &[&str]) -> Left {
    let root = test_root(&format!("wp713-absent-{tag}"));
    let extra = [("dep/dep.h", dep)];
    let options = [&["--site-ladders"], options].concat();
    let options = (&options[..], "c++20");
    let configure = |db: &Path| compiled_by(db, ABSENT);
    let (code, said) = run_text(&root, limit, main, "", &extra, options, configure);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let summary = fs::read(root.join("summary.json")).ok();
    Left { code, said, patch, summary: summary.map(|s| json::parse(&s).unwrap()) }
}

/// §5 and §6: a command whose compiler is not on the machine ends the run
/// before its work, unless the operator names another program or allows it.
#[test]
fn wp713_a_compiler_that_is_not_there_is_named_or_allowed() {
    let clang = oracle::oracle().as_command_word().display();
    let named = format!("{ABSENT}={clang}");
    let allowed = format!("--allow-not-compiled={ABSENT}");

    let left = absent("neither", "5", RIGHT, "", &[]);
    assert_eq!((left.code, left.patch.as_str()), (3, ""), "{}", left.said);
    assert!(left.summary.is_none() && left.said.contains(ABSENT), "{}", left.said);

    let left = absent("named", "5", RIGHT, "", &["--compiler", &named]);
    assert_eq!(left.code, 0, "{}", left.said);
    assert!(left.patch.contains("namespace acme"), "{}", left.said);
    assert!(!left.patch.contains("NOT COMPILED"), "{}", left.patch);
    let summary = left.summary();
    let [reader] = rows(summary, "emitted") else { panic!("{summary:?}") };
    assert_eq!(get_str(reader, "result"), Some("equal"), "{reader:?}");
    assert!(rows(summary, "not_compiled").is_empty(), "{summary:?}");

    let left = absent("allowed", "5", RIGHT, "", &[&allowed]);
    assert_eq!(left.code, 4, "{}", left.said);
    let line = format!("NOT COMPILED: 1 commands, {ABSENT}");
    assert!(left.patch.starts_with(&format!("{line}\n")), "{}", left.patch);
    assert!(left.patch.contains("namespace acme") && left.said.contains(&line), "{}", left.said);
    let summary = left.summary();
    let [reader] = rows(summary, "emitted") else { panic!("{summary:?}") };
    assert_eq!(get_str(reader, "result"), Some("not compiled"), "{reader:?}");
    let listed = [Value::Str(line)];
    assert_eq!(rows(summary, "not_compiled"), listed, "{summary:?}");

    // It says nothing for a reader that verify does not accept: the class
    // moves to where another function fits better.
    let dep = "namespace acme { template <class T> int hook(T, int) { return 50; } }\n";
    let refused = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; template <class T> int hook(T, long) { return 7; }
template <class T> int call(T t) { return hook(t, 0); } }
int main() { return legacy::call(legacy::E{0}); }
";
    let left = absent("refused", "5", refused, dep, &[&allowed]);
    assert_eq!((left.code, left.patch.as_str()), (0, ""), "{}", left.said);
}

/// §1 and §4: a compiler that fails is no `equal`. Nothing is published, not
/// even without a round of ladders, and the reason names the compiler.
#[test]
fn wp713_a_compiler_that_fails_accepts_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let root = test_root("wp713-fails");
    let program = root.join("c++");
    let clang = oracle::oracle().as_command_word().display();
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in *' -S '*|*' -c '*) echo 'error: out of luck' >&2; exit 1;; esac\n\
         exec {clang} \"$@\"\n"
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let named = format!("{ABSENT}={}", program.display());
    for (tag, limit) in [("rounds", "5"), ("no-rounds", "0")] {
        let left = absent(tag, limit, RIGHT, "", &["--compiler", &named]);
        assert_eq!(left.patch, "", "{tag}: {}", left.said);
        let summary = format!("{:?}", left.summary());
        assert!(summary.contains("out of luck"), "{tag}: {summary}");
    }
}

/// §2: the names of a command are those of its own parse. `a` moves in the
/// one command and is another function in the other, which stays.
#[test]
fn wp713_each_command_has_its_own_names() {
    let dep = "#pragma once
#ifdef NDEBUG
namespace legacy { inline int a() { return 7; } }
#endif
";
    let main = "#include \"dep/dep.h\"
#ifdef NDEBUG
int main() { return legacy::a(); }
#else
namespace legacy { int a() { return 7; } int b() { return a(); } }
int main() { return legacy::b(); }
#endif
";
    for mode in LADDERS {
        let root = test_root(&format!("wp713-own-names{mode}"));
        let extra = [("dep/dep.h", dep)];
        let summary = run_configured(&root, "40", main, "", &extra, &[mode], |db| {
            let raw = fs::read_to_string(db).unwrap();
            let one = raw.trim().trim_start_matches('[').trim_end_matches(']').trim();
            let other = one.replace("\"-c\"", "\"-DNDEBUG\", \"-c\"");
            fs::write(db, format!("[{one},\n{other}]\n")).unwrap();
        });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert!(patch.contains("namespace acme"), "{mode}: {summary:?}");
        if mode == "--site-ladders" {
            let readers = rows(&summary, "emitted");
            let equal = |r: &&Value| get_str(r, "result") == Some("equal");
            assert_eq!(readers.iter().filter(equal).count(), 2, "{summary:?}");
            // `a`, `b` and `main`, and `main` with `a`.
            let moved: Vec<_> = readers.iter().map(|r| get_u64(r, "moved_entities")).collect();
            assert!(moved.contains(&Some(0)) && moved.len() == 2, "{readers:?}");
        }
    }
}
