//! Review probes: symbol names written as text, under each outcome-digest mode.
use super::super::kept_callee::apply;
use super::*;

const HEAD: &str = "namespace acme { inline int there() { return 0; } }
namespace legacy { int g() { return 5; } int v = 5; }\n";

const PROGRAMS: &[(&str, &str, &str)] = &[
    ("spec", "clang++-19", r#"template<class T> int ref() { return 0; }
template<> int ref<int>() asm("_ZN6legacy1gEv");
int main() { return ref<int>() - 5 + acme::there(); }"#),
    ("friend", "clang++-19", r#"struct S { friend int ref(S) asm("_ZN6legacy1gEv"); };
int main() { return ref(S{}) - 5 + acme::there(); }"#),
    ("member", "clang++-19", r#"struct S { static int f() asm("_ZN6legacy1gEv"); };
int main() { return S::f() - 5 + acme::there(); }"#),
    ("memvar", "clang++-19", r#"struct S { static int w asm("_ZN6legacy1vE"); };
int main() { return S::w - 5 + acme::there(); }"#),
    ("block", "clang++-19", r#"int main() { extern int ref() asm("_ZN6legacy1gEv"); return ref() - 5 + acme::there(); }"#),
    ("lambda", "clang++-19", r#"int main() { auto f = [] { extern int ref() asm("_ZN6legacy1gEv"); return ref(); }; return f() - 5 + acme::there(); }"#),
    ("tmplblock", "clang++-19", r#"template<class T> int call() { extern int ref() asm("_ZN6legacy1gEv"); return ref(); }
int main() { return call<int>() - 5 + acme::there(); }"#),
    ("localclass", "clang++-19", r#"int main() { struct L { static int f() asm("_ZN6legacy1gEv"); }; return L::f() - 5 + acme::there(); }"#),
    ("redef", "clang++-19", r#"#pragma redefine_extname ref _ZN6legacy1gEv
extern "C" int ref();
int main() { return ref() - 5 + acme::there(); }"#),
    ("weakref", "clang++-19", r#"static int ref() __attribute__((weakref("_ZN6legacy1gEv")));
int main() { return (ref ? ref() : 0) - 5 + acme::there(); }"#),
    ("memspec", "clang++-19", r#"template<class T> struct S { static int f() { return 0; } };
template<> int S<int>::f() asm("_ZN6legacy1gEv");
int main() { return S<int>::f() - 5 + acme::there(); }"#),
    ("classspec", "clang++-19", r#"template<class T> struct S { };
template<> struct S<int> { static int f() asm("_ZN6legacy1gEv"); };
int main() { return S<int>::f() - 5 + acme::there(); }"#),
    ("friendtmpl", "clang++-19", r#"template<class T> struct S { friend int ref(S) asm("_ZN6legacy1gEv"); };
int main() { return ref(S<int>{}) - 5 + acme::there(); }"#),
    ("specweak", "clang++-19", r#"template<class T> int ref() { return 0; }
template<> int ref<int>() asm("_ZN6legacy1gEv") __attribute__((weak));
int main() { return (&ref<int> ? ref<int>() : 0) - 5 + acme::there(); }"#),
    ("varspec", "clang++-19", r#"template<class T> int w = 0;
template<> int w<int> asm("_ZN4some4nameEv") = 5;
extern int other asm("_ZN4some4nameEv");
extern "C++" int u asm("_ZN6legacy1vE");
int main() { return u - 5 + w<int> - other + acme::there(); }"#),
    ("varspecdecl", "clang++-19", r#"template<class T> int w = 0;
template<> int w<int> asm("_ZN6legacy1vE");
int main() { return w<int> + acme::there(); }"#),
    ("smemspec", "clang++-19", r#"template<class T> struct S { static int w; };
template<> int S<int>::w asm("_ZN6legacy1vE");
int main() { return S<int>::w - 5 + acme::there(); }"#),
    ("ident", "clang++-19", r#"extern "C" __attribute__((weak)) int _ZN6legacy1gEv();
int main() { return (_ZN6legacy1gEv ? _ZN6legacy1gEv() : 0) - 5 + acme::there(); }"#),
    ("memtmpl", "clang++-19", r#"template<class T> struct S { static int f() asm("_ZN6legacy1gEv"); };
int main() { return S<int>::f() - 5 + acme::there(); }"#),
    ("ftmpl", "clang++-19", r#"template<class T> int ref() asm("_ZN6legacy1gEv");
int main() { return ref<int>() - 5 + acme::there(); }"#),
    ("asmfn-nothing-own", "clang++-19", r#"int main() { asm volatile("// _ZN6legacy1gEv"); return legacy::g() - 5 + acme::there(); }"#),
    ("asm-unrelated", "clang++-19", r#"asm(".globl zz_other\n.set zz_other, _ZN4some4nameEv\n");
int main() { return legacy::g() - 5 + acme::there(); }"#),
];

fn built(compiler: &str, src: &Path, out: &Path) -> String {
    let made = std::process::Command::new(compiler).arg("-std=c++20").arg(src).arg("-o").arg(out).output().unwrap();
    if !made.status.success() {
        return "does not build".to_owned();
    }
    format!("returns {:?}", proc::program(out).status().unwrap().code())
}

#[test]
fn zz_review827_symbol_text() {
    let only_one = std::env::var("ZZ_ONLY").ok();
    for &(tag, compiler, body) in PROGRAMS {
        if only_one.as_deref().is_some_and(|o| !o.split(',').any(|x| x == tag)) {
            continue;
        }
        let main = format!("{HEAD}{body}\n");
        let case = Case::new(&format!("zz827-{tag}"), &[("m.cpp", &main)]);
        let by = |_: &Path| format!("/usr/bin/{compiler}");
        for (how, options) in [("only", &ONLY[..]), ("first", &FIRST[..]), ("off", &[])] {
            let ended = run_by(&format!("zz827-{tag}-{how}"), &case, by, options);
            let src = ended.ran.root.join("src/m.cpp");
            let before = built(compiler, &src, &ended.ran.root.join("before"));
            let said = if ended.ran.patch.is_empty() {
                let items = ended.conflicts.as_ref().map(|list| {
                    rows(list, "items").iter().map(|i| format!("{:?} {}", what(i), get_str(i, "message").unwrap_or(""))).collect::<Vec<_>>()
                });
                let tail: String = ended.out.chars().rev().take(if items.is_none() { 500 } else { 0 }).collect::<String>().chars().rev().collect();
                format!("NOTHING code={} items={items:?} {tail}", ended.code)
            } else {
                apply(&ended.ran.root);
                format!("PUBLISHED code={} image {}", ended.code, built(compiler, &src, &ended.ran.root.join("after")))
            };
            eprintln!("ZZ {tag} {how}: source {before}; {said}");
        }
    }
}

/// Literal then macro, under g++ and clang: what the run says and what the image prints.
const LITS: &[(&str, &str, &str)] = &[
    ("empty", "g++-14", "#define VE\nnamespace legacy { inline const char* f() { return \"ab\"VE; } }\nint main() { std::puts(legacy::f()); }"),
    ("udl-under", "g++-14", "int operator\"\"_x(const char*, std::size_t n) { return (int)n + 100; }\n#define _x \"lu\"\nnamespace legacy { inline int f() { return \"ab\"_x; } }\nint main() { std::printf(\"%d\\n\", legacy::f()); }"),
    ("udl-plain", "g++-14", "int operator\"\"x(const char*, std::size_t n) { return (int)n + 100; }\n#define x \"lu\"\nnamespace legacy { inline const char* f() { return \"ab\"x; } }\nint main() { std::puts(legacy::f()); }"),
    ("ident", "g++-14", "#define VF f\nnamespace legacy { inline const char* g(const char* a) { return a; } }\n#define ADD + 1\nint main() { std::puts(legacy::g(\"ab\")); return 'a'ADD - 98; }"),
    ("file", "g++-14", "namespace legacy { inline const char* f() { return \"at \"__FILE__; } }\nint main() { std::puts(legacy::f() + (std::strlen(legacy::f()) - 5)); }"),
    ("pri", "g++-14", "#include <cinttypes>\nnamespace legacy { inline void f() { std::printf(\"%\"__PRI64_PREFIX\"d\\n\", (int64_t)7); } }\nint main() { legacy::f(); }"),
    ("under-macro", "g++-14", "#define __FMT \"lu\"\nnamespace legacy { inline const char* f() { return \"ab\"__FMT; } }\nint main() { std::puts(legacy::f()); }"),
    ("std-s", "g++-14", "#include <string>\nusing namespace std::literals;\n#define s \"lu\"\nnamespace legacy { inline int f() { auto v = \"ab\"s; return (int)sizeof(v); } }\nint main() { std::printf(\"%d\\n\", legacy::f()); }"),
    ("std-s-bare", "g++-14", "#define s \"lu\"\nnamespace legacy { inline const char* f() { return \"ab\"s; } }\nint main() { std::puts(legacy::f()); }"),
    ("sv-bare", "g++-14", "#define sv \"lu\"\nnamespace legacy { inline const char* f() { return \"ab\"sv; } }\nint main() { std::puts(legacy::f()); }"),
    ("cxx-under", "g++-14", "#define _FMT \"lu\"\nnamespace legacy { inline const char* f() { return \"ab\"_FMT; } }\nint main() { std::puts(legacy::f()); }"),
    ("clang-wno", "clang++-19", "#define VF \"lu\"\nnamespace legacy { inline const char* f() { return \"ab\"VF; } }\nint main() { std::puts(legacy::f()); }"),
];

fn said(compiler: &str, extra: &[&str], src: &Path, out: &Path) -> String {
    let made = std::process::Command::new(compiler).arg("-std=c++17").args(extra).arg(src).arg("-o").arg(out).output().unwrap();
    if !made.status.success() {
        return "does not build".to_owned();
    }
    let ran = proc::program(out).output().unwrap();
    format!("{:?} {:?}", ran.status.code(), String::from_utf8_lossy(&ran.stdout))
}

#[test]
fn zz_review827_literals() {
    let only_one = std::env::var("ZZ_ONLY").ok();
    for &(tag, compiler, body) in LITS {
        if only_one.as_deref().is_some_and(|o| !o.split(',').any(|x| x == tag)) {
            continue;
        }
        let main = format!("#include <cstdio>\n#include <cstddef>\n#include <cstring>\nnamespace acme {{ inline int there() {{ return 0; }} }}\n{body}\n");
        let case = Case::new(&format!("zz827lit-{tag}"), &[("m.cpp", &main)]);
        let wno = tag == "clang-wno";
        let extra: &[&str] = if wno { &["-Wno-reserved-user-defined-literal"] } else { &[] };
        let level = if wno { "\"-Wno-reserved-user-defined-literal\",\"-c\"" } else { "\"-c\"" };
        let by = Compiler { path: format!("/usr/bin/{compiler}").into(), ..clang() };
        let options = ["--closed-world", "--judged-control"];
        let (code, out, ran) = case.run_beside(&by, "c++17", &options, level, &[]);
        let src = ran.root.join("src/m.cpp");
        let before = said(compiler, extra, &src, &ran.root.join("before"));
        let end = if ran.patch.is_empty() {
            let errors: Vec<_> = out.lines().filter(|l| l.contains("error")).take(3).collect();
            format!("NOTHING code={code} stop={:?} {errors:?}", get_str(&ran.summary, "stop_reason"))
        } else {
            apply(&ran.root);
            format!("PUBLISHED code={code} image {}", said(compiler, extra, &src, &ran.root.join("after")))
        };
        eprintln!("ZZ {tag}: source {before}; {end}");
    }
}
