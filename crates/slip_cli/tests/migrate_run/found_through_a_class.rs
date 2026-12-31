//! WP-1017. Functions that are found only through a class. The class stays, for
//! a policy or because something else in it stays, or it moves and the function
//! stays. Argument-dependent lookup then finds another function, a built-in
//! operator or nothing. Such an image is wrong, whether it compiles or not. The
//! one pass refuses it: the run ends with `conflicts`, names the readers, and
//! writes no patch. The same programs with a call that the plan can write, or
//! that still finds its function, are published. Each program returns 0 from
//! its sources and from a published image, with Clang and with each GCC.
use super::judged_runs::{Ran, run_to_end, units};
use super::refused_openings;
use super::wp463_ladders::rows;
use super::wp636_stays::{control, gccs};
use super::*;

const SINCE_17: [&str; 3] = ["c++17", "c++20", "c++23"];
const SINCE_20: [&str; 2] = ["c++20", "c++23"];
/// The one pass, as a user runs it.
const ONE_PASS: [&str; 5] =
    ["--judged-control", "--judge-rounds", "40", "--outcome-digest", "only"];

// What the compiler says where nothing is found.
const NEGATED: &str = "invalid argument type 'const Num' to unary expression";
const COMPARED: &str = "invalid operands to binary expression ('llvm::Loc' and 'llvm::Loc')";
const ADDED: &str = "invalid operands to binary expression ('dep::P' and 'int')";

type Files<'a> = &'a [(&'a str, &'a str)];

fn run_on(
    names: [&str; 2],
    tag: &str,
    files: Files<'_>,
    policy: &str,
    standard: &str,
) -> (Option<i32>, Ran) {
    let compiler = oracle::oracle().as_command_word();
    let tag = format!("wp1017-{tag}");
    run_to_end(compiler, names, &tag, files, policy, &ONE_PASS, standard)
}

/// The run ends with `conflicts` and without a patch. Each of `refused` is the
/// main file of a refused reader and a part of what is said of it. No other
/// reader is refused.
fn conflicts_on(
    names: [&str; 2],
    tag: &str,
    files: Files<'_>,
    policy: &str,
    standards: &[&str],
    refused: &[(&str, &str)],
) {
    for standard in standards {
        let (code, ran) = run_on(names, tag, files, policy, standard);
        let stop = get_str(&ran.summary, "stop_reason");
        assert_eq!((code, stop), (Some(1), Some("conflicts")), "{tag} {standard}: {}", ran.out);
        assert!(!ran.root.join("final.patch").exists(), "{tag} {standard}: {}", ran.out);
        let readers = rows(control(&ran.summary).get("unpublished").unwrap(), "readers");
        let main = |row| get_str(row, "main").unwrap().rsplit('/').next().unwrap();
        let mut mains: Vec<_> = readers.iter().map(main).collect();
        mains.sort_unstable();
        let expected: Vec<_> = refused.iter().map(|(name, _)| *name).collect();
        assert_eq!(mains, expected, "{tag} {standard}: {readers:?}");
        for (name, why) in refused {
            let row = readers.iter().find(|row| main(row) == *name).unwrap();
            assert!(format!("{row:?}").contains(why), "{tag} {standard}: {row:?}");
        }
    }
}

fn conflicts(
    tag: &str,
    files: Files<'_>,
    policy: &str,
    standards: &[&str],
    refused: &[(&str, &str)],
) {
    conflicts_on(["llvm", "mason"], tag, files, policy, standards, refused);
}

/// The run publishes an image in which `movers` units moved, and `written` is
/// in the patch.
fn publishes(
    tag: &str,
    files: Files<'_>,
    policy: &str,
    standards: &[&str],
    movers: u64,
    written: &str,
) {
    for standard in standards {
        let (code, ran) = run_on(["llvm", "mason"], tag, files, policy, standard);
        let stop = get_str(&ran.summary, "stop_reason");
        assert_eq!((code, stop), (Some(0), Some("refusal_free")), "{tag} {standard}: {}", ran.out);
        let census = get_field(&ran.summary, "stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(movers), "{tag} {standard}: {}", ran.out);
        assert!(ran.patch().contains(written), "{tag} {standard}: {}", ran.patch());
    }
}

/// Sources that no run may write: they build with every compiler, and the
/// program returns another value.
fn is_wrong(tag: &str, files: &[(&str, &str)]) {
    let root = test_root(&format!("found-through-a-class-wrong-{tag}"));
    fs::create_dir(root.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(root.join(path), text).unwrap();
    }
    let units: Vec<_> = units(files).iter().map(|name| root.join(name)).collect();
    for mut compiler in [oracle::oracle().link()].into_iter().chain(gccs()) {
        compiler.args(["-std=c++20", "-w", "-I"]).arg(&*root).args(&units);
        let out = compiler.arg("-o").arg(root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(1), "{compiler:?}");
    }
}

const NUM: &str = "#pragma once
namespace llvm {
class Num;
inline Num operator-(Num);
int hash_value(const Num &);
class Num {
  int v;
public:
  explicit Num(int x) : v(x) {}
  int get() const { return v; }
  void flip() { v = -v; }
  Num abs() const { if (v < 0) return -(*this); return *this; }
  friend int hash_value(const Num &);
};
inline Num operator-(Num n) { n.flip(); return n; }
inline int other(int x) { return x + 1; }
}
";
const NUM_A: &str = "#include \"num.h\"
int llvm::hash_value(const Num &n) { return n.v * 31; }
int a() { return hash_value(llvm::Num(2)); }
";
const NUM_B: &str = "#include \"num.h\"
int b() { return llvm::Num(-llvm::Num(3)).get() + llvm::other(1); }
";
const NUM_C: &str = "#include \"num.h\"
int a();
int b();
int main() { return a() == 62 && b() == -1 && llvm::Num(-4).abs().get() == 4 ? 0 : 1; }
";
/// The macro names another class in the destination, so the one function that
/// expands it changes when it moves.
const SIZE: &str = "#pragma once
namespace llvm { struct B { char c[4]; }; }
namespace mason { struct B { char c[5]; }; }
#define SIZE() int(sizeof(B))
";
const SIZED_A: &str = "#include \"num.h\"
#include \"dep/size.h\"
int llvm::hash_value(const Num &n) { return n.v * 31 + SIZE() - 4; }
int a() { return hash_value(llvm::Num(2)); }
";
const STAY_HASH: &str = "stay llvm::hash_value(const llvm::Num &)\n";

/// The class with a conversion to `int`: a call that no longer finds the
/// operator builds with the built-in one, and has another value.
fn silent() -> String {
    let explicit = "  explicit Num(int x) : v(x) {}\n";
    NUM.replace(explicit, "  Num(int x) : v(x) {}\n  operator int() const { return 7; }\n")
}

/// The policy keeps the friend function, and the friend tie the class. Its operator
/// moves, and `-(*this)` finds none, or the built-in one through the conversion.
#[test]
fn the_operator_of_a_class_that_stays_is_missed_by_the_class() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    let refused = [("a.cpp", NEGATED), ("b.cpp", NEGATED), ("c.cpp", NEGATED)];
    conflicts("num", &files, STAY_HASH, &SINCE_20, &refused);
    // `a.cpp` has no code of `abs`. The two others compile and are compared.
    let num = silent();
    let files = [("num.h", &*num), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    let other_code = [("b.cpp", "CXXFunctionalCastExpr"), ("c.cpp", "CXXOperatorCallExpr")];
    conflicts("silent", &files, STAY_HASH, &SINCE_20, &other_code);
    let b = NUM_B.replace("llvm::Num(-llvm::Num(3)).get()", "(-llvm::Num(3)).get()");
    assert_ne!(b, NUM_B);
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", &*b), ("c.cpp", NUM_C)];
    conflicts("friend", &files, STAY_HASH, &SINCE_20, &refused);
}

/// Without the policy all four units move.
#[test]
fn nothing_is_missed_when_the_class_moves_too() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    publishes("free", &files, "", &["c++20"], 4, "mason::Num(-mason::Num(3)).get()");
}

