//! Probes of the printed-argument rule. Each prints what a run did and what the
//! source and the published image return (run with `--nocapture`). They assert
//! nothing.

use super::emitted_images::{Compiler, Program, clang, compiled_by, gccs};
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::wp584_compilers::{code_at, published};
use super::*;

fn show(tag: &str, main: &str, standards: &[&str], levels: &[&str], modes: &[&str], all: bool) {
    let program = Program { tag, dep: "", main };
    let mut compilers: Vec<Compiler> = gccs("probe");
    if all {
        compilers.push(clang());
    }
    let mut printed = false;
    for compiler in &compilers {
        for standard in standards {
            for level in levels {
                for mode in modes {
                    let ran = program.run_with(compiler, standard, mode, &[level]);
                    let at = format!("{} {standard} {level}{mode}", compiler.name);
                    if ran.patch.is_empty() {
                        let why: Vec<_> = rows(&ran.summary, "unconfirmed")
                            .iter()
                            .map(|r| get_str(r, "reason").unwrap_or_default().to_owned())
                            .collect();
                        println!("ZZ {tag} {at}: REFUSED {why:?}");
                        if why.is_empty() && !printed {
                            printed = true;
                            println!("ZZ SAID {tag} {}", ran.said);
                        }
                        continue;
                    }
                    let image = published(&ran.root);
                    let value = |file: &Path| {
                        let mut build = (compiler.build)();
                        build.arg(level);
                        code_at(standard, &ran.root, build, file)
                    };
                    let (s, i) = (value(&ran.root.join("src/m.cpp")), value(&image));
                    println!("ZZ {tag} {at}: PUBLISHED source={s:?} image={i:?}");
                    if !printed {
                        printed = true;
                        println!("ZZ PATCH {tag}\n{}", ran.patch);
                        for r in rows(&ran.summary, "emitted") {
                            println!("ZZ texts {:?}", r.get("texts"));
                        }
                    }
                }
            }
        }
    }
}

const HEAD: &str = "const char *volatile last;
#define TEXT(x) text(#x, (x))
inline const char *text(const char *t, int) { return t; }
namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
inline int one() { return 1; }
namespace detail { inline int one() { return 2; } }
}
namespace acme { namespace { typedef int S; } }
";

/// The implementer's program.
#[test]
fn zz_printed_for_literal() {
    let main = format!(
        "{HEAD}namespace other {{ using namespace legacy;
inline const char *which(legacy::v1::S *) {{ return \"one()\"; }}
inline const char *which(void *) {{ return TEXT(one()); }}
const char *any(void *p) {{ return which(p); }}
}}
int main() {{
  struct legacy::S *p = nullptr;
  last = other::which(p);
  return last[0] == 'o' ? 7 : 50;
}}
"
    );
    show(
        "p1",
        &main,
        &["c++20", "c++23"],
        &["-O0", "-O2"],
        &["--site-ladders", "--judged-control"],
        true,
    );
}

/// Two printed arguments that read alike in the source. A right image prints
/// `detail` and returns 7.
#[test]
fn zz_printed_of_another_argument() {
    let main = format!(
        "{HEAD}namespace third {{ using namespace legacy::detail;
inline const char *det() {{ return TEXT(one()); }}
}}
namespace other {{ using namespace legacy;
inline const char *printed() {{ return TEXT(one()); }}
inline const char *which(legacy::v1::S *) {{ return third::det(); }}
inline const char *which(void *) {{ return printed(); }}
const char *any(void *p) {{ return which(p); }}
}}
int main() {{
  struct legacy::S *p = nullptr;
  last = other::which(p);
  const char *t = last;
  return t[0] == 'o' || __builtin_strstr(t, \"detail\") ? 7 : 50;
}}
"
    );
    show(
        "p4",
        &main,
        &["c++20", "c++23"],
        &["-O2"],
        &["--site-ladders", "--judged-control"],
        false,
    );
}

/// No lookup differs. A constant expression reads the printed argument: the
/// engine does not publish a changed text here.
#[test]
fn zz_printed_selects_a_literal() {
    let main = "const char *volatile last;
#define PICK(x) pick(#x, (x))
constexpr bool pick(const char *s, int) { return s[4] == ':'; }
namespace legacy { constexpr int one() { return 1; } }
int main() {
  constexpr bool moved = PICK(legacy::one());
  last = moved ? \"acme::one()\" : \"legacy::one()\";
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}
";
    show(
        "p2",
        main,
        &["c++20", "c++23"],
        &["-O0", "-O2"],
        &["--site-ladders", "--judged-control"],
        true,
    );
}

