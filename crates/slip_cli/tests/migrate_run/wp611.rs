//! Known wrong publications beside the rule that every body is in a
//! compared unit (`docs/wp/WP-611.md` "Publication").
//!
//! `slip verify` accepts none of these images. The one row of each is
//! `indeterminate` or `derived_indeterminate`, which the gate of
//! `slip migrate run` does not count, so the change is published and the
//! program returns something else. A test here that fails because nothing
//! is published any more has done its work: its programs belong with the
//! ones that must not be published.

use super::*;

/// `f(E{}, 0)` is the template before the move and the function after it.
/// `@` is the name of the program, whose names are all its own.
const HEAD: &str = "\
namespace acme::@ { struct E { }; template<class T> char f(const T&, ...); }
namespace legacy::@ { int f(const acme::@::E&, int); inline int other() { return 1; } }
namespace @ {
using acme::@::E;
";

/// A class template that holds an object of type `X` where `Y` is true.
const HOLDER: &str = "\
int out = 50;
struct Z { ~Z() { out = 7; } };
template<class T, class X, bool Y = sizeof(f(T{}, 0)) COND 1> struct K {
    alignas(X) char b[sizeof(X)];
    static void go(X*) { }
};
template<class T, class X> struct K<T, X, true> { X x; static void go(X* p) { delete p; } };
";

struct Program {
    name: String,
    text: String,
    before: i32,
    after: i32,
}

/// Publishes the programs as one migration, one file each, and compares
/// what each returns before and after.
fn published(tag: &str, standard: &str, programs: &[Program]) {
    let root = test_root(&format!("wp611-{tag}-{}", &standard[3..]));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let files: Vec<String> = programs.iter().map(|p| format!("{}.cpp", p.name)).collect();
    for (p, file) in programs.iter().zip(&files) {
        let text = format!("{HEAD}{}\n}}\nint main() {{ return @::g(); }}\n", p.text);
        fs::write(src.join(file), text.replace('@', &p.name)).unwrap();
    }
    let names: Vec<&str> = files.iter().map(String::as_str).collect();
    let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &names, standard);
    let vfs = root.join("vfs.json");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", db),
        ("--owned", src.clone()),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--vfs", vfs.clone()),
        ("--relative-to", src.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    for (p, file) in programs.iter().zip(&files) {
        for (image, wanted) in [(None, p.before), (Some(&vfs), p.after)] {
            let exe = root.join("a.out");
            let mut clang = oracle::oracle().link();
            clang.arg(format!("-std={standard}")).arg("-w");
            if let Some(vfs) = image {
                clang.arg("-ivfsoverlay").arg(vfs);
            }
            let built = clang.arg(src.join(file)).arg("-o").arg(&exe).output().unwrap();
            let errors = String::from_utf8_lossy(&built.stderr);
            assert!(built.status.success(), "{}: {errors}", p.name);
            let code = proc::program(&exe).status().unwrap().code();
            assert_eq!(code, Some(wanted), "{}, published: {}", p.name, image.is_some());
        }
    }
}

/// A local class with `~L() = default` whose exception specification
/// nothing asks for makes its function indeterminate, and a one-sided use
/// of the destructor is named by no expression of the function.
#[test]
fn wp611_known_wrong_defaulted_destructor() {
    let mut programs = Vec::new();
    for (cond, side, before, after) in [("==", "pre", 7, 50), ("!=", "post", 50, 7)] {
        for (name, uses) in [
            ("dtor", "{ K<E, L> k; } return out;"),
            ("dtor_delete", "K<E, L>::go(new L); return out;"),
            ("dtor_static", "static K<E, L> k; return 50;"),
        ] {
            let head = HOLDER.replace("COND", cond);
            let head = if name == "dtor_static" {
                format!("extern \"C\" void _exit(int);\n{head}").replace("out = 7;", "_exit(7);")
            } else {
                head
            };
            programs.push(Program {
                name: format!("{name}_{side}"),
                text: format!("{head}int g() {{ struct L {{ Z z; ~L() = default; }}; {uses} }}"),
                before,
                after,
            });
        }
    }
    programs.push(Program {
        name: "dtor_template".to_owned(),
        text: "struct Z { ~Z() { } };\ntemplate<class T> int h(T) {\n    \
               struct L { Z z; ~L() = default; };\n    L* p = nullptr;\n    \
               return p == nullptr && sizeof(f(T{}, 0)) == 1 ? 7 : 50;\n}\n\
               int g() { return h(E{}); }"
            .to_owned(),
        before: 7,
        after: 50,
    });
    for standard in ["c++17", "c++23"] {
        published("destructor", standard, &programs);
    }
}

/// A lambda where its closure's owner has no numbering: a base, a
/// parameter's type, an alignment, an enumerator and its underlying type.
/// What declares it is indeterminate.
#[test]
fn wp611_known_wrong_lambda_without_a_number() {
    let asks = "[](int) { return sizeof(f(E{}, 0)) == 1 ? 7 : 50; }";
    let programs: Vec<Program> = [
        ("base", format!("struct D : decltype({asks}) {{ }};\nint g() {{ return D{{}}(0); }}")),
        (
            "parameter",
            format!("int r(decltype({asks}) x) {{ return x(0); }}\nint g() {{ return r({{}}); }}"),
        ),
        (
            "alignment",
            format!(
                "struct alignas({asks}(0) == 7 ? 8 : 64) K {{ }};\n\
                 int g() {{ return alignof(K) == 8 ? 7 : 50; }}"
            ),
        ),
        ("enumerator", format!("enum K {{ A = {asks}(0) }};\nint g() {{ return A; }}")),
        (
            "underlying",
            format!("enum K : decltype({asks}(0)) {{ A = {asks}(0) }};\nint g() {{ return A; }}"),
        ),
    ]
    .map(|(name, text)| Program { name: name.to_owned(), text, before: 7, after: 50 })
    .into();
    for standard in ["c++20", "c++23"] {
        published("lambda", standard, &programs);
    }
}