/// The image that the run on the silent program refuses.
#[test]
fn the_operator_moved_alone_gives_another_value() {
    let old = silent();
    let (minus, rest) = old.split_once("inline Num operator-(Num n)").unwrap();
    let minus = minus.replacen("inline Num operator-(Num);\n", "", 1);
    let num = format!(
        "{minus}}}\nnamespace mason {{\nusing llvm::Num;\ninline Num operator-(Num n){rest}"
    );
    let b = NUM_B.replace("llvm::other", "mason::other");
    is_wrong("num", &[("num.h", &*num), ("a.cpp", NUM_A), ("b.cpp", &*b), ("c.cpp", NUM_C)]);
}

/// One function expands the macro. In the second program another reader does, and
/// the operator is missed as well.
#[test]
fn a_macro_that_names_another_class_in_the_destination_is_refused() {
    for (tag, num) in [("judged", NUM.to_owned()), ("judged-silent", silent())] {
        let files = [
            ("dep/size.h", SIZE),
            ("num.h", &*num),
            ("a.cpp", SIZED_A),
            ("b.cpp", NUM_B),
            ("c.cpp", NUM_C),
        ];
        conflicts(tag, &files, "", &SINCE_20, &[("a.cpp", "UnaryExprOrTypeTraitExpr")]);
    }
    let b = "#include \"num.h\"
#include \"dep/size.h\"
namespace llvm { int sz(int x) { return x + SIZE() - 4; } }
int b() { return llvm::Num(-llvm::Num(3)).get() + llvm::other(1) + llvm::sz(0); }
";
    let files =
        [("dep/size.h", SIZE), ("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", b), ("c.cpp", NUM_C)];
    let refused = [("a.cpp", NEGATED), ("b.cpp", NEGATED), ("c.cpp", NEGATED)];
    conflicts("both-holds", &files, STAY_HASH, &SINCE_20, &refused);
}

/// The operator is a friend of a second class, which has a function of its own.
#[test]
fn an_operator_that_is_a_friend_of_a_second_class_is_missed() {
    let minus = "inline Num operator-(Num n) { n.flip(); return n; }\n";
    let log = "class Log {
  int n = 0;
public:
  int get() const { return n; }
  friend Num operator-(Num);
  friend Log &operator<<(Log &, int);
};
inline Num operator-(Num n) { Log l; l.n = 1; n.flip(); return n; }
inline Log &operator<<(Log &l, int x) { l.n += x; return l; }
inline int read(const Log &l) { return l.get(); }
";
    let num = NUM.replace(minus, log);
    let b = "#include \"num.h\"
int b() {
  llvm::Log l;
  l << 3;
  return (-llvm::Num(read(l))).get() + llvm::other(1);
}
";
    for (tag, a, policy, refused) in [
        (
            "chain",
            NUM_A,
            STAY_HASH,
            &[("a.cpp", NEGATED), ("b.cpp", NEGATED), ("c.cpp", NEGATED)][..],
        ),
        ("judged-chain", SIZED_A, "", &[("a.cpp", "UnaryExprOrTypeTraitExpr")]),
    ] {
        let files =
            [("dep/size.h", SIZE), ("num.h", &*num), ("a.cpp", a), ("b.cpp", b), ("c.cpp", NUM_C)];
        conflicts(tag, &files, policy, &SINCE_20, refused);
    }
}