/// The same with the column in place of the text: only clang has the builtin.
#[test]
fn zz_printed_selects_by_column() {
    let line = "  int n = legacy::one(); last = __builtin_COLUMN() == K ? \"acme::one()\" : \"legacy::one()\";";
    let column = line.replace("legacy::one()", "acme::one()").find("__builtin_COLUMN").unwrap() + 1;
    let line = line.replacen("== K", &format!("== {column}"), 1);
    let main = format!(
        "const char *volatile last;
#define SAID(x) say(#x, x)
static const char *volatile sink;
__attribute__((noinline)) static int say(const char *t, int v) {{ sink = t; return v; }}
namespace legacy {{ inline int one() {{ return 1; }} inline int two() {{ return 2; }} }}
int main() {{
  if (false) SAID(legacy::one());
{line}
  return last[0] == 'l' ? 7 : 50 * n;
}}
"
    );
    let program = Program { tag: "p3", dep: "", main: &main };
    for level in ["-O0", "-O2"] {
        for mode in ["--site-ladders", "--judged-control"] {
            let ran = program.run_with(&clang(), "c++20", mode, &[level]);
            if ran.patch.is_empty() {
                println!("ZZ p3 {level}{mode}: REFUSED {}", ran.said);
                continue;
            }
            let image = published(&ran.root);
            let value = |file: &Path| {
                let mut build = (clang().build)();
                build.arg(level);
                code_at("c++20", &ran.root, build, file)
            };
            let (s, i) = (value(&ran.root.join("src/m.cpp")), value(&image));
            println!("ZZ p3 {level}{mode}: PUBLISHED source={s:?} image={i:?}");
            println!("ZZ PATCH p3\n{}", ran.patch);
        }
    }
}

/// A text that the compiler makes, which names what moved.
#[test]
fn zz_printed_made_by_the_compiler() {
    let main = "const char *volatile last;
namespace legacy { __attribute__((noinline)) int f() { last = __PRETTY_FUNCTION__; return 7; } }
int main() { return legacy::f(); }
";
    show("p5", main, &["c++20"], &["-O2"], &["--site-ladders", "--judged-control"], true);
}

/// The same programs as the engine runs them in the measurement: closed world.
#[test]
fn zz_closed_world() {
    let printed_for_literal = format!(
        "{HEAD}namespace other {{ using namespace legacy;
inline const char *which(legacy::v1::S *) {{ return \"one()\"; }}
inline const char *which(void *) {{ return TEXT(one()); }}
const char *any(void *p) {{ return which(p); }}
}}
int main() {{
  struct legacy::S *p = nullptr;
  last = other::which(p);
  return last[0] == 'o' ? 7 : 50;
}}
"
    );
    let other_argument = format!(
        "{HEAD}namespace third {{ using namespace legacy::detail;
inline const char *det() {{ return TEXT(one()); }}
}}
namespace other {{ using namespace legacy;
inline const char *printed() {{ return TEXT(one()); }}
inline const char *which(legacy::v1::S *) {{ return third::det(); }}
inline const char *which(void *) {{ return printed(); }}
const char *any(void *p) {{ return which(p); }}
}}
int main() {{
  struct legacy::S *p = nullptr;
  last = other::which(p);
  const char *t = last;
  return t[0] == 'o' || __builtin_strstr(t, \"detail\") ? 7 : 50;
}}
"
    );
    for (tag, main) in [("c1", printed_for_literal), ("c4", other_argument)] {
        for compiler in gccs("probe") {
            let root = test_root(&format!("zz-closed-{tag}-{}", compiler.name));
            let main = format!("#include \"dep/dep.h\"\n{main}");
            let options = ["--judged-control", "--closed-world"];
            let summary =
                run_configured(&root, "40", &main, "", &[("dep/dep.h", "")], &options, |db| {
                    compiled_by(db, compiler.path.to_str().unwrap());
                    let raw = fs::read_to_string(db).unwrap();
                    fs::write(db, raw.replace("-std=c++20", "-std=c++20\",\"-O2")).unwrap();
                });
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            let said = fs::read_to_string(root.join("summary.json")).unwrap();
            let closed = said.contains("\"closed_world\": true");
            if patch.is_empty() {
                println!(
                    "ZZ {tag} {} closed={closed}: REFUSED {:?}",
                    compiler.name,
                    get_str(&summary, "stop_reason")
                );
                continue;
            }
            let image = published(&root);
            let value = |file: &Path| {
                let mut build = (compiler.build)();
                build.arg("-O2");
                code_at("c++20", &root, build, file)
            };
            let (s, i) = (value(&root.join("src/m.cpp")), value(&image));
            println!(
                "ZZ {tag} {} closed={closed}: PUBLISHED source={s:?} image={i:?}",
                compiler.name
            );
        }
    }
}
