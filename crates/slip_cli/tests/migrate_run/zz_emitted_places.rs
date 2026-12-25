//! Programs that a run with the comparison publishes, and whose value changes.
//! Each test states what is wanted, that nothing is published.
use super::emitted_images::{LADDERS, clang, gccs};
use super::wp438_judge::run_text;
use super::*;

/// `commands`: the arguments between the compiler and the file. Each `.cpp`
/// has the first, `m.cpp` has all.
fn publishes_nothing(
    tag: &str,
    compiler: &str,
    main: &str,
    extra: &[(&str, &str)],
    commands: &[&[&str]],
    before: impl Fn(&Path, &[&str]),
) {
    for standard in ["c++17", "c++20", "c++23"] {
        for level in ["-O0", "-O2"] {
            for mode in LADDERS {
                one(tag, compiler, main, extra, commands, &before, (standard, level, mode));
            }
        }
    }
}

fn one(
    tag: &str,
    compiler: &str,
    main: &str,
    extra: &[(&str, &str)],
    commands: &[&[&str]],
    before: &impl Fn(&Path, &[&str]),
    (standard, level, mode): (&str, &str, &str),
) {
    let name = compiler.rsplit('/').next().unwrap();
    let root = test_root(&format!("zz-holes-{tag}-{name}{standard}{level}{mode}"));
    let options = [mode];
    let mode = (&options[..], standard);
    let std = format!("-std={standard}");
    let (_, said) = run_text(&root, "40", main, "", extra, mode, |db| {
        let src = db.parent().unwrap().join("src");
        let src = if src.is_dir() { src } else { db.parent().unwrap().to_owned() };
        before(&src, &[&std, level]);
        let mut rows = Vec::new();
        let mut row = |file: &str, args: &[&str]| {
            let args: Vec<String> = [compiler, &std, level]
                .iter()
                .chain(args)
                .chain(&["-c", file])
                .map(|a| format!("\"{}\"", a.replace("@SRC@", src.to_str().unwrap())))
                .collect();
            rows.push(format!(
                "{{\"directory\":\"{}\",\"file\":\"{file}\",\"arguments\":[{}]}}",
                src.display(),
                args.join(",")
            ));
        };
        for args in commands {
            row("m.cpp", args);
        }
        for (file, _) in extra.iter().filter(|(file, _)| file.ends_with(".cpp")) {
            row(file, commands[0]);
        }
        fs::write(db, format!("[{}]", rows.join(",\n"))).unwrap();
    });
    assert!(!said.contains("fold_error"), "{tag}: the run fails\n{said}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert_eq!(patch, "", "{tag} {name} {standard} {level}: published\n{said}");
}

fn each_gcc(run: impl Fn(&str)) {
    for compiler in gccs("a hole of the comparison") {
        run(compiler.path.to_str().unwrap());
    }
}

const RANGE: &str = "#pragma once
namespace other {
struct It { const int *p; };
struct Any { It i; constexpr Any(It x) : i(x) {} };
inline constexpr bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }
inline constexpr It &operator++(It &a) { ++a.p; return a; }
inline constexpr int operator*(It a) { return *a.p; }
struct R {
  int d[3] = {1, 2, 4};
  constexpr It begin() const { return {d}; }
  constexpr It end() const { return {d + 3}; }
};
}
namespace legacy { inline constexpr bool operator!=(other::It a, other::It b) { return a.p != b.p; } }
";
const SUMMED: &str = "#include \"dep/dep.h\"
const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
namespace legacy {
inline constexpr auto sum = [](const auto &q) { int s = 0; for (int v : q) s += v; return s; };
inline constexpr int one() { return 1; }
constexpr int run() { constexpr other::R r; return sum(r); }
}
bool any(other::It a) { return a != other::Any(a); }
";

/// 7 before and 50 after with clang. The front end records one changed text
/// for `main`, in a branch that is never taken. The text that changes in the
/// output is another one of the same function, a literal that no rename
/// changes: the image takes the other branch of `if constexpr`.
#[test]
fn zz_a_text_that_is_never_emitted_does_not_pay_for_another() {
    let main = format!(
        "{SUMMED}int main() {{
  if (false) SAID(legacy::one());
  const char *w;
  if constexpr (legacy::run() == 7) w = \"legacy::one()\"; else w = \"acme::one()\";
  last = w;
  return last[0] == 'l' ? 7 : 50;
}}
"
    );
    let clang = clang();
    let clang = clang.path.to_str().unwrap();
    publishes_nothing("dead", clang, &main, &[("dep/dep.h", RANGE)], &[&[]], |_, _| {});
}

/// 7 before and 50 after with clang and `-O2`. The recorded text and the
/// literal that no rename changes are two arguments of one call, and the code
/// generator takes the address once.
#[test]
fn zz_two_uses_of_one_address_are_two_uses() {
    let main = format!(
        "{SUMMED}#define TWO(x, y) two(#x, y) * x
__attribute__((noinline)) static int two(const char *a, const char *b) {{
  last = b;
  return a[0] == b[0];
}}
int main() {{
  constexpr const char *w = legacy::run() == 7 ? \"legacy::one()\" : \"acme::one()\";
  TWO(legacy::one(), w);
  return last[0] == 'l' ? 7 : 50;
}}
"
    );
    let clang = clang();
    let clang = clang.path.to_str().unwrap();
    publishes_nothing("shared", clang, &main, &[("dep/dep.h", RANGE)], &[&[]], |_, _| {});
}

/// 7 before and 50 after with g++ and optimisation. The two texts are objects
/// of the program, whose names hold a name that g++ gives to a text it makes
/// itself. The image takes the other overload.
#[test]
fn zz_a_text_with_a_name_like_that_of_the_compiler_is_a_text_of_the_program() {
    let main = "const char *volatile last;
namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
inline int one() { return 1; }
}
namespace acme { namespace { typedef int S; } }
static const char a__PRETTY_FUNCTION__[] = \"legacy::one() asked\";
static const char b__PRETTY_FUNCTION__[] = \"acme::one() asked\";
inline const char *which(legacy::v1::S *) { return a__PRETTY_FUNCTION__; }
inline const char *which(void *) { return b__PRETTY_FUNCTION__; }
int main() {
  struct legacy::S *p = nullptr;
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}
";
    each_gcc(|gcc| publishes_nothing("label", gcc, main, &[], &[&[]], |_, _| {}));
}