/// Twelve operators in two readers, and a friend function that the policy keeps.
#[test]
fn twelve_operators_of_a_class_that_stays_are_missed() {
    let mut vec = "#pragma once
struct Out { int sum = 0; };
namespace llvm {
class Vec {
  int v;
public:
  explicit Vec(int x) : v(x) {}
  int get() const { return v; }
  friend int hash_value(const Vec &);
};
int hash_value(const Vec &);
"
    .to_owned();
    for op in ["+", "-", "*", "/", "%", "&", "|", "==", "!=", "<", ">"] {
        let (result, made) = match op {
            "==" | "!=" | "<" | ">" => ("bool", ""),
            _ => ("Vec", "Vec"),
        };
        writeln!(
            vec,
            "inline {result} operator{op}(const Vec &a, const Vec &b) \
             {{ return {made}(a.get() {op} b.get()); }}"
        )
        .unwrap();
    }
    vec += "inline Out &operator<<(Out &o, const Vec &a) { o.sum += a.get(); return o; }
struct Free { int n = 1; };
inline int other(Free f) { return f.n; }
}
";
    let used = "() {
  llvm::Vec a(12), b(5);
  Out out;
  out << a + b << a - b << a * b << a / b << a % b << (a & b) << (a | b);
  return out.sum + (a == b) + (a != b) + (a < b) + (a > b) + other(llvm::Free{});
}
";
    let a = format!(
        "#include \"vec.h\"\nint llvm::hash_value(const Vec &a) {{ return a.v; }}\nint a{used}"
    );
    let b = format!("#include \"vec.h\"\nint b{used}");
    let main = "#include \"vec.h\"
int a();
int b();
int main() { return a() == 108 && b() == 108 && hash_value(llvm::Vec(3)) == 3 ? 0 : 1; }
";
    let files = [("vec.h", &*vec), ("a.cpp", &a), ("b.cpp", &b), ("m.cpp", main)];
    let policy = "stay llvm::hash_value(const llvm::Vec &)\n";
    let why = "invalid operands to binary expression ('llvm::Vec' and 'llvm::Vec')";
    let refused = [("a.cpp", why), ("b.cpp", why)];
    conflicts("twelve", &files, policy, &SINCE_20, &refused);
}

const PRINT: &str = "#pragma once
namespace printer {
struct Any { template <class T> Any(const T &) {} };
inline int PrintTo(Any) { return 1; }
template <class T> int print(const T &v) { return PrintTo(v); }
}
";
const PRINT_MAIN: &str = "#include \"dep/print.h\"
#include \"h.h\"
int main() { return printer::print(llvm::Holder{}) * 10 + other(llvm::Free{}) == 52 ? 0 : 1; }
";

/// Only a template of a read-only header calls `PrintTo`, by the class that the
/// policy keeps. Without it the header's fallback prints: the image compiles.
#[test]
fn a_function_that_only_a_read_only_template_finds_is_missed() {
    let h = "#pragma once
namespace llvm {
struct Holder { int n = 5; };
inline int PrintTo(const Holder &h) { return h.n; }
struct Free { int n = 2; };
inline int other(const Free &f) { return f.n; }
}
";
    let files = [("dep/print.h", PRINT), ("h.h", h), ("m.cpp", PRINT_MAIN)];
    conflicts("print", &files, "stay llvm::Holder\n", &SINCE_20, &[("m.cpp", "DerivedChanged")]);
    let moved = "#pragma once
namespace llvm { struct Holder { int n = 5; }; }
namespace mason {
inline int PrintTo(const llvm::Holder &h) { return h.n; }
struct Free { int n = 2; };
inline int other(const Free &f) { return f.n; }
}
";
    let main = PRINT_MAIN.replace("llvm::Free", "mason::Free");
    is_wrong("print", &[("dep/print.h", PRINT), ("h.h", moved), ("m.cpp", &main)]);
}

/// The function stays and its class moves. A qualified call still finds it, and the
/// class moves with its three operators. A call that only the class finds does not.
#[test]
fn a_function_that_stays_is_missed_by_a_call_that_only_its_class_finds() {
    let member = |i| format!("  int m{i}() const {{ return v + {i}; }}\n");
    let members: String = (0..9).map(member).collect();
    let big = format!(
        "#pragma once
namespace llvm {{
class Big {{
public:
  int v;
  explicit Big(int x) : v(x) {{}}
{members}}};
int pick(const Big &);
inline Big operator+(Big a, Big b) {{ return Big(a.v + b.v); }}
inline Big operator-(Big a, Big b) {{ return Big(a.v - b.v); }}
inline bool operator==(Big a, Big b) {{ return a.v == b.v; }}
}}
"
    );
    let a = "#include \"big.h\"\nint llvm::pick(const Big &b) { return b.v * 2; }\n";
    let policy = "stay llvm::pick(const llvm::Big &)\n";
    for (tag, call) in [("qualified", "llvm::pick"), ("found", "pick")] {
        let main = format!(
            "#include \"big.h\"
int main() {{
  llvm::Big a(4), b(2);
  return {call}(a + b) == 12 && a - b == b && a.m8() == 12 ? 0 : 1;
}}
"
        );
        let files = [("big.h", &*big), ("a.cpp", a), ("m.cpp", &main)];
        if tag == "qualified" {
            publishes(tag, &files, policy, &SINCE_20, 4, "mason::Big a(4), b(2);");
        } else {
            let why = "use of undeclared identifier 'pick'";
            conflicts(tag, &files, policy, &SINCE_20, &[("m.cpp", why)]);
        }
    }
    let h = "#pragma once
namespace llvm {
class Big { public: int v; };
inline int pick(const Big &b) { return b.v; }
}
";
    let main = "#include \"big.h\"
int main() { llvm::Big b{0}; return pick(b); }
";
    let files = [("big.h", h), ("m.cpp", main)];
    conflicts(
        "alone",
        &files,
        policy,
        &SINCE_20,
        &[("m.cpp", "use of undeclared identifier 'pick'")],
    );
}

