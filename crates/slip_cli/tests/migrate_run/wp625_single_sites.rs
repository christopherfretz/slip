//! WP-625 (`spec/landed/migrate/WP-625.md`): a tie to, or a hold on, something
//! that is no movable unit of the run does not stop the run. The class or the
//! file that is held stays, and everything else moves.
use std::collections::BTreeSet;

use super::*;

pub(super) const ORDINARY: &[&str] = &[];
pub(super) const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "10"];
/// The modes and C++ standards of the runs.
pub(super) const RUNS: [(&str, &[&str], &str); 6] = [
    ("ordinary-17", ORDINARY, "c++17"),
    ("ordinary-20", ORDINARY, "c++20"),
    ("ordinary-23", ORDINARY, "c++23"),
    ("ladders-17", LADDERS, "c++17"),
    ("ladders-20", LADDERS, "c++20"),
    ("ladders-23", LADDERS, "c++23"),
];
pub(super) const OTHER: &str = "namespace legacy { int other() { return 3; } }\n";
pub(super) const OTHER_MOVED: &str = "namespace acme { int other() { return 3; } }";

pub(super) struct Ran {
    pub(super) root: case_scratch::Scratch,
    pub(super) patch: String,
    pub(super) report: Value,
    pub(super) summary: Value,
}

impl Ran {
    pub(super) fn added(&self) -> Vec<&str> {
        let lines = self.patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"));
        lines.map(|l| &l[1..]).collect()
    }

    /// Verify accepts the image, in which the lines of `added` alone are new.
    pub(super) fn publishes(&self, tag: &str, added: &[&str]) {
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"), "{tag}");
        assert_eq!(self.added(), added, "{tag}: {:?}", self.summary);
        wp343_verified(tag, &self.report, &self.patch);
    }

    pub(super) fn frozen(&self) -> usize {
        let frozen = get_field(&self.summary, "frozen_observers").and_then(Value::as_array);
        frozen.map_or(0, <[Value]>::len)
    }
}

fn is_source(file: &&str) -> bool {
    Path::new(file).extension().is_some_and(|e| e == "cpp")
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

/// The exit codes of the program of `tus` in `src` with Clang and with GCC.
fn values(tag: &str, standard: &str, src: &Path, tus: &[&str]) -> [i32; 2] {
    let program = src.join("program");
    [oracle::oracle().link(), proc::program("g++")].map(|mut compiler| {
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
    })
}

/// Migrates `files`, whose program returns `result` before and after the edit with
/// Clang and GCC.
pub(super) fn ran(
    tag: &str,
    run: (&[&str], &str),
    files: &[(&str, &str)],
    policy: &str,
    result: i32,
) -> Ran {
    ran_linked(tag, run, files, &[], policy, [[result; 2]; 2])
}

/// [`ran`] of a program whose image has a wrong value: `after` is its result with Clang
/// and with GCC.
pub(super) fn ran_wrong(
    tag: &str,
    run: (&[&str], &str),
    files: &[(&str, &str)],
    result: i32,
    after: [i32; 2],
) -> Ran {
    ran_linked(tag, run, files, &[], "", [[result; 2], after])
}

/// [`ran`] with symbolic links, as (path, target). The results are those before and after,
/// each with Clang and with GCC.
fn ran_linked(
    tag: &str,
    (options, standard): (&[&str], &str),
    files: &[(&str, &str)],
    links: &[(&str, &str)],
    policy: &str,
    [before, after]: [[i32; 2]; 2],
) -> Ran {
    let tag = format!("wp625-{tag}");
    let policies = test_root(&format!("{tag}-policy"));
    let policy_file = policies.join("policy");
    fs::write(&policy_file, policy).unwrap();
    let mut options = options.to_vec();
    options.extend(["--policy", policy_file.to_str().unwrap()]);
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
        assert_eq!(values(&tag, standard, src, &tus), before, "{tag}: before");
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
        assert_eq!(values(&tag, standard, &image, &tus), after, "{tag}: after");
    };
    let (patch, _, summary) =
        wp343_run_in(&root, &tag, files, &tus, false, None, &options, standard, &on_image);
    let report = verify_image(&root, &tag);
    Ran { root, patch, report, summary }
}

