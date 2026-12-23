//! WP-625 (`spec/landed/migrate/WP-625.md`): a tie to, or a hold on, something
//! that is no movable unit of the run does not stop the run. The class or the
//! file that is held stays, and everything else moves.
use std::collections::BTreeSet;

use super::*;

const ORDINARY: &[&str] = &[];
const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "10"];
/// The modes and C++ standards of the runs.
const RUNS: [(&str, &[&str], &str); 6] = [
    ("ordinary-17", ORDINARY, "c++17"),
    ("ordinary-20", ORDINARY, "c++20"),
    ("ordinary-23", ORDINARY, "c++23"),
    ("ladders-17", LADDERS, "c++17"),
    ("ladders-20", LADDERS, "c++20"),
    ("ladders-23", LADDERS, "c++23"),
];
const OTHER: &str = "namespace legacy { int other() { return 3; } }\n";
const OTHER_MOVED: &str = "namespace acme { int other() { return 3; } }";

struct Ran {
    patch: String,
    report: Value,
    summary: Value,
}

impl Ran {
    fn added(&self) -> Vec<&str> {
        let lines = self.patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"));
        lines.map(|l| &l[1..]).collect()
    }

    /// Verify accepts the image, in which the lines of `added` alone are new.
    fn publishes(&self, tag: &str, added: &[&str]) {
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"), "{tag}");
        assert_eq!(self.added(), added, "{tag}: {:?}", self.summary);
        wp343_verified(tag, &self.report, &self.patch);
    }

    fn frozen(&self) -> usize {
        let frozen = get_field(&self.summary, "frozen_observers").and_then(Value::as_array);
        frozen.map_or(0, |f| f.len())
    }
}

/// The files of the image `vfs` names, as (path, content).
fn image_files(at: &Path, entry: &Value, out: &mut Vec<(PathBuf, PathBuf)>) {
    let at = at.join(get_str(entry, "name").unwrap());
    if let Some(content) = get_str(entry, "external-contents") {
        out.push((at.clone(), content.into()));
    }
    for inner in get_field(entry, "contents").and_then(Value::as_array).into_iter().flatten() {
        image_files(&at, inner, out);
    }
}

/// The exit code of the program of `tus` in `src`, the same with Clang and GCC.
fn value(tag: &str, standard: &str, src: &Path, tus: &[&str]) -> i32 {
    let program = src.join("program");
    let codes = [oracle::oracle().link(), proc::program("g++")].map(|mut compiler| {
        let output = compiler
            .args([&format!("-std={standard}"), "-w"])
            .arg(format!("-I{}", src.display()))
            .args(tus.iter().map(|tu| src.join(tu)))
            .arg("-o")
            .arg(&program)
            .output()
            .unwrap();
        assert!(output.status.success(), "{tag}: {}", String::from_utf8_lossy(&output.stderr));
        proc::program(&program).status().unwrap().code().unwrap()
    });
    assert_eq!(codes[0], codes[1], "{tag}: Clang and GCC");
    codes[0]
}

/// Migrates `files`, whose program returns `result` before and after the edit with
/// Clang and GCC.
fn ran(tag: &str, run: (&[&str], &str), files: &[(&str, &str)], policy: &str, result: i32) -> Ran {
    ran_linked(tag, run, files, &[], policy, result)
}

