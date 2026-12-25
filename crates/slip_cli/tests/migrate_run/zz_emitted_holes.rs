//! Programs that a run with the comparison publishes, and whose value changes.
//! Each test states what is wanted, that nothing is published, and fails today.
//! The values are those of `-O2` with g++ 13 and 14, C++20, before and after.
use super::*;

const TYPE: &str = "namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
inline int one() { return 1; }
}
namespace acme { namespace { typedef int S; } }
";
const SAY: &str = "const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
";

/// `commands`: the arguments between the compiler and the file. Each `.cpp`
/// has the first, `m.cpp` has all.
fn publishes_nothing(
    tag: &str,
    compiler: &str,
    main: &str,
    extra: &[(&str, &str)],
    commands: &[&[&str]],
    before: impl Fn(&Path),
) {
    let root = test_root(&format!("zz-holes-{tag}-{}", compiler.rsplit('/').next().unwrap()));
    let mode = (&["--judged-control"][..], "c++20");
    let (_, said) = run_text(&root, "40", main, "", extra, mode, |db| {
        let src = db.parent().unwrap().join("src");
        let src = if src.is_dir() { src } else { db.parent().unwrap().to_owned() };
        before(&src);
        let mut rows = Vec::new();
        let mut row = |file: &str, args: &[&str]| {
            let args: Vec<String> = [compiler, "-std=c++20"]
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
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert_eq!(patch, "", "{tag}: published\n{said}");
}

fn each_gcc(run: impl Fn(&str)) {
    for compiler in gccs("a hole of the comparison") {
        run(compiler.path.to_str().unwrap());
    }
}

/// 7 before and 50 after. The first text follows the rename. The other is
/// another text, and is accepted for the change that verify saw in the first.
#[test]
fn zz_a_text_that_no_rename_explains_is_a_difference() {
    let main = format!(
        "{SAY}{TYPE}inline const char *which(legacy::v1::S *) {{ return \"seven\"; }}
inline const char *which(void *) {{ return \"fifty\"; }}
int main() {{
  struct legacy::S *p = nullptr;
  int n = SAID(legacy::one());
  last = which(p);
  return last[0] == 's' ? 7 : 50 * n;
}}
"
    );
    each_gcc(|gcc| publishes_nothing("text", gcc, &main, &[], &[&["-O2"]], |_| {}));
}

/// 13 before and 11 after: by chance the lengths of `legacy::one()` and of
/// `acme::one()`.
#[test]
fn zz_a_value_that_equals_a_length_is_a_difference() {
    let main = format!(
        "{SAY}{TYPE}inline int which(legacy::v1::S *) {{ return 13; }}
inline int which(void *) {{ return 11; }}
int main() {{ struct legacy::S *p = nullptr; SAID(legacy::one()); return which(p); }}
"
    );
    each_gcc(|gcc| publishes_nothing("length", gcc, &main, &[], &[&["-O2"]], |_| {}));
}

/// 7 before and 50 after. `c++filt` prints `int f<int>(int)` for both of
/// `_Z1fIiEiT_` and `_Z1fIiEii`.
#[test]
fn zz_a_call_of_the_other_template_that_the_demangler_prints_alike_is_a_difference() {
    let api = "template <class T> int f(T);\ntemplate <class T> int f(int);\n";
    let library = "#include \"dep/api.h\"
template <class T> __attribute__((noinline)) int f(T) { return 7; }
template <class T> __attribute__((noinline)) int f(int) { return 50; }
int use() { return f(1) + f<int>(1); }
";
    let main = format!(
        "#include \"dep/api.h\"\n{TYPE}char kind(legacy::v1::S *);
long kind(void *);
int main() {{
  struct legacy::S *p = nullptr;
  if constexpr (sizeof(kind(p)) == 1) return f(1);
  else return f<int>(1);
}}
"
    );
    let extra = [("dep/api.h", api), ("library.cpp", library)];
    each_gcc(|gcc| publishes_nothing("template", gcc, &main, &extra, &[&["-O2"]], |_| {}));
}

/// 50 before and 7 after (at `-O0` 7 and 50). The objects of a section are read
/// by their place in it, and the instantiation that is now earlier is not the
/// first of the section.
#[test]
fn zz_another_order_of_the_objects_in_a_named_section_is_a_difference() {
    let dep = "#pragma once
template <class T, class U> struct Second { using type = U; };
template <class T> using Early = typename Second<T, long>::type;
template <class T> struct St { __attribute__((section(\"regset\"), used)) static int v; };
template <class T> int St<T>::v = sizeof(T) == 1 ? 1 : sizeof(T) == 2 ? 2 : sizeof(T) == 4 ? 7 : 50;
extern int __start_regset[];
template <class T> struct K { static constexpr int *p = &St<Early<T>>::v; char c[p ? 1 : 2]; };
struct B {};
constexpr int hit(const B &) { return 1; }
namespace acme { constexpr int hit(const K<int> &) { return 1; } }
";
    let main = "#include \"dep/d.h\"
int *zeroth = &St<char>::v;
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
int *first = &St<int>::v;
int *second = &St<long>::v;
int size = sizeof(K<int>);
int *last = &St<short>::v;
int main() { return __start_regset[1]; }
";
    each_gcc(|gcc| {
        publishes_nothing("section", gcc, main, &[("dep/d.h", dep)], &[&["-O2"]], |_| {});
    });
}

/// 7 before and 50 after, once the header is precompiled again. Both compiles
/// read the precompiled header of the source and not the changed file.
#[test]
fn zz_a_compile_of_the_image_that_does_not_read_the_changed_file_is_refused() {
    let all = format!(
        "#pragma once\n{TYPE}inline int which(legacy::v1::S *) {{ return 7; }}
inline int which(void *) {{ return 50; }}
inline int run() {{ struct legacy::S *p = nullptr; return which(p); }}
"
    );
    let main = "#include <all.h>\nint main() { return run(); }\n";
    for gcc in gccs("a precompiled header") {
        let flags: &[&str] = &["-O2", "-I@SRC@/../pch", "-I@SRC@"];
        let path = gcc.path.to_str().unwrap();
        publishes_nothing("pch", path, main, &[("all.h", &all)], &[flags], |src| {
            let pch = src.parent().unwrap().join("pch");
            fs::create_dir_all(&pch).unwrap();
            let mut run = (gcc.build)();
            run.args(["-std=c++20", "-O2", "-x", "c++-header"]).arg(src.join("all.h"));
            let out = run.arg("-o").arg(pch.join("all.h.gch")).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        });
    }
}

/// 7 before and 50 after for the program of the second command. The front end
/// does not take its option, so no judge sees that command, and the run says
/// `refusal_free` with status 0.
#[test]
fn zz_a_command_that_the_front_end_does_not_take_is_refused_by_name() {
    let main = "namespace acme { template <class T> int pick(T *) { return 50; } }
namespace legacy { struct S { int v; }; }
int pick(void *) { return 7; }
legacy::S s;
#ifdef OTHER
int main() { return pick(&s); }
#else
int main() { return 7; }
#endif
";
    each_gcc(|gcc| {
        let commands: &[&[&str]] = &[&["-O2"], &["-DOTHER", "-fprofile-generate"]];
        publishes_nothing("left-out", gcc, main, &[], commands, |_| {});
    });
}

/// 7 before and 50 after, for the program reads the name of the type. Such a
/// text follows the rename: the run may publish it, and has to list it.
#[test]
fn zz_a_type_name_that_follows_the_rename_is_listed() {
    let main = "#include <typeinfo>
namespace legacy { struct S { int v; }; }
int main() { return typeid(legacy::S).name()[1] == '6' ? 7 : 50; }
";
    each_gcc(|gcc| {
        let root = test_root(&format!("zz-holes-typeid-{}", gcc.rsplit('/').next().unwrap()));
        let mode = (&["--judged-control"][..], "c++20");
        run_text(&root, "40", main, "", &[], mode, |db| compiled_by(db, gcc));
        let summary = fs::read_to_string(root.join("summary.json")).unwrap();
        assert!(summary.contains("legacy1S"), "not listed\n{summary}");
    });
}

/// 7 before and 50 after. The two texts are literals of the source, which no
/// rename changes. The image takes the other overload, and its text reads like
/// the old one with the name moved.
#[test]
fn zz_a_literal_that_only_looks_renamed_is_a_difference() {
    let main = format!(
        "const char *volatile last;
{TYPE}inline const char *which(legacy::v1::S *) {{ return \"legacy::one() was asked\"; }}
inline const char *which(void *) {{ return \"acme::one() was asked\"; }}
int main() {{
  struct legacy::S *p = nullptr;
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}}
"
    );
    each_gcc(|gcc| publishes_nothing("literal", gcc, &main, &[], &[&["-O2"]], |_| {}));
}