/// `twice` is only called by its qualified name, and moves.
#[test]
fn a_function_whose_calls_are_qualified_moves_without_its_class() {
    let num = NUM
        .replace("  Num abs() const { if (v < 0) return -(*this); return *this; }\n", "")
        .replace("inline Num operator-(Num);\n", "")
        .replace(
            "inline Num operator-(Num n) { n.flip(); return n; }",
            "inline int twice(const Num &n) { return n.get() * 2; }",
        );
    let main = "#include \"num.h\"
int a();
int main() {
  return a() == 62 && llvm::twice(llvm::Num(4)) == 8 && llvm::other(1) == 2 ? 0 : 1;
}
";
    let files = [("num.h", &*num), ("a.cpp", NUM_A), ("m.cpp", main)];
    publishes("qualified-only", &files, STAY_HASH, &["c++20"], 2, "mason::twice(llvm::Num(4))");
}

/// The destination has another `Num`.
#[test]
fn a_class_with_a_namesake_in_the_destination_is_refused() {
    let h = "#pragma once
namespace mason { struct Num { int w; }; }
namespace llvm {
struct Num { int v = 4; };
inline int twice(const Num &n) { return n.v * 2; }
inline int other(int x) { return x + 1; }
}
";
    let main = "#include \"h.h\"
int main() { llvm::Num n; return twice(n) == 8 && llvm::other(1) == 2 ? 0 : 1; }
";
    conflicts(
        "namesake",
        &[("h.h", h), ("m.cpp", main)],
        "",
        &SINCE_20,
        &[("m.cpp", "redefinition of 'Num'")],
    );
}

/// The class stays by its friend, as `Num` does. `!=` is written with `==`.
const LOC: &str = "#pragma once
#include \"dep/p.h\"
namespace llvm {
class Loc {
  int v;
public:
  explicit Loc(int x) : v(x) {}
  int raw() const { return v; }
  friend int hash_value(const Loc &);
};
int hash_value(const Loc &);
inline bool operator==(const Loc &a, const Loc &b) { return a.raw() == b.raw(); }
inline bool operator!=(const Loc &a, const Loc &b) { return !(a == b); }
inline bool operator<(const Loc &a, const Loc &b) { return a.raw() < b.raw(); }
inline bool operator>(const Loc &a, const Loc &b) { return a.raw() > b.raw(); }
inline bool operator<=(const Loc &a, const Loc &b) { return a.raw() <= b.raw(); }
inline bool operator>=(const Loc &a, const Loc &b) { return a.raw() >= b.raw(); }
inline int other(int x) { return x + 1; }
";
const DEP: &str = "#pragma once
namespace mason { template <class T> struct Info; }
namespace dep {
struct P { int n; };
template <class T> int shown(const T &) { return 9; }
}
";
const LOC_A: &str = "#include \"loc.h\"
int llvm::hash_value(const Loc &l) { return l.v * 31; }
int a() { return hash_value(llvm::Loc(2)); }
";
const STAY_LOC: &str = "stay llvm::hash_value(const llvm::Loc &)\n";
/// The destination compares two of them, in the header of the class.
const IS_EQUAL: &str = "namespace mason {
template <> struct Info<llvm::Loc> {
  static bool isEqual(llvm::Loc a, llvm::Loc b) { return a == b; }
};
}
";

/// The header with `inside` at the end of its namespace and `outside` after it,
/// and a program that returns 0 if `test` holds.
fn with_loc([inside, outside, test]: [&str; 3]) -> [String; 2] {
    let header = format!("{LOC}{inside}}}\n{outside}");
    let main = format!(
        "#include \"loc.h\"
int a();
int main() {{
  llvm::Loc x(1), y(2);
  bool all = x != y && x < y && y > x && x <= y && y >= x && llvm::other(1) == 2;
  return all && a() == 62 && {test} ? 0 : 1;
}}
"
    );
    [header, main]
}

/// `Loc` stays and its operators move, so the comparisons in `m.cpp` find none.
/// `a.cpp` reads the header alone. It is among `refused` if something is missed
/// there too.
fn conflicts_with_loc(tag: &str, program: [&str; 3], refused: &[(&str, &str)]) {
    let [header, main] = with_loc(program);
    let files = [("dep/p.h", DEP), ("loc.h", &*header), ("a.cpp", LOC_A), ("m.cpp", &main)];
    conflicts(tag, &files, STAY_LOC, &SINCE_17, refused);
}

/// The header compares two of them in the namespace that `==` moves to, and finds
/// it. The comparisons in `m.cpp` do not.
#[test]
fn an_operator_that_the_header_of_its_class_uses_is_found_there_alone() {
    let full = "struct Full : Loc {
  int file = 0;
  explicit Full(int x) : Loc(x) {}
  friend bool operator==(const Full &a, const Full &b) {
    return a.raw() == b.raw() && a.file == b.file;
  }
};
inline bool same(Full a, Loc b) { return a <= b && static_cast<Loc>(a) == b; }
";
    let test = "mason::Info<llvm::Loc>::isEqual(x, x) && same(llvm::Full(1), x) \
                && llvm::Full(1) == llvm::Full(1)";
    conflicts_with_loc("equal", [full, IS_EQUAL, test], &[("m.cpp", COMPARED)]);
}

/// The same loss for each other use that cannot be qualified: an operator from a
/// third namespace, the two calls of a range-`for`, a macro of the header, and a
/// function that a using-declaration brings to the class.
#[test]
fn a_use_beside_the_class_that_cannot_be_qualified_is_missed() {
    let equal = "namespace user { inline bool eq(llvm::Loc a, llvm::Loc b) { return a == b; } }\n";
    conflicts_with_loc(
        "third",
        ["", equal, "user::eq(x, x)"],
        &[("a.cpp", COMPARED), ("m.cpp", COMPARED)],
    );

    let range = "inline const int *begin(const Loc &) { static int n[2] = {3, 4}; return n; }
inline const int *end(const Loc &l) { return begin(l) + 2; }
";
    let sum = "namespace user {
inline int sum(const llvm::Loc &l) { int s = 0; for (int i : l) s += i; return s; }
}
";
    conflicts_with_loc(
        "range",
        [range, sum, "user::sum(x) == 7"],
        &[
            ("a.cpp", "no viable 'begin' function available"),
            ("m.cpp", "no viable 'begin' function available"),
        ],
    );

    let twice = "inline int twice(const Loc &l) { return l.raw() * 2; }\n";
    let call = "#define TWICE(l) twice(l)
