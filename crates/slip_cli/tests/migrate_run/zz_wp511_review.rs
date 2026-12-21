//! Review probes: an alias that is accepted while it changes what a
//! third reader resolves at template instantiation (dependent ADL).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const CALL: &str = "int value = legacy::Name(42);";
const FN: &str = "namespace legacy { inline int Name(int){return 1;} }\n";
const ADL_DEFS: &str = "namespace legacy { struct Arg {}; }\n\
namespace acme { constexpr int Name(legacy::Arg){return 7;} }\n";

fn run(root: &Path, definitions: &str, policy: &str, files: &[(&str, &str)]) -> Value {
    run_gen(root, definitions, CALL, policy, files)
}

fn run_gen(
    root: &Path,
    definitions: &str,
    generated: &str,
    policy: &str,
    files: &[(&str, &str)],
) -> Value {
    let header = format!("{definitions}namespace legacy {{ inline int other(){{return 4;}} }}\n");
    let mut inputs = vec![("def.h", header.as_str()), ("gen.inc", generated)];
    inputs.extend_from_slice(files);
    let rebuilt = root.join("src/gen.inc");
    let declared = root.join("declared");
    let options = vec![
        "--site-ladders",
        "--rebuilt",
        rebuilt.to_str().unwrap(),
        "--declared",
        declared.to_str().unwrap(),
    ];
    run_with_options(
        root,
        "10",
        "#include \"def.h\"\n#include \"gen.inc\"\n",
        policy,
        &inputs,
        &options,
    )
}

fn clang(tag: &str, root: &Path, tus: &[&str]) -> bool {
    let mut ok = true;
    for tu in tus {
        let output = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(format!("-I{}", root.join("src").display()))
            .arg("-ivfsoverlay")
            .arg(root.join("vfs.json"))
            .arg(root.join("src").join(tu))
            .output()
            .unwrap();
        eprintln!(
            "{tag}: clang post-image {tu}: success={} {}",
            output.status.success(),
            String::from_utf8_lossy(&output.stderr)
        );
        ok &= output.status.success();
    }
    ok
}

// Two moving overloads in two headers; the qualified call in generated
// text picks the second. An import anchored after the first header's root
// would bring only Name(long). Accepting that image is a wrong answer.
#[test]
fn zz_wp511_overload_split_across_headers() {
    let root = test_root("zz-wp511-split");
    let files = [
        ("a.h", "namespace legacy { constexpr int Name(long){return 1;} }\n"),
        ("b.h", "namespace legacy { constexpr int Name(int){return 2;} }\n"),
    ];
    let result = run_gen(
        &root,
        "#include \"a.h\"\n#include \"b.h\"\n",
        "static_assert(legacy::Name(42) == 2);",
        "",
        &files,
    );
    let ladder = report(&result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let count = get_u64(&result, "alias_count");
    eprintln!("split: stop={:?} alias_count={count:?}", get_str(&result, "stop_reason"));
    eprintln!("split: repairs={:?}", rows(ladder, "repairs"));
    eprintln!("split: aliases={:?}", rows(ladder, "aliases"));
    for b in rows(ladder, "blame") {
        eprintln!("split: blame refutations={:?}", rows(b, "refutations"));
    }
    eprintln!("split: patch=\n{patch}");
    if count == Some(1) {
        assert!(clang("split", &root, &["m.cpp"]), "split: accepted image fails clang");
    }
}

fn judge(tag: &str, third: &str) {
    let root = test_root(&format!("zz-wp511-{tag}"));
    let source = format!("#include \"def.h\"\n{third}\n");
    let result =
        run(&root, &format!("{ADL_DEFS}{FN}"), "stay legacy::Arg\n", &[("third.cpp", &source)]);
    let ladder = report(&result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let count = get_u64(&result, "alias_count");
    eprintln!("{tag}: stop={:?} alias_count={count:?}", get_str(&result, "stop_reason"));
    eprintln!("{tag}: repairs={:?}", rows(ladder, "repairs"));
    eprintln!("{tag}: aliases={:?}", rows(ladder, "aliases"));
    eprintln!("{tag}: patch=\n{patch}");
    if count == Some(1) {
        for tu in ["m.cpp", "third.cpp"] {
            let output = oracle::oracle()
                .compile()
                .args(["-std=c++20", "-fsyntax-only"])
                .arg(format!("-I{}", root.join("src").display()))
                .arg("-ivfsoverlay")
                .arg(root.join("vfs.json"))
                .arg(root.join("src").join(tu))
                .output()
                .unwrap();
            eprintln!(
                "{tag}: clang post-image {tu}: success={} {}",
                output.status.success(),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
    assert_eq!(count, Some(0), "{tag}: alias accepted although third.cpp's resolution changes");
}

// Dependent unqualified call: ADL at the point of instantiation sees the
// using-declaration in `legacy` and picks acme::Name(legacy::Arg) (7)
// where the pre-image picked ::Name<T> (0). Clang accepts both images.
#[test]
fn zz_wp511_template_instantiation_adl_change_is_rejected() {
    judge(
        "tmpl-adl",
        "template<class T> constexpr int Name(const T&){return 0;}\n\
         template<class T> constexpr int call(T t){ return Name(t); }\n\
         int probe(){ return call(legacy::Arg{}); }",
    );
}

// The same, made visible to Clang: the post-image fails the assertion.
#[test]
fn zz_wp511_template_instantiation_adl_change_static_assert() {
    judge(
        "tmpl-adl-sa",
        "template<class T> constexpr int Name(const T&){return 0;}\n\
         template<class T> constexpr int call(T t){ return Name(t); }\n\
         static_assert(call(legacy::Arg{}) == 0);",
    );
}

// Control: the same change without a template.
#[test]
fn zz_wp511_plain_adl_change_control() {
    judge(
        "plain-adl",
        "template<class T> constexpr int Name(const T&){return 0;}\n\
         constexpr int call(legacy::Arg t){ return Name(t); }\n\
         int probe(){ return call(legacy::Arg{}); }",
    );
}

// Two sites name two moving overloads of one name declared in two headers.
// The brief asks for one insertion per name; print what is emitted.
#[test]
fn zz_wp511_two_overloads_one_name_insertions() {
    let root = test_root("zz-wp511-two");
    let files = [
        ("a.h", "namespace legacy { inline int Name(long){return 1;} }\n"),
        ("b.h", "namespace legacy { inline int Name(int){return 2;} }\n"),
    ];
    let result = run_gen(
        &root,
        "#include \"a.h\"\n#include \"b.h\"\n",
        "int x1 = legacy::Name(1L);\nint x2 = legacy::Name(42);",
        "",
        &files,
    );
    let ladder = report(&result);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let count = get_u64(&result, "alias_count");
    eprintln!("two: stop={:?} alias_count={count:?}", get_str(&result, "stop_reason"));
    for r in rows(ladder, "repairs") {
        eprintln!("two: repair kind={:?} lo={:?} insertion={:?} text={:?}",
            get_str(r, "kind"), get_u64(r, "lo"), r.get("insertion"), get_str(r, "text"));
    }
    for b in rows(ladder, "blame") {
        eprintln!("two: blame refutations={:?}", rows(b, "refutations"));
    }
    eprintln!("two: aliases={:?}", rows(ladder, "aliases"));
    eprintln!("two: patch=\n{patch}");
    assert!(patch.matches("using ").count() <= 1, "two insertions for one name:\n{patch}");
}