/// The report of `slip verify` on the whole image of the run in `root`: every
/// translation unit is read, the unedited ones too, whose text stays by the
/// declared kept list. `Null` if the run has no image.
pub(super) fn verify_image(root: &Path, tag: &str) -> Value {
    let (src, image, report) = (root.join("src"), root.join("image"), root.join("whole.json"));
    if !image.exists() || !root.join("declared.decl").exists() {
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

pub(super) const THIRD: &str = "#pragma once\n\
    namespace third {\n\
    inline int k(int) { return 7; }\n\
    inline int k(long) { return 8; }\n\
    struct T { int v; };\n\
    template <int N> struct V { int v = N; };\n\
    enum class E { a = 7 };\n\
    }\n";

/// A program whose `m.cpp` returns `result` and is frozen: once `legacy::f` is in
/// `acme`, the call of `f` finds it, and verify refuses the edit.
pub(super) fn frozen_reader(before: &str, result: &str) -> String {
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
            [[7; 2]; 2],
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

/// `dep/dep.h` of the friend programs: `DEPK()` is 4 and names `legacy::B` in a
/// read-only macro body, so what writes it is refused and stays.
pub(super) const HELD: &str = "#pragma once\n\
    namespace legacy { struct B { static constexpr int k() { return 4; } }; }\n\
    #define DEPK() B::k()\n";
pub(super) const APART: &str = "// apart\n// apart\n";
const USED_MOVED: &str = "namespace acme { using other::Elsewhere; using Alias = Reader; }";
pub(super) const UNRELATED: &str = "namespace legacy { int unrelated() { return 0; } }\n";
pub(super) const UNRELATED_MOVED: &str = "namespace acme { int unrelated() { return 0; } }";
/// What the friends run: each reads the private member `z`.
const READER: &str = "template <class C> static int z(const C &c) { return c.z + c.a; }";

/// `a.cpp` with each of `blocks` as text of its own, and a `main` returning `result`.
fn friends(before: &str, blocks: &[&str], after: &str, result: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\n{before}\n{APART}{}\n{APART}{UNRELATED}{APART}{after}\n\
         int main() {{ return {result}; }}\n",
        blocks.join(&format!("\n{APART}"))
    )
}

/// A class that stays (a refused name, or a policy) and names a friend outside the
/// root: the friend moves nowhere, so nothing is tied to it, and it still reads the
/// private member of the class that stays.
#[test]
fn wp625_a_held_class_with_a_friend_outside_the_root_does_not_stop_the_run() {
    let before = format!(
        "struct Reader {{ {READER} }};\n\
         template <int> struct Arg {{ {READER} }};\n\
         namespace other {{ struct Elsewhere {{ {READER} }}; }}\n\
         namespace {{ struct Hidden {{ {READER} }}; }}\n\
         auto closure = [](const auto &c) {{ return c.a + 1; }};\n\
         static int fixed();\n{APART}\
         namespace legacy {{ using other::Elsewhere; using Alias = Reader; }}"
    );
    // The form, the class, its name and the friend's read of it. The closure reads the
    // public member only: GCC 14 gives a closure type that is a friend no access.
    let forms = [
        ("type", "struct F0 { friend Reader; HELD };", "F0", "Reader::z"),
        ("specialization", "struct F1 { friend struct Arg<4>; HELD };", "F1", "Arg<4>::z"),
        ("nested", "struct F2 { struct N { friend Reader; HELD }; };", "F2::N", "Reader::z"),
        (
            "template",
            "template <class T> struct F3 { friend Reader; HELD };",
            "F3<int>",
            "Reader::z",
        ),
        (
            "policy",
            "struct F4 { friend Reader; int a = 4; private: int z = 1; };",
            "F4",
            "Reader::z",
        ),
        ("using", "struct F5 { friend Elsewhere; HELD };", "F5", "other::Elsewhere::z"),
        ("alias", "struct F6 { friend Alias; HELD };", "F6", "Reader::z"),
        (
            "parameter",
            "template <class T> struct F7 { friend T; HELD };",
            "F7<Reader>",
            "Reader::z",
        ),
        ("closure", "struct F8 { friend decltype(closure); HELD };", "F8", "closure"),
        ("unnamed", "struct F9 { friend Hidden; HELD };", "F9", "Hidden::z"),
        ("static", "struct S { friend Reader; friend int ::fixed(); HELD };", "S", "Reader::z"),
        ("global", "struct G { friend struct ::Reader; HELD };", "G", "Reader::z"),
    ];
    let held = "int a = DEPK(); private: int z = 1;";
    let check = |tag: &str,
                 (options, standard): (&[&str], &str),
                 of: &[(&str, &str, &str, &str)]| {
        let blocks: Vec<String> = of
            .iter()
            .map(|f| format!("namespace legacy {{ {} }}", f.1.replace("HELD", held)))
            .collect();
        let blocks: Vec<&str> = blocks.iter().map(String::as_str).collect();
        let reads: Vec<String> =
            of.iter().map(|f| format!("{}(legacy::{}{{}})", f.3, f.2)).collect();
        let after = "static int fixed() { return 0; }";
        // The file's own using-declaration is in no kept list with ladders
        // (`wp625_limit_a_friend_through_the_files_own_using_declaration_in_ladders`).
        let before = match options {
            LADDERS => before.replace("using other::Elsewhere; ", ""),
            _ => before.clone(),
        };
        let main = friends(&before, &blocks, after, &format!("{} + fixed()", reads.join(" + ")));
        let files = [("dep/dep.h", HELD), ("a.cpp", &main), ("b.cpp", OTHER)];
        let result = 5 * i32::try_from(of.len()).unwrap();
        let policy = if of.iter().any(|f| f.0 == "policy") { "stay legacy::F4\n" } else { "" };
        let ran = ran(tag, (options, standard), &files, policy, result);
        // In the ladders the whole file of a refused name stays.
        if options == LADDERS && of.iter().any(|f| f.1.contains("HELD")) {
            return ran.publishes(tag, &[OTHER_MOVED]);
        }
        // The using-declaration and the alias move; a class that names one follows.
        let mut added = vec![USED_MOVED.to_owned()];
        for block in &blocks {
            for name in ["Elsewhere", "Alias"] {
                if block.contains(&format!("friend {name};")) {
                    added.push(block.replace(name, &format!("::acme::{name}")));
                }
            }
        }
        added.extend([UNRELATED_MOVED.to_owned(), OTHER_MOVED.to_owned()]);
        ran.publishes(tag, &added.iter().map(String::as_str).collect::<Vec<_>>());
    };
    for form in forms {
        let tag = format!("friend-{}", form.0);
        check(&tag, (ORDINARY, "c++20"), &[form]);
    }
    for (mode, options, standard) in RUNS {
        let listed = |f: &(&str, &str, &str, &str)| options != LADDERS || f.0 != "using";
        let of: Vec<_> = forms.into_iter().filter(listed).collect();
        check(&format!("friend-all-{mode}"), (options, standard), &of);
    }
}

/// The class that moves beside a friend outside the root, which reads its private
/// member before and after.
#[test]
fn wp625_a_class_moves_away_from_a_friend_outside_the_root() {
    let before = format!("struct Reader {{ {READER} }};\nnamespace acme {{ struct Other {{ }}; }}");
    let class = "namespace legacy { struct F { friend Reader; int a = 4; private: int z = 1; }; }";
    let main = friends(&before, &[class], "", "Reader::z(legacy::F{})");
    for (mode, options, standard) in RUNS {
        let tag = format!("friend-class-moves-{mode}");
        let files = [("dep/dep.h", HELD), ("a.cpp", main.as_str())];
        let ran = ran(&tag, (options, standard), &files, "", 5);
        ran.publishes(
            &tag,
            &[
                &class.replace("legacy", "acme"),
                UNRELATED_MOVED,
                "int main() { return Reader::z(acme::F{}); }",
            ],
        );
    }
}

/// A friend under the root is tied as before, so the class and its friend end on
/// one side: a friend of the root, of a namespace inside it, one kept by a policy,
/// and one that the friend declaration in the class declares first, which belongs
/// to the class's own namespace.
#[test]
fn wp625_a_friend_under_the_root_stays_with_its_class() {
    let held = "int a = DEPK(); private: int z = 1;";
    let free = "int a = 4; private: int z = 1;";
    let forms = [
        (
            "root",
            format!("namespace legacy {{ struct Beside {{ {READER} }}; }}"),
            format!("namespace legacy {{ struct F {{ friend Beside; {held} }}; }}"),
            "legacy::Beside::z(legacy::F{})",
            "",
        ),
        (
            "inside",
            format!("namespace legacy {{ namespace in {{ struct Beside {{ {READER} }}; }} }}"),
            format!(
                "namespace legacy {{ using in::Beside; }}\n{APART}\
                 namespace legacy {{ struct F {{ friend Beside; {held} }}; }}"
            ),
            "legacy::in::Beside::z(legacy::F{})",
            "",
        ),
        (
            "friend-kept",
            format!("namespace legacy {{ namespace in {{ struct Beside {{ {READER} }}; }} }}"),
            format!(
                "namespace legacy {{ using in::Beside; }}\n{APART}\
                 namespace legacy {{ struct F {{ friend Beside; {free} }}; }}"
            ),
            "legacy::in::Beside::z(legacy::F{})",
            "stay legacy::in::Beside\n",
        ),
        (
            "first-declared-class",
            format!("namespace legacy {{ struct F {{ friend struct Later; {held} }}; }}"),
            format!("namespace legacy {{ struct Later {{ {READER} }}; }}"),
            "legacy::Later::z(legacy::F{})",
            "",
        ),
        (
            "first-declared-function",
            format!("namespace legacy {{ struct F {{ friend int later(const F &); {held} }}; }}"),
            "namespace legacy { int later(const F &f) { return f.z + f.a; } }".to_owned(),
            "later(legacy::F{})",
            "",
        ),
    ];
    for (form, first, second, result, policy) in forms {
        let main = friends("struct Later { };", &[&first, &second], "", result);
        for (mode, options, standard) in RUNS {
            if form == "inside" && options == LADDERS {
                // `wp625_limit_a_friend_through_the_files_own_using_declaration_in_ladders`.
                continue;
            }
            let tag = format!("friend-{form}-{mode}");
            let files = [("dep/dep.h", HELD), ("a.cpp", main.as_str()), ("b.cpp", OTHER)];
            let ran = ran(&tag, (options, standard), &files, policy, 5);
            if options == LADDERS && policy.is_empty() {
                ran.publishes(&tag, &[OTHER_MOVED]);
                continue;
            }
            let mut added = vec![UNRELATED_MOVED, OTHER_MOVED];
            // The using-declaration moves alone, and the class names it there.
            let class = second.lines().last().unwrap().replace("friend ", "friend ::acme::");
            if second.contains("using in::Beside;") {
                added.splice(..0, ["namespace acme { using ::legacy::in::Beside; }", &class]);
            }
            ran.publishes(&tag, &added);
        }
    }
}

/// Limit, as before WP-625: with ladders the held file's own using-declaration is in
/// no kept list, here the one through which the class names its friend. The image is
/// right and `not_verified`, by one stale row: the name `legacy::Gl`.
#[test]
fn wp625_limit_a_friend_through_the_files_own_using_declaration_in_ladders() {
    let before = format!(
        "namespace other {{ struct Gl {{ {READER} }}; }}\nnamespace legacy {{ using other::Gl; }}"
    );
    let class = "namespace legacy { struct F { friend Gl; int a = DEPK(); private: int z = 1; }; }";
    let main = friends(&before, &[class], "", "other::Gl::z(legacy::F{})");
    for (mode, options, standard) in &RUNS[3..] {
        let tag = format!("friend-own-using-{mode}");
        let files = [("dep/dep.h", HELD), ("a.cpp", main.as_str()), ("b.cpp", OTHER)];
        let ran = ran(&tag, (options, standard), &files, "", 5);
        assert_eq!(ran.added(), [OTHER_MOVED], "{tag}");
        assert_eq!(get_str(&ran.report, "verdict"), Some("not_verified"), "{tag}");
        assert_eq!(stale(&ran.report), ["legacy::Gl"], "{tag}");
    }
}

/// The names of the stale declared rows of a verify report.
pub(super) fn stale(report: &Value) -> Vec<&str> {
    let rows = get_field(report, "agreement").and_then(|a| get_field(a, "stale"));
    let rows = rows.and_then(Value::as_array).into_iter().flatten();
    rows.flat_map(|row| get_field(row, "entities").and_then(Value::as_array).unwrap())
        .map(|entity| get_str(entity, "name").unwrap())
        .collect()
}

/// Limit, as before WP-625 and owned by WP-655: a class of an owned file whose friend
/// function only a read-only header declares otherwise stops the run in the survey,
/// before the fold, though nothing is held. Once an owned file defines the function
/// too, the run publishes.
#[test]
fn wp625_limit_a_friend_function_of_a_read_only_header_stops_the_run() {
    let class = "namespace legacy { struct F { friend int cf(int); int a = 4; }; }";
    for (form, declared, defined) in [
        ("plain", "namespace legacy { inline int cf(int) { return 5; } }", false),
        ("c", "namespace legacy { extern \"C\" inline int cf(int) { return 5; } }", false),
        ("plain-defined", "namespace legacy { int cf(int); }", true),
        ("c-defined", "namespace legacy { extern \"C\" int cf(int); }", true),
    ] {
        let definition = match (defined, form) {
            (false, _) => "",
            (_, "plain-defined") => "namespace legacy { int cf(int) { return 5; } }",
            _ => "namespace legacy { extern \"C\" int cf(int) { return 5; } }",
        };
        let dep = format!("#pragma once\n{declared}\n");
        let main = friends("", &[class], definition, "legacy::cf(legacy::F{}.a)");
        for (mode, options, standard) in RUNS {
            let tag = format!("friend-read-only-{form}-{mode}");
            let files = [("dep/dep.h", dep.as_str()), ("a.cpp", &main), ("b.cpp", OTHER)];
            if defined {
                let ran = ran(&tag, (options, standard), &files, "", 5);
                assert_eq!(ran.frozen(), 0, "{tag}");
                assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert!(ran.added().contains(&OTHER_MOVED), "{tag}: {}", ran.patch);
                wp343_verified(&tag, &ran.report, &ran.patch);
                continue;
            }
            let (code, text) = stopped(&tag, (options, standard), &files, 5);
            assert_eq!(code, 1, "{tag}: {text}");
            assert!(text.contains(FRIEND_STOP), "{tag}: {text}");
            assert!(
                text.contains("(fold_error), plan refused, 0 changed file(s)"),
                "{tag}: {text}"
            );
        }
    }
}

const FRIEND_STOP: &str = "a.cpp but is recorded as no member of any opening and not as outside \
    one; its text could not be moved or kept (spec/migrate.md §2.2, kind 3)";

/// The exit code and output of a run of `files` that stops. Their program returns
/// `result`.
pub(super) fn stopped(
    tag: &str,
    (options, standard): (&[&str], &str),
    files: &[(&str, &str)],
    result: i32,
) -> (i32, String) {
    let root = test_root(&format!("wp625-{tag}"));
    let src = root.join("src");
    for (path, text) in files {
        let path = src.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let tus: Vec<&str> = files.iter().map(|f| f.0).filter(is_source).collect();
    assert_eq!(values(tag, standard, &src, &tus), [result; 2], "{tag}");
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &tus, standard);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--store", &root.join("store")),
        ("--patch", &root.join("final.patch")),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(os(options));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    (code, format!("{out}\n{err}"))
}