namespace user { inline int f(llvm::Loc l) { return TWICE(l); } }
";
    conflicts_with_loc(
        "macro",
        [twice, call, "user::f(x) == 2"],
        &[
            ("a.cpp", "use of undeclared identifier 'twice'"),
            ("m.cpp", "use of undeclared identifier 'twice'"),
        ],
    );

    let call = "namespace user { inline int f(llvm::Loc l) { return shown(l); } }\n";
    conflicts_with_loc(
        "using",
        ["using dep::shown;\n", call, "user::f(x) == 9"],
        &[
            ("a.cpp", "use of undeclared identifier 'shown'"),
            ("m.cpp", "use of undeclared identifier 'shown'"),
        ],
    );
}

/// It makes no difference which file has the call.
#[test]
fn a_call_by_name_that_only_the_class_finds_is_missed() {
    let twice = "inline int twice(const Loc &l) { return l.raw() * 2; }\n";
    let call = "namespace user { inline int f(llvm::Loc l) { return twice(l); } }\n";
    conflicts_with_loc(
        "name-one",
        [twice, call, "user::f(x) == 2"],
        &[
            ("a.cpp", "use of undeclared identifier 'twice'"),
            ("m.cpp", "use of undeclared identifier 'twice'"),
        ],
    );
    conflicts_with_loc(
        "name-two",
        [twice, "", "twice(x) == 2"],
        &[("m.cpp", "use of undeclared identifier 'twice'")],
    );
}

/// `Keep` stays for the friend. Its calls by name are respelled, and the operators
/// of `Loc` are missed all the same.
#[test]
fn a_call_that_ordinary_lookup_finds_is_not_enough_for_the_operators() {
    let inside = "struct Free { int n = 3; };
inline int pick(int x) { return x * 5; }
inline int both(const Loc &a, const Free &b) { return a.raw() + b.n; }
class Keep {
public:
  int go(const Loc &l) { return pick(l.raw()) + both(l, Free{}); }
  friend int hash_value(const Loc &);
};
";
    conflicts_with_loc(
        "ordinary-name",
        [inside, "", "llvm::Keep().go(x) == 9"],
        &[("m.cpp", COMPARED)],
    );
}

/// No class brings these operators: a member of `Keep`, which stays, finds them by
/// ordinary lookup alone, and cannot name them.
#[test]
fn an_operator_that_only_the_inside_of_what_stays_finds_is_missed() {
    let inside = "inline int operator+(const dep::P &p, int x) { return p.n + x; }
inline int operator\"\"_five(unsigned long long x) { return int(x) * 5; }
class Keep {
public:
  int go() { return (dep::P{1} + 1) + 2_five; }
  friend int hash_value(const Loc &);
};
";
    conflicts_with_loc(
        "ordinary",
        [inside, "", "llvm::Keep().go() == 12"],
        &[("a.cpp", "no matching literal operator for call to"), ("m.cpp", ADDED)],
    );
}

/// One of the two classes that bring the operator moves with it. The operators of
/// `Loc` are missed.
#[test]
fn an_operator_that_a_moving_class_brings_too_is_found() {
    let inside = "struct Free { int n = 3; };
inline int operator+(const Loc &a, const Free &b) { return a.raw() + b.n; }
";
    let use_it = "namespace user { inline int f(llvm::Loc l) { return l + llvm::Free{}; } }\n";
    conflicts_with_loc("second", [inside, use_it, "user::f(x) == 4"], &[("m.cpp", COMPARED)]);
}

#[test]
fn the_uses_are_right_when_no_class_stays() {
    let [header, main] = with_loc(["", IS_EQUAL, "mason::Info<llvm::Loc>::isEqual(x, x)"]);
    let files = [("dep/p.h", DEP), ("loc.h", &*header), ("a.cpp", LOC_A), ("m.cpp", &main)];
    let written = "isEqual(mason::Loc a, mason::Loc b) { return a == b; }";
    publishes("all-move", &files, "", &SINCE_17, 9, written);
}

/// Without `!=`, `a != b` is the rewritten `!(a == b)` since C++20.
#[test]
fn a_rewritten_comparison_misses_the_operator_that_it_calls() {
    let header = LOC
        .replace("inline bool operator!=(const Loc &a, const Loc &b) { return !(a == b); }\n", "")
        + "}
namespace user { inline bool ne(llvm::Loc a, llvm::Loc b) { return a != b; } }
";
    let main = "#include \"loc.h\"
int a();
int main() {
  return a() == 62 && user::ne(llvm::Loc(1), llvm::Loc(2)) && llvm::other(1) == 2 ? 0 : 1;
}
";
    let files = [("dep/p.h", DEP), ("loc.h", &*header), ("a.cpp", LOC_A), ("m.cpp", main)];
    conflicts(
        "rewritten",
        &files,
        STAY_LOC,
        &SINCE_20,
        &[("a.cpp", COMPARED), ("m.cpp", COMPARED)],
    );
}