/// [`ran`] with symbolic links, as (path, target).
fn ran_linked(
    tag: &str,
    (options, standard): (&[&str], &str),
    files: &[(&str, &str)],
    links: &[(&str, &str)],
    policy: &str,
    result: i32,
) -> Ran {
    let tag = format!("wp625-{tag}");
    let policies = test_root(&format!("{tag}-policy"));
    let policy_file = policies.join("policy");
    fs::write(&policy_file, policy).unwrap();
    let mut options = options.to_vec();
    options.extend(["--policy", policy_file.to_str().unwrap()]);
    let is_source = |f: &&str| Path::new(f).extension().is_some_and(|e| e == "cpp");
    let tus: Vec<&str> = files.iter().map(|f| f.0).filter(is_source).collect();
    let root = test_root(&tag);
    let link_in = |dir: &Path| {
        for (path, target) in links {
            fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(target, dir.join(path)).unwrap();
        }
    };
    link_in(&root.join("src"));
    let on_image = |src: &Path, vfs: &Path| {
        assert_eq!(value(&tag, standard, src, &tus), result, "{tag}: before");
        if !vfs.exists() {
            return;
        }
        let overlay = json::parse(&fs::read(vfs).unwrap()).unwrap();
        let mut edited = Vec::new();
        for root in get_field(&overlay, "roots").and_then(Value::as_array).unwrap() {
            image_files(Path::new(""), root, &mut edited);
        }
        let image = root.join("image");
        for (path, text) in files {
            let path = image.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        link_in(&image);
        for (path, content) in edited {
            fs::copy(content, image.join(path.strip_prefix(src).unwrap())).unwrap();
        }
        assert_eq!(value(&tag, standard, &image, &tus), result, "{tag}: after");
    };
    let (patch, _, summary) =
        wp343_run_in(&root, &tag, files, &tus, false, None, &options, standard, &on_image);
    let report = verify_image(&root, &tag);
    Ran { patch, report, summary }
}

/// The report of `slip verify` on the whole image of the run in `root`: every
/// translation unit is read, the unedited ones too, whose text stays by the
/// declared kept list. `Null` if the run has no image.
fn verify_image(root: &Path, tag: &str) -> Value {
    let (src, image, report) = (root.join("src"), root.join("image"), root.join("whole.json"));
    if !image.exists() {
        return Value::Null;
    }
    let store = root.join("whole-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", &src.join("compile_commands.json")),
        ("--store", &store),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let mut args = os(&["verify", "--plan", plan, "--findings", "20", "-j", "1"]);
    for (flag, path) in [
        ("--store", &store),
        ("--declared", &root.join("declared.decl")),
        ("--root", &src),
        ("--post", &image),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    json::parse(&fs::read(&report).unwrap()).unwrap()
}

const THIRD: &str = "#pragma once\n\
    namespace third {\n\
    inline int k(int) { return 7; }\n\
    inline int k(long) { return 8; }\n\
    struct T { int v; };\n\
    template <int N> struct V { int v = N; };\n\
    enum class E { a = 7 };\n\
    }\n";

/// A program whose `m.cpp` returns `result` and is frozen: once `legacy::f` is in
/// `acme`, the call of `f` finds it, and verify refuses the edit.
fn frozen_reader(before: &str, result: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\n{before}\
         namespace acme {{ struct R {{ }}; char f(R, long); }}\n\
         namespace legacy {{ int f(acme::R, int); }}\n\
         int h() {{ using namespace legacy; return {result}; }}\n\
         int main() {{ return sizeof(f(acme::R{{}}, 0)) == 1 ? h() : 50; }}\n"
    )
}

/// The frozen file keeps its own text only. Each name it uses is declared in a
/// read-only header alone, by a declaration that moves nowhere: a
/// using-declaration of a function, a type or a template, two of them together, a
/// namespace alias, a function with C linkage and, from C++20, a `using enum`; a
/// function of the header itself is the control.
#[test]
fn wp625_a_frozen_file_that_uses_read_only_declarations_does_not_stop_the_run() {
    let forms = [
        ("function", "using third::k;", "k(7)"),
        ("qualified", "using third::k;", "legacy::k(7)"),
        ("type", "using third::T;", "T{7}.v"),
        ("template", "using third::V;", "V<7>{}.v"),
        ("several", "using third::k; using third::T;", "k(T{7}.v)"),
        ("alias", "namespace al = third;", "al::k(7)"),
        ("c-linkage", "extern \"C\" inline int ck(int) { return 7; }", "ck(7)"),
        ("using-enum", "using enum third::E;", "static_cast<int>(a)"),
        ("own", "inline int own(int) { return 7; }", "own(7)"),
    ];
    let program = |of: &[(&str, &str, &str)]| {
        let declared: BTreeSet<&str> = of.iter().map(|f| f.1).collect();
        let declared: Vec<&str> = declared.into_iter().collect();
        let results: Vec<&str> = of.iter().map(|f| f.2).collect();
        let dep = format!("{THIRD}namespace legacy {{ {} }}\n", declared.join("\n"));
        (dep, frozen_reader("", &results.join(" + ")))
    };
    let check = |tag: &str, run, of: &[(&str, &str, &str)]| {
        let (dep, main) = program(of);
        let files = [("dep/dep.h", dep.as_str()), ("m.cpp", &main), ("b.cpp", OTHER)];
        let ran = ran(tag, run, &files, "", 7 * i32::try_from(of.len()).unwrap());
        assert_eq!(ran.frozen(), 1, "{tag}: {:?}", ran.summary);
        ran.publishes(tag, &[OTHER_MOVED]);
    };
    for form in forms {
        let tag = format!("read-only-{}", form.0);
        check(&tag, (ORDINARY, "c++20"), &[form]);
    }
    // All of them together: a `using enum` is C++20.
    for (mode, options, standard) in RUNS {
        let old = standard == "c++17";
        let of: Vec<_> = forms.into_iter().filter(|f| !old || f.0 != "using-enum").collect();
        let of: Vec<_> = of.into_iter().filter(|f| f.0 != "several").collect();
        check(&format!("read-only-all-{mode}"), (options, standard), &of);
    }
}

/// A unit that an owned file writes beside the read-only one is held by a frozen
/// file that names it: the owned declaration stays with the file's own text.
#[test]
fn wp625_a_unit_declared_in_both_kinds_of_file_stays_for_a_frozen_reader() {
    let dep = format!(
        "{THIRD}namespace legacy {{ using third::k; inline int own(int) {{ return 7; }} }}\n"
    );
    for (mode, options, standard) in RUNS {
        let run = (options, standard);
        // The owned header that writes the unit is read by the frozen file alone.
        for (form, declaration, result) in [
            ("reopened", "inline int more(int) { return 7; }", "k(7) + more(0)"),
            ("using", "using third::k;", "k(7) + 7"),
            ("function", "int own(int);", "own(0) + 7"),
        ] {
            if form == "using" && options == LADDERS {
                // `wp625_limit_a_frozen_file_keeps_a_declaration_no_kept_list_has`.
                continue;
            }
            let tag = format!("both-{form}-{mode}");
            let header = format!(
                "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {{ {declaration} }}\n"
            );
            let main = frozen_reader("#include \"both.h\"\n", result);
            let files = [
                ("dep/dep.h", dep.as_str()),
                ("both.h", &header),
                ("m.cpp", &main),
                ("b.cpp", OTHER),
            ];
            let ran = ran(&tag, run, &files, "", 14);
            assert_eq!(ran.frozen(), 1, "{tag}");
            ran.publishes(&tag, &[OTHER_MOVED]);
        }
    }
}

/// Another translation unit repeats the header's using-declaration. The frozen
/// file does not read that text, so it holds none of it: the repeated declaration
/// moves, as it does beside a reader that is not frozen.
#[test]
fn wp625_a_frozen_file_holds_no_declaration_it_does_not_read() {
    let dep = format!("{THIRD}namespace legacy {{ using third::k; }}\n");
    let main = frozen_reader("int b();\n", "k(7) + b()");
    let other = "#include \"dep/dep.h\"\n\
        namespace legacy { using third::k; }\n\
        // apart\n// apart\n\
        namespace legacy { inline int through() { return k(7); } }\n\
        int b() { return legacy::through() + legacy::k(0); }\n";
    for (mode, options, standard) in RUNS {
        let tag = format!("repeated-{mode}");
        let files = [("dep/dep.h", dep.as_str()), ("m.cpp", &main), ("b.cpp", other)];
        let ran = ran(&tag, (options, standard), &files, "", 21);
        assert_eq!(ran.frozen(), 1, "{tag}");
        ran.publishes(
            &tag,
            &[
                "namespace acme { using third::k; }",
                "namespace acme { inline int through() { return k(7); } }",
                "int b() { return acme::through() + acme::k(0); }",
            ],
        );
    }
}

/// One header under two paths, one of them in the read-only directory, is one
/// file, and its real path decides: the link reads as what it points to.
#[test]
fn wp625_a_header_with_an_owned_and_a_read_only_path_has_one_class() {
    let header = format!("{THIRD}namespace legacy {{ using third::k; }}\n");
    for (tag, real, link, target) in [
        ("read-only", "dep/dep.h", "own.h", "dep/dep.h"),
        ("owned", "own.h", "dep/dep.h", "../own.h"),
    ] {
        let main = frozen_reader("", "k(7)");
        let other = format!("#include \"own.h\"\n{OTHER}");
        let files = [(real, header.as_str()), ("m.cpp", &main), ("b.cpp", &other)];
        let ran = ran_linked(
            &format!("two-paths-{tag}"),
            (ORDINARY, "c++20"),
            &files,
            &[(link, target)],
            "",
            7,
        );
        assert_eq!(ran.frozen(), 1, "{tag}");
        ran.publishes(tag, &[OTHER_MOVED]);
    }
}

/// Limit, as before WP-625: a frozen file's own `static_assert`, using-directive or
/// `using enum` that shares a block with nothing that stays is in no kept list, and
/// with ladders neither is its using-declaration. The image is right and
/// `not_verified`.
#[test]
fn wp625_limit_a_frozen_file_keeps_a_declaration_no_kept_list_has() {
    let dep = format!("{THIRD}namespace legacy {{ using third::k; }}\n");
    for (form, declaration, options) in [
        ("assert", "static_assert(sizeof(int) == 4);", ORDINARY),
        ("directive", "using namespace third;", ORDINARY),
        ("using-enum", "using enum third::E;", ORDINARY),
        ("using", "using third::T;", LADDERS),
    ] {
        let tag = format!("frozen-own-{form}");
        let main = frozen_reader(&format!("namespace legacy {{ {declaration} }}\n"), "k(7)");
        let files = [("dep/dep.h", dep.as_str()), ("m.cpp", &main), ("b.cpp", OTHER)];
        let ran = ran(&tag, (options, "c++20"), &files, "", 7);
        assert_eq!(ran.frozen(), 1, "{tag}");
        assert_eq!(ran.added(), [OTHER_MOVED], "{tag}");
        assert_eq!(get_str(&ran.report, "verdict"), Some("not_verified"), "{tag}");
    }
}
