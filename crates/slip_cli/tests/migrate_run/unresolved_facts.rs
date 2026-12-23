//! What could not be resolved is a fact of the unit, at the publication
//! gate (`docs/wp/WP-616.md`, `spec/digest.md` §10): a program whose move
//! changes the function that holds such a fact is not published, and the
//! same program is published where the move changes names only. The proof is
//! the exit value: every program is compiled and run before the move and,
//! where its file changed, after.
//!
//! All programs are the readers of one migration, each in a namespace of its
//! own.
use super::*;

/// `@` is 7 before the move. After it, `f(E{}, 0)` finds the second `f`.
const PROGRAMS: [(&str, &str); 6] = [
    ("unused", "int g() { struct L { M m; ~L() = default; }; return @; }"),
    ("pointer", "int g() { struct L { M m; ~L() = default; }; L *p = nullptr; return p ? 1 : @; }"),
    (
        "trait",
        "int g() { struct L { Z<E> z; ~L() = default; }; \
         return __is_nothrow_destructible(L) ? 7 : 50; }",
    ),
    (
        "nodiscard",
        "template <class T> [[nodiscard]] int h(T) { return 0; }\n\
         template <> int h<int>(int) { return @; }\nint g() { return h(1); }",
    ),
    (
        "member",
        "struct K { template <class T> [[nodiscard]] static int h(T) { return 0; } };\n\
         template <> int K::h<int>(int) { return @; }\nint g() { return K::h(1); }",
    ),
    (
        "parameter",
        "template <class T> int h(T *p __attribute__((nonnull))) { return p ? 0 : 1; }\n\
         template <> int h<int>(int *p) { return p ? @ : 0; }\n\
         int g() { int x = 0; return h(&x); }",
    ),
];

/// Published with another value, in both modes: the function that changes is an
/// instantiation. Its row is a `derived_changed`, which the gate does not
/// reject. WP-609 makes it reject, and moves these into [`PROGRAMS`].
const KNOWN_WRONG: [(&str, &str); 3] = [
    (
        "template",
        "template <class T> int h(T) { struct L { M m; ~L() = default; }; return @T; }\n\
         int g() { return h(E{}); }",
    ),
    (
        "template_member",
        "template <class T> struct K { static int go() { struct L { Z<T> z; ~L() = default; }; \
         return @T; } };\nint g() { return K<E>::go(); }",
    ),
    (
        "template_trait",
        "template <class T> int h(T) { struct L { Z<T> z; ~L() = default; }; \
         return __is_nothrow_destructible(L) ? 7 : 50; }\nint g() { return h(E{}); }",
    ),
];

/// The file `name`: `second` is what `legacy` declares, `f` or another name.
fn text(name: &str, program: &str, second: &str) -> String {
    let value = "(sizeof(f(E{}, 0)) == 1 ? 7 : 50)";
    format!(
        "namespace acme {{ namespace {name} {{\n\
         struct E {{}}; template <class T> char f(const T &, ...);\n}} }}\n\
         namespace legacy {{ namespace {name} {{\n\
         int {second}(const acme::{name}::E &, int);\ninline int used() {{ return 0; }}\n}} }}\n\
         using acme::{name}::E;\n\
         template <class T> struct Z {{ ~Z() noexcept(sizeof(f(T{{}}, 0)) == 1) {{}} }};\n\
         struct M {{ ~M() {{}} }};\n{}\nint main() {{ return g() + legacy::{name}::used(); }}\n",
        program.replace("@T", &value.replace("E{}", "T{}")).replace('@', value)
    )
}

fn exit(root: &Path, file: &str, standard: &str, image: Option<&Path>) -> Option<i32> {
    let program = root.join("program");
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={standard}")).arg("-w");
    if let Some(vfs) = image {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    let output = clang.arg(root.join("src").join(file)).arg("-o").arg(&program).output().unwrap();
    assert!(output.status.success(), "{file}: {output:?}");
    proc::program(&program).status().unwrap().code()
}

fn check(standard: &str) {
    let root = test_root(&format!("wp616-{}", &standard[3..]));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let mut files = Vec::new();
    for (name, program) in PROGRAMS.into_iter().chain(KNOWN_WRONG) {
        for (kind, second) in [("wrong", "f"), ("right", "k")] {
            let name = format!("{name}_{kind}");
            let file = format!("{name}.cpp");
            fs::write(src.join(&file), text(&name, program, second)).unwrap();
            assert_eq!(exit(&root, &file, standard, None), Some(7), "{file}");
            files.push(file);
        }
    }
    let units: Vec<&str> = files.iter().map(String::as_str).collect();
    let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    for (mode, flags) in
        [("ordinary", &[][..]), ("ladders", &["--site-ladders", "--judge-rounds", "20"][..])]
    {
        let at = |name: &str| root.join(format!("{mode}-{name}"));
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "4"]);
        args.extend(os(flags));
        for (flag, path) in [
            ("--db", db.clone()),
            ("--owned", src.clone()),
            ("--store", at("store")),
            ("--patch", at("patch")),
            ("--vfs", at("vfs.json")),
            ("--declared", at("declared")),
            ("--summary", at("summary.json")),
            ("--relative-to", src.clone()),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{standard} {mode}: {out}\n{err}");
        let patch = fs::read_to_string(at("patch")).unwrap();
        for file in &files {
            let moved = patch.lines().any(|l| l == format!("+++ {file}"));
            if file.ends_with("_right.cpp") {
                assert!(moved, "{standard} {mode}: {file} is not published");
                assert!(patch.contains(&format!(
                    "+int main() {{ return g() + acme::{}",
                    &file[..file.len() - 4]
                )));
            }
            let known = KNOWN_WRONG.iter().any(|(name, _)| *file == format!("{name}_wrong.cpp"));
            assert!(moved || !known, "{standard} {mode}: {file} is not published: a cure");
            // A file with a wrong move may keep part of it only when it still
            // does what it did.
            if moved {
                let after = exit(&root, file, standard, Some(&at("vfs.json")));
                let expected = if known { 50 } else { 7 };
                assert_eq!(after, Some(expected), "{standard} {mode}: {file}");
            }
        }
    }
}

#[test]
fn unresolved_facts_are_judged_at_cxx17() {
    check("c++17");
}

#[test]
fn unresolved_facts_are_judged_at_cxx20() {
    check("c++20");
}

#[test]
fn unresolved_facts_are_judged_at_cxx23() {
    check("c++23");
}