/// A `static_assert` finds the operator by ordinary lookup. It stays beside a class
/// that stays. Beside nothing that stays it moves with the operator (WP-1074).
#[test]
fn an_operator_that_an_assertion_finds_is_missed_by_it() {
    let header = |beside: &str| {
        format!(
            "#pragma once
#include \"dep/p.h\"
namespace llvm {{
constexpr int operator+(const dep::P &p, int x) {{ return p.n + x; }}
}}
namespace llvm {{ {beside}static_assert(dep::P{{1}} + 1 == 2, \"\"); }}
namespace llvm {{
inline int other(int x) {{ return x + 1; }}
}}
"
        )
    };
    let main = "#include \"h.h\"\nint main() { return llvm::other(1) == 2 ? 0 : 1; }\n";
    let [kept, alone] = ["struct Kept { int k; }; ", ""].map(header);
    let files = [("dep/p.h", DEP), ("h.h", &kept), ("m.cpp", main)];
    conflicts("assert", &files, "stay llvm::Kept\n", &SINCE_17, &[("m.cpp", ADDED)]);
    let files = [("dep/p.h", DEP), ("h.h", &alone), ("m.cpp", main)];
    let written = "+namespace mason { static_assert(dep::P{1} + 1 == 2, \"\"); }";
    publishes("assert-moves", &files, "", &SINCE_17, 2, written);
}

/// A member of a class that stays calls a function in the body of a macro, and one
/// that a using-declaration brings. The operators of `Loc` are missed.
#[test]
fn calls_that_the_plan_can_write_are_not_enough_for_the_operators() {
    let inside = "inline int five(int l) { return l * 5; }
#define FIVE(l) five(l)
class Keep {
public:
  int go() { return FIVE(1); }
  friend int hash_value(const Loc &);
};
";
    conflicts_with_loc("m", [inside, "", "llvm::Keep().go() == 5"], &[("m.cpp", COMPARED)]);
    let inside = "using dep::shown;
class Keep {
public:
  int go() { return shown(1); }
  friend int hash_value(const Loc &);
};
";
    conflicts_with_loc("u", [inside, "", "llvm::Keep().go() == 9"], &[("m.cpp", COMPARED)]);
}

const PLUS: &str = "inline int operator+(const dep::P &p, int x) { return p.n + x; }\n";
/// A using-declaration of another namespace's operator.
const OPS: &str = "}
namespace ops { inline int operator-(const dep::P &p, int x) { return p.n - x; } }
namespace llvm {
using ops::operator-;
";

/// `Keep`, which stays, with `body` as the body of its member, after `before`.
fn keep(before: &str, body: &str) -> String {
    format!(
        "{before}class Keep {{
public:
  int go() {{ {body} }}
  friend int hash_value(const Loc &);
}};
"
    )
}

/// Alone in the body of a macro, and written in the same function as well.
#[test]
fn an_operator_in_a_macro_body_is_missed() {
    let plus = format!("{PLUS}#define ADD(p) ((p) + 1)\n");
    for (tag, body, value) in [
        ("op-macro", "return ADD(dep::P{1});", 2),
        ("op-both", "dep::P p{1}; return ADD(p) + (p + 2);", 5),
    ] {
        let inside = keep(&plus, body);
        let test = format!("llvm::Keep().go() == {value}");
        conflicts_with_loc(tag, [&inside, "", &test], &[("a.cpp", ADDED), ("m.cpp", ADDED)]);
    }
}

/// In a macro body, through a using-declaration, and where only the class finds it.
#[test]
fn an_operator_used_by_name_and_in_notation_is_missed() {
    let plus = format!("{PLUS}#define ADD(p) operator+(p, 1)\n");
    let inside = keep(&plus, "dep::P p{1}; return ADD(p) + (p + 2);");
    conflicts_with_loc(
        "name-macro",
        [&inside, "", "llvm::Keep().go() == 5"],
        &[("a.cpp", "use of undeclared 'operator+'"), ("m.cpp", ADDED)],
    );

    let inside = keep(OPS, "dep::P p{9}; return operator-(p, 1) + (p - 2);");
    conflicts_with_loc(
        "name-using",
        [&inside, "", "llvm::Keep().go() == 15"],
        &[("a.cpp", "use of undeclared 'operator-'"), ("m.cpp", ADDED)],
    );

    let inside = "inline bool same(const Loc &a, const Loc &b) { return a == b; }\n";
    let outside = "#define EQ(a, b) operator==(a, b)
namespace user {
inline bool eq(llvm::Loc a, llvm::Loc b) { return a == b && EQ(b, a); }
}
";
    let test = "llvm::same(x, x) && user::eq(x, x)";
    conflicts_with_loc(
        "name-class",
        [inside, outside, test],
        &[("a.cpp", "use of undeclared 'operator=='"), ("m.cpp", "use of undeclared 'operator=='")],
    );
}

/// A range-`for` applies `!=`, `++` and `*` without writing them, and no plan can
/// qualify them.
#[test]
fn the_operators_of_a_range_for_are_missed_by_the_class_that_has_it() {
    let it = "}
namespace dep {
struct It { int n; };
struct Upto { int n; It begin() const { return {0}; } It end() const { return {n}; } };
}
namespace llvm {
inline bool operator!=(const dep::It &a, const dep::It &b) { return a.n != b.n; }
inline dep::It &operator++(dep::It &i) { ++i.n; return i; }
inline int operator*(const dep::It &i) { return i.n; }
";
    let inside = keep(it, "int s = 0; for (int i : dep::Upto{4}) s += i; return s;");
    conflicts_with_loc(
        "range-ops",
        [&inside, "", "llvm::Keep().go() == 6"],
        &[
            ("a.cpp", "invalid operands to binary expression ('It' and 'It')"),
            ("m.cpp", "invalid operands to binary expression ('It' and 'It')"),
        ],
    );
}

/// Text that cannot be written, in the namespace: a class of a read-only file uses
/// `+` in operator notation, or calls `five` by name.
#[test]
fn what_a_read_only_file_uses_is_missed_there() {
    for (tag, body, value, why) in [
        ("ro-op", "return dep::P{1} + 1;", 2, ADDED),
        ("ro-name", "return five(1);", 5, "use of undeclared identifier 'five'"),
    ] {
        let header = format!(
            "#pragma once
#include \"dep/p.h\"
namespace llvm {{
{PLUS}inline int five(int x) {{ return x * 5; }}
inline int other(int x) {{ return x + 1; }}
}}
    "
        );
        let fixed = format!(
            "#pragma once\nnamespace llvm {{ struct Fixed {{ int go() {{ {body} }} }}; }}\n"
        );
        let main = format!(
            "#include \"h.h\"
#include \"dep/fixed.h\"
int main() {{ return llvm::Fixed().go() == {value} && llvm::other(1) == 2 ? 0 : 1; }}
    "
        );
        let files =
            [("dep/p.h", DEP), ("h.h", &*header), ("dep/fixed.h", &*fixed), ("m.cpp", &main)];
        conflicts(tag, &files, "", &SINCE_17, &[("m.cpp", why)]);
    }
}

/// In the text, in a macro body, and through a using-declaration.
#[test]
fn an_operator_called_by_its_name_is_missed() {
    let test = "llvm::Keep().go() == 2";
    let inside = keep(PLUS, "return operator+(dep::P{1}, 1);");
    conflicts_with_loc(
        "name-plain",
        [&inside, "", test],
        &[("a.cpp", "use of undeclared 'operator+'"), ("m.cpp", "use of undeclared 'operator+'")],
    );
    let plus = format!("{PLUS}#define ADD(p) operator+(p, 1)\n");
    let inside = keep(&plus, "return ADD(dep::P{1});");
    conflicts_with_loc(
        "name-macro-alone",
        [&inside, "", test],
        &[("a.cpp", "use of undeclared 'operator+'"), ("m.cpp", "use of undeclared 'operator+'")],
    );
    let inside = keep(OPS, "return operator-(dep::P{3}, 1);");
    conflicts_with_loc(
        "name-using-alone",
        [&inside, "", test],
        &[("a.cpp", "use of undeclared 'operator-'"), ("m.cpp", "use of undeclared 'operator-'")],
    );
}

/// Without an instance only the operators of `Loc` are missed.
#[test]
fn an_operator_in_a_template_is_missed_by_its_instance() {
    let inside = format!(
        "{PLUS}class Keep {{
public:
  template <class T> int add(T t) {{ return t + 1; }}
  friend int hash_value(const Loc &);
}};
"
    );
    let program = [&*inside, "", "sizeof(llvm::Keep) == 1"];
    conflicts_with_loc("no-instance", program, &[("m.cpp", COMPARED)]);
    let program = [&*inside, "", "llvm::Keep().add(dep::P{1}) == 2"];
    conflicts_with_loc("instance", program, &[("m.cpp", ADDED)]);
}

/// Ordinary lookup and a class both find `any`. The assertion is right in the
/// image: `a.cpp`, which reads it, is accepted.
#[test]
fn a_call_in_a_macro_body_of_an_assertion_is_found() {
    let inside = "}
namespace dep { struct Any { template <class T> Any(const T &) {} }; }
namespace llvm {
inline int any(dep::Any) { return 3; }
#define ANY(x) any(x)
}
namespace llvm { static_assert(sizeof(ANY(Loc(1))) == sizeof(int), \"\"); }
namespace llvm {
";
    conflicts_with_loc("assert-name", [inside, "", "llvm::any(1) == 3"], &[("m.cpp", COMPARED)]);
}

/// Ordinary lookup finds `gen` through `using namespace detail;`, and so does the
/// class `Tag`, which stays.
#[test]
fn a_call_found_through_a_using_directive_too_is_right() {
    let header = "#pragma once
namespace llvm {
namespace detail {
class Tag { public: friend int th(const Tag &); };
int th(const Tag &);
template <class T> int gen(const T &) { return 5; }
}
using namespace detail;
#define GEN(x) gen(x)
class Keep { public: int go() { return GEN(detail::Tag()); } };
inline int other(int x) { return x + 1; }
}
";
    let main = "#include \"u.h\"
int llvm::detail::th(const Tag &) { return 1; }
int main() { return llvm::other(1) == 2 && llvm::Keep().go() == 5 ? 0 : 1; }
";
    let files = [("u.h", header), ("m.cpp", main)];
    let policy = "stay llvm::detail::th(const llvm::detail::Tag &)\n";
    publishes(
        "directive",
        &files,
        policy,
        &SINCE_17,
        3,
        "using namespace ::llvm::detail; using namespace ::mason::detail;",
    );
}

/// In a `static_assert` and in a member function.
#[test]
fn a_call_that_a_read_only_file_makes_through_a_class_is_missed() {
    let dep = "#pragma once
namespace mason {}
namespace dep { struct Any { template <class T> constexpr Any(const T &) {} }; }
";
    let header = "#pragma once
#include \"dep/p.h\"
namespace llvm {
class Loc { public: friend int hash_value(const Loc &); constexpr Loc(int) {} };
int hash_value(const Loc &);
int any(dep::Any);
inline int other(int x) { return x + 1; }
}
";
    let assertion = "#pragma once
namespace llvm { static_assert(sizeof(any(Loc(1))) == sizeof(int), \"\"); }
";
    let member = "#pragma once
namespace llvm { struct Fixed { int go() { return sizeof(any(Loc(1))); } }; }
";
    let main = "#include \"h.h\"
#include \"dep/fixed.h\"
int llvm::hash_value(const Loc &) { return 1; }
int main() { return llvm::other(1) == 2 && hash_value(llvm::Loc(1)) == 1 ? 0 : 1; }
";
    for (tag, fixed) in [("ro-assert", assertion), ("ro-member", member)] {
        let files = [("dep/p.h", dep), ("h.h", header), ("dep/fixed.h", fixed), ("m.cpp", main)];
        conflicts(
            tag,
            &files,
            STAY_LOC,
            &SINCE_17,
            &[("m.cpp", "use of undeclared identifier 'any'")],
        );
    }
}

/// `t + 1` depends on `T`, and the only instance, with `int`, picks no function.
#[test]
fn an_operator_that_no_instance_picks_moves() {
    let header = "namespace dep { struct P { int n; }; }
namespace llvm { inline int operator+(const dep::P &p, int x) { return p.n + x; }
class Loc { public: friend int hash_value(const Loc &); };
int hash_value(const Loc &);
class Keep { public: template <class T> int add(T t) { return t + 1; } friend int hash_value(const Loc &); };
inline int other(int x) { return x + 1; } }
";
    let main = "#include \"x.h\"
int llvm::hash_value(const Loc &) { return 1; }
int main() { return llvm::other(1) == 2 && llvm::Keep().add(1) == 2 ? 0 : 1; }
";
    let files = [("x.h", header), ("m.cpp", main)];
    publishes(
        "no-pick",
        &files,
        STAY_LOC,
        &SINCE_17,
        2,
        "+namespace mason { inline int operator+(",
    );
}

// WP-726 (`spec/landed/migrate/WP-726.md`). A function stays with its opening,
// which cannot be cut, and its parameter type moves.

const FRAG: &str = "#pragma once\nnamespace legacy {\nstruct Frag {\n  int a = 1;\n};\n}\n";
const EQUAL: &str = "inline bool operator==(const Frag &a, const Frag &b) { return a.a == b.a; }\n";
const PICK: &str = "inline int pick(const Frag &) { return 3; }\n";
/// Only argument-dependent lookup finds the function that these call.
const COMPARE: &str = "#include <optional>
#include <tuple>
int main() {
  std::optional<legacy::Frag> a(legacy::Frag{}), b(a);
  return std::tie(a) == std::tie(b) ? 0 : 1;
}
";
const ASK: &str = "namespace other {
inline int pick(...) { return 1; }
template <class T> int ask(const T &t) { return pick(t); }
}
int main() { return other::ask(legacy::Frag{}) - 3; }
";
const NOT_CALLED: &str = "int main() { return legacy::Frag{}.a - 1; }\n";

/// `a.h` holds `function` beside a class that stays. If the table comes before
/// that opening, the opening cannot be cut and keeps its text.
fn program(function: &str, main: &str, table_first: bool) -> Vec<(&'static str, String)> {
    let mut files = refused_openings::header(&[refused_openings::FN, function].concat(), true);
    let kind = "#include \"kind.h\"\n";
    let frag = "#include \"frag.h\"\n";
    let first = if table_first { [kind, frag].concat() } else { frag.into() };
    files[0].1 = files[0].1.replace(kind, &first);
    let last = if table_first { "" } else { kind };
    for (_, text) in &mut files {
        *text = text.replace("\"dep.h\"", "\"dep/dep.h\"");
    }
    files.push(("dep/dep.h", refused_openings::DEP.into()));
    files.extend([("frag.h", FRAG.into()), ("m.cpp", format!("#include \"a.h\"\n{last}{main}"))]);
    files
}

/// `m.cpp` is refused for `why`.
fn conflicts_with_frag(tag: &str, files: &[(&str, String)], why: &str) {
    let files: Vec<_> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
    conflicts_on(["legacy", "acme"], tag, &files, "", &SINCE_17, &[("m.cpp", why)]);
}

/// All four files change.
fn publishes_with_frag(tag: &str, files: &[(&str, String)]) {
    let files: Vec<_> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
    for standard in SINCE_17 {
        let (code, ran) = run_on(["legacy", "acme"], tag, &files, "", standard);
        assert_eq!(code, Some(0), "{tag} {standard}: {}", ran.out);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{}", ran.out);
        let patch = ran.patch();
        let mut changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
        changed.sort_unstable();
        assert_eq!(changed, ["a.h", "frag.h", "kind.h", "m.cpp"], "{tag} {standard}");
    }
}

/// An `optional` compares two objects of `Frag`. With `Frag` moved it finds no
/// `operator==`, and the image does not compile.
#[test]
fn an_operator_that_a_library_finds_through_a_type_is_missed() {
    conflicts_with_frag(
        "reach-equal",
        &program(EQUAL, COMPARE, true),
        "('optional<Frag>' and 'optional<Frag>')",
    );
}

/// With `Frag` moved the call finds another function. The image compiles, and
/// returns another value.
#[test]
fn a_function_that_another_would_replace_is_missed() {
    conflicts_with_frag("reach-other", &program(PICK, ASK, true), "DerivedChanged");
}

/// The error is in its member.
#[test]
fn an_operator_that_stays_is_missed_by_a_class_that_moves() {
    let mut files = program(EQUAL, "", true);
    files.retain(|f| f.0 != "m.cpp");
    let user = "#pragma once
#include <optional>
#include <tuple>
#include \"a.h\"
namespace legacy {
class User {
  std::optional<Frag> f{Frag{}};
public:
  bool same() const { return std::tie(f) == std::tie(f); }
};
}
";
    let main = "#include \"u.h\"\nint main() { return legacy::User().same() ? 0 : 1; }\n";
    files.extend([("u.h", user.into()), ("m.cpp", main.into())]);
    conflicts_with_frag(
        "reach-caller",
        &files,
        "('const optional<Frag>' and 'const optional<Frag>')",
    );
}

/// The table comes after the opening, which is cut. All of it moves.
#[test]
fn a_type_moves_with_the_operator_out_of_an_opening_that_is_cut() {
    publishes_with_frag("reach-cut", &program(EQUAL, COMPARE, false));
}

/// The operator stays, but nothing calls it.
#[test]
fn a_type_moves_away_from_an_operator_that_nothing_calls() {
    publishes_with_frag("reach-none", &program(EQUAL, NOT_CALLED, true));
}
