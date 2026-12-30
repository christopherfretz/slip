//! What a block-scope directive, alias or using-declaration names is part of
//! its function (`spec/digest-kinds.md` §2.4; WP-602): a run does not publish
//! one that names another entity, and still publishes the right ones. The
//! exceptions are the tests called `known_wrong_*` and `lost_move_*`.
use slip_model::Shard;

use super::derived_rows::rejecting;
use super::wp329_retained_spelling::verify;
use super::wp463_ladders::{report, rows};
use super::*;

#[path = "../common/block_scope_closures.rs"]
mod closures;
use closures::beside_another;

const LL: [&str; 2] = ["llvm::sys", "llvm::msys"];
const MODES: [bool; 2] = [false, true];
const ENGINE: (&str, &[&str]) = ("engine", &["--judged-control", "--judge-rounds", "40"]);
/// The same without the comparison of the compiled code.
const ENGINE_BY_RECORDS: (&str, &[&str]) =
    ("engine-records", &["--judged-control", "--judge-rounds", "40", "--records-only"]);
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

struct Ran {
    root: case_scratch::Scratch,
    summary: Value,
}

fn mains<'a>(files: &[(&'a str, &str)]) -> Vec<&'a str> {
    let main = |name: &&str| Path::new(name).extension().is_some_and(|e| e == "cpp");
    files.iter().map(|f| f.0).filter(main).collect()
}

/// Where a program's file lies. `dep.h` is a dependency's: it is outside
/// `src`, which alone is owned.
fn place(root: &Path, name: &str) -> PathBuf {
    root.join(if name == "dep.h" { "dep" } else { "src" }).join(name)
}

/// Clang's value of the program, on disk or in the run's image.
fn value(root: &Path, standard: &str, files: &[(&str, &str)], image: bool) -> i32 {
    let src = root.join("src");
    let program = root.join(if image { "post" } else { "pre" });
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={standard}")).arg("-I").arg(&src).arg("-I").arg(root.join("dep"));
    if image {
        clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    }
    let mains = mains(files).into_iter().map(|main| src.join(main));
    let output = clang.args(mains).arg("-o").arg(&program).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    proc::program(&program).status().unwrap().code().unwrap()
}

/// One migration of `files`. Its image, if there is one, returns 7 too.
fn run(
    tag: &str,
    names: [&str; 2],
    files: &[(&str, &str)],
    policy: Option<&str>,
    ladders: bool,
) -> Ran {
    run_in("c++20", 7, tag, names, files, policy, ladders)
}

/// One migration of a program that returns 7. Its image, if there is one,
/// returns `after`.
fn run_in(
    standard: &str,
    after: i32,
    tag: &str,
    names: [&str; 2],
    files: &[(&str, &str)],
    policy: Option<&str>,
    ladders: bool,
) -> Ran {
    let mode: (&str, &[&str]) = if ladders {
        ("ladders", &["--site-ladders", "--judge-rounds", "20"])
    } else {
        ("ordinary", &[])
    };
    run_checked(standard, after, tag, names, files, policy, mode)
}

/// [`run_in`] with the site ladders that go by the records alone.
fn by_records(
    standard: &str,
    after: i32,
    tag: &str,
    names: [&str; 2],
    files: &[(&str, &str)],
) -> Ran {
    let mode = ("records", &["--site-ladders", "--judge-rounds", "20", "--records-only"][..]);
    run_checked(standard, after, tag, names, files, None, mode)
}

fn run_checked(
    standard: &str,
    after: i32,
    tag: &str,
    names: [&str; 2],
    files: &[(&str, &str)],
    policy: Option<&str>,
    mode: (&str, &[&str]),
) -> Ran {
    let ran = run_mode(standard, tag, names, files, policy, mode);
    let mode = mode.0;
    assert_eq!(value(&ran.root, standard, files, false), 7, "{tag} {standard}");
    if ran.published() {
        let returned = value(&ran.root, standard, files, true);
        assert_eq!(returned, after, "{tag} {standard} {mode}: the image's value");
    }
    ran
}

/// One migration in the mode with this name and these options. A dependency
/// that opens `llvm` is read-only.
fn run_mode(
    standard: &str,
    tag: &str,
    names: [&str; 2],
    files: &[(&str, &str)],
    policy: Option<&str>,
    mode: (&str, &[&str]),
) -> Ran {
    let (code, said, ran) = run_to_status(standard, tag, names, files, policy, mode);
    assert_eq!(code, 0, "{tag} {}: {said}", mode.0);
    ran
}

/// The same for any exit code: that and what the run said come first.
fn run_to_status(
    standard: &str,
    tag: &str,
    [from, to]: [&str; 2],
    files: &[(&str, &str)],
    policy: Option<&str>,
    (mode, options): (&str, &[&str]),
) -> (i32, String, Ran) {
    let root = test_root(&format!("block-names-{tag}-{mode}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::create_dir(root.join("dep")).unwrap();
    for (name, text) in files {
        fs::write(place(&root, name), text).unwrap();
    }
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &mains(files), standard);
    let include = format!("\"-I{}\", \"-c\"", root.join("dep").display());
    let commands = fs::read_to_string(&cdb).unwrap().replace("\"-c\"", &include);
    fs::write(&cdb, commands).unwrap();
    let mut args = os(&["migrate", "run", "--from", from, "--to", to, "-j", "1"]);
    args.extend(os(options));
    if let Some(policy) = policy {
        let path = root.join("policy");
        fs::write(&path, policy).unwrap();
        args.extend(["--policy".into(), path.into()]);
    }
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--store", root.join("store")),
        ("--declared", root.join("declared.decl")),
        ("--vfs", root.join("vfs.json")),
        ("--patch", root.join("final.patch")),
        ("--summary", root.join("summary.json")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    if files.iter().any(|(name, text)| *name == "dep.h" && text.contains("namespace llvm")) {
        args.extend(["--readonly".into(), root.join("dep").into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let said = format!("{out}\n{err}");
    let summary =
        fs::read(root.join("summary.json")).unwrap_or_else(|e| panic!("{tag}: {e}: {said}"));
    let summary = json::parse(&summary).unwrap();
    (code, said, Ran { root, summary })
}

impl Ran {
    /// Whether the run ended with an overlay. One that changes no file is not a
    /// publication: [`Ran::assert_source_kept`].
    fn published(&self) -> bool {
        self.summary.get("overlay") != Some(&Value::Null)
    }

    fn movers(&self) -> (u64, u64) {
        let census = self.summary.get("stayer_census").unwrap();
        (get_u64(census, "movers").unwrap(), get_u64(census, "stayers").unwrap())
    }

    fn overlay(&self) -> (Digest, Vec<u8>) {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let id = Digest::from_hex(get_str(&self.summary, "overlay").unwrap()).unwrap();
        (id, store.read_object(Object::Overlay, &id).unwrap().unwrap())
    }

    /// `name`'s text in the run's image.
    fn image(&self, name: &str) -> String {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let overlay = Overlay::from_bytes(&self.overlay().1).unwrap();
        let path = place(&self.root, name);
        overlay.find(path.as_os_str().as_bytes()).map_or_else(
            || fs::read_to_string(&path).unwrap(),
            |i| {
                let blob = store.read_blob(&overlay.files[i].post.content).unwrap().unwrap();
                String::from_utf8(blob).unwrap()
            },
        )
    }

    /// The exit code of a separate verify of the run's image.
    fn verified(&self) -> i32 {
        self.judged().0
    }

    /// The exit code and the report of that verify.
    fn judged(&self) -> (i32, Value) {
        let mut args = os(&["parse", "-j", "1"]);
        for (flag, path) in
            [("--db", "src/compile_commands.json"), ("--owned", "src"), ("--store", "verify-store")]
        {
            args.extend([OsString::from(flag), self.root.join(path).into()]);
        }
        let (code, out, err) = run_slip_env(&args, None);
        assert_eq!(code, 0, "{out}\n{err}");
        let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
        let (id, bytes) = self.overlay();
        {
            // Every file of the image, those with unchanged bytes included.
            let from = Store::open(&self.root.join("store"), Access::Shared).unwrap();
            let to = Store::open(&self.root.join("verify-store"), Access::Exclusive).unwrap();
            for file in &Overlay::from_bytes(&bytes).unwrap().files {
                to.publish_blob(&from.read_blob(&file.post.content).unwrap().unwrap()).unwrap();
            }
            assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
        }
        verify(&self.root, plan, id)
    }

    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// Nothing moved: there is no image, or it is the program as it was.
    fn assert_unmoved(&self, files: &[(&str, &str)], tag: &str) {
        assert_eq!(self.movers().0, 0, "{tag}");
        if self.published() {
            for (name, text) in files {
                assert_eq!(self.image(name), *text, "{tag} {name}");
            }
        }
    }

    /// The rows for which the judged engine rejected its first image, so that a
    /// unit stays (WP-636): why, and the kind of finding.
    fn engine_rows(&self) -> Vec<(&str, &str)> {
        let control = report(&self.summary).get("judged_control").unwrap();
        let first = &rows(control, "stays")[0];
        let readers = rows(first.get("unpublished").unwrap(), "readers");
        let row = |r| {
            let kind = get_field(r, "evidence").and_then(|e| get_str(e, "kind"));
            (get_str(r, "reason").unwrap(), kind.unwrap_or_default())
        };
        readers.iter().flat_map(|reader| rows(reader, "rows")).map(row).collect()
    }

    /// Of each reader that the run gave up, the first row that verify rejected
    /// it for.
    fn rejecting(&self) -> Vec<String> {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let plan = Digest::from_hex(get_str(&self.summary, "plan").unwrap()).unwrap();
        let frozen = self.summary.get("frozen_observers").unwrap().as_array().unwrap();
        let row = |reader: &Value| {
            let observer = Digest::from_hex(get_str(reader, "observer").unwrap()).unwrap();
            (0..100u64).find_map(|n| {
                let shard = store.read_shard(&plan, Phase::Verify, (1 << 63) + n, &observer);
                rejecting(&Shard::from_bytes(&shard.unwrap()?).unwrap())
            })
        };
        frozen.iter().filter_map(row).collect()
    }

    /// The run ended with the program as it was. The gate accepted the source
    /// itself, so there is an overlay, but it changes no byte: this is not a
    /// publication.
    fn assert_source_kept(&self, standard: &str, files: &[(&str, &str)], tag: &str) {
        assert_eq!(self.stop(), "base_verified", "{tag} {standard}");
        assert!(self.published(), "{tag} {standard}");
        self.assert_unmoved(files, tag);
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap();
        assert_eq!(patch, "", "{tag} {standard}");
        for image in [false, true] {
            assert_eq!(value(&self.root, standard, files, image), 7, "{tag} {standard}");
        }
    }

    fn frozen(&self) -> Vec<&str> {
        let frozen = self.summary.get("frozen_observers").unwrap().as_array().unwrap();
        frozen.iter().map(|o| get_str(o, "cause").unwrap()).collect()
    }
}

/// Site ladders took `using sys::f;` to `using msys::f;`, which is
/// `llvm::w::msys::f`, and verify said nothing, because nothing used the name.
/// The wrong image is gone. The ladder tries no other text there, so the unit
/// is withdrawn and nothing moves: a limit of the ladder.
#[test]
fn a_block_scope_name_of_another_entity_is_not_published() {
    for (tag, function) in [
        ("using", "void g() { using sys::f; }"),
        ("using-pattern", "template<class T> void g(T) { using sys::f; }"),
        ("directive", "void g() { using namespace sys; }"),
        ("directive-pattern", "template<class T> void g(T) { using namespace sys; }"),
    ] {
        let source = beside_another(function, "7");
        let files = [("m.cpp", source.as_str())];
        for ladders in MODES {
            let ran = run(tag, LL, &files, None, ladders);
            ran.assert_unmoved(&files, tag);
            let expected: &[&str] = if ladders { &["verify_rejected"] } else { &[] };
            assert_eq!(ran.frozen(), expected, "{tag} ladders={ladders}");
        }
    }
}

/// The control: a use of the name was always compared.
#[test]
fn a_used_block_scope_name_of_another_entity_is_not_published() {
    let source = beside_another("int g() { using sys::f; return f(); }", "llvm::w::g()");
    let files = [("m.cpp", source.as_str())];
    for ladders in MODES {
        run("used", LL, &files, None, ladders).assert_unmoved(&files, "used");
    }
}

/// `operator==` of a local class's defaulted comparison is found through the
/// directive alone, and nothing else reports it. The image that names
/// `w::msys` returns 50.
fn defaulted(function: &str, call: &str) -> [(String, &'static str); 2] {
    let header = "#pragma once\nstruct E { int v; };\nnamespace llvm { namespace sys { \
                  inline bool operator==(E, E) { return true; } int f(); } }\n";
    let body = "using namespace sys; struct L { E e; bool operator==(const L&) const = default; }; \
                return L{} == L{} ? 7 : 50;";
    let other = "namespace msys { inline bool operator==(E, E) { return false; } }";
    in_both(&format!("{other}\n{}", function.replace('#', body)), call).map(|s| (s, header))
}

/// `w`, with `sys` found through a directive and then lexically.
fn in_both(inner: &str, call: &str) -> [String; 2] {
    [
        format!(
            "#include \"a.h\"\nusing namespace llvm;\nnamespace w {{ {inner} }}\n\
             int main() {{ return w::{call}; }}\n"
        ),
        format!(
            "#include \"a.h\"\nnamespace llvm {{ namespace w {{ {inner} }} }}\n\
             int main() {{ return llvm::w::{call}; }}\n"
        ),
    ]
}

const F: &str = "#include \"a.h\"\nint llvm::sys::f() { return 7; }\n";

fn never_moves(tag: &str, programs: &[(String, &str)]) {
    for ((source, header), form) in programs.iter().zip(["through", "lexical"]) {
        let files = [("a.h", *header), ("d.cpp", F), ("m.cpp", source.as_str())];
        for ladders in MODES {
            let tag = format!("{tag}-{form}");
            run(&tag, LL, &files, None, ladders).assert_unmoved(&files, &tag);
        }
    }
}

#[test]
fn a_defaulted_comparison_in_a_function_is_not_rebound() {
    never_moves("eq-function", &defaulted("int g() { # }", "g()"));
}

#[test]
fn a_defaulted_comparison_in_a_member_function_is_not_rebound() {
    never_moves("eq-member", &defaulted("struct S { int g() { # } int k = 0; };", "S{}.g()"));
}

#[test]
fn a_defaulted_comparison_in_a_lambda_is_not_rebound() {
    never_moves("eq-lambda", &defaulted("int g() { return [] { # }(); }", "g()"));
}

#[test]
fn a_defaulted_comparison_beside_a_qualified_use_is_not_rebound() {
    never_moves("eq-qualified", &defaulted("int g() { (void)llvm::sys::f(); # }", "g()"));
}

/// Nothing is found through the directive, and it still names `llvm::sys`.
#[test]
fn a_block_scope_directive_keeps_its_nominee() {
    let inner = "namespace msys { } int g() { using namespace sys; return llvm::sys::f(); }";
    let header = "#pragma once\nnamespace llvm { namespace sys { int f(); } }\n";
    never_moves("nominee", &in_both(inner, "g()").map(|s| (s, header)));
}

/// `f` moves and `s` stays in one namespace. Each image names one half where
/// it named the whole, and verifies.
#[test]
fn block_scope_names_of_a_split_namespace_are_published() {
    let whole =
        "namespace llvm { namespace sys { int f() { return 3; } int s() { return 4; } } }\n";
    for (tag, before, after) in [
        // Both halves are used, the directive keeps the stayers.
        (
            "directive",
            "int g() { using namespace llvm::sys; return f() + s(); }",
            "int g() { using namespace llvm::sys; return ::llvm::msys::f() + s(); }",
        ),
        // Nothing is found through the kept directive any more.
        (
            "directive-left",
            "int g() { using namespace llvm::sys; return f() + 4; }",
            "int g() { using namespace llvm::sys; return ::llvm::msys::f() + 4; }",
        ),
        (
            "alias",
            "int g() { namespace A = llvm::sys; return A::s() + A::f(); }",
            "int g() { namespace A = llvm::sys; return A::s() + ::llvm::msys::f(); }",
        ),
        (
            "using",
            "int g() { using llvm::sys::f; using llvm::sys::s; return f() + s(); }",
            "int g() { using llvm::msys::f; using llvm::sys::s; return f() + s(); }",
        ),
    ] {
        let source = format!("{whole}{before}\nint main() {{ return g(); }}\n");
        for ladders in MODES {
            let files = [("m.cpp", source.as_str())];
            let ran = run(tag, LL, &files, Some("stay llvm::sys::s\n"), ladders);
            assert_eq!(ran.movers(), (1, 1), "{tag} ladders={ladders}");
            assert!(ran.image("m.cpp").contains(after), "{tag}: {}", ran.image("m.cpp"));
            assert_eq!(ran.verified(), 0, "{tag} ladders={ladders}");
        }
    }
}

/// `g` stays and the namespace that its directive names moves whole. The directive follows, and
/// the name found through it stays as written, also through an alias whose own text already
/// leads there. Only a directive through an alias that turned has its names written in full.
#[test]
fn a_directive_in_a_function_that_stays_follows_a_whole_namespace() {
    let moved = "namespace llvm { namespace sys { int f() { return 7; } } }\n";
    for (tag, alias, directive, after) in [
        ("whole", "", "sys", "using namespace ::mason::sys; return f();"),
        (
            "whole-alias-as-written",
            "namespace llvm { namespace app { namespace I = sys; } }\n",
            "app; using namespace I",
            "using namespace ::mason::app; using namespace I; return f();",
        ),
        (
            "whole-alias",
            "namespace L = llvm::sys;\n",
            "L",
            "using namespace L; return ::mason::sys::f();",
        ),
    ] {
        let source = format!(
            "{moved}{alias}namespace llvm {{ int g() {{ using namespace {directive}; return f(); }} }}\n\
             int main() {{ return llvm::g(); }}\n"
        );
        let policy = Some("stay llvm::g\n");
        let ran = run(tag, ["llvm", "mason"], &[("m.cpp", &*source)], policy, true);
        assert_eq!(ran.movers().1, 1, "{tag}");
        assert!(ran.image("m.cpp").contains(after), "{tag}: {}", ran.image("m.cpp"));
        assert_eq!(ran.verified(), 0, "{tag}");
    }
}

/// The enclosing root moves and a directive written from inside it names the
/// movers' half, in a function and in a pattern.
#[test]
fn a_block_scope_directive_may_follow_the_movers_of_a_split_namespace() {
    let source = "namespace llvm { namespace support { int f() { return 7; } int s() { return 1; } }\n\
                  struct M { int g() { using namespace support; return f(); } };\n\
                  template<class T> int h(T) { using namespace support; return f(); } }\n\
                  int main() { return llvm::M().g() + llvm::h(1) - 7; }\n";
    for ladders in MODES {
        let ran = run(
            "followed",
            ["llvm", "mason"],
            &[("m.cpp", source)],
            Some("stay llvm::support::s\n"),
            ladders,
        );
        assert_eq!(ran.movers(), (3, 1), "ladders={ladders}");
        assert_eq!(ran.verified(), 0, "ladders={ladders}");
    }
}

/// A function that is indeterminate for a reason of its own never is
/// `changed`, and its directive still has a finding, which freezes the
/// command.
#[test]
fn a_directive_of_another_namespace_in_an_indeterminate_function_is_not_published() {
    for (tag, first, function) in [
        ("array", 0, "void g(int n) { int a[n]; using namespace sys; }"),
        ("sizeof", 0, "void g(int n) { (void)sizeof(int[n]); using namespace sys; }"),
        ("enumerator", 0, "enum Q { q = [] { using namespace sys; return 7; }() };"),
        (
            "array-beside-enum",
            1,
            "enum class K { k }; template<class T> void g(int n) \
             { int a[n]; using enum K; using namespace sys; }",
        ),
        (
            "requires",
            1,
            "template<class T> requires ([] { using namespace sys; return true; }()) void g();",
        ),
    ] {
        let source = beside_another(function, "7");
        let files = [("m.cpp", source.as_str())];
        let tag = format!("indeterminate-{tag}");
        for standard in &STANDARDS[first..] {
            for ladders in MODES {
                let ran = run_in(standard, 7, &tag, LL, &files, None, ladders);
                ran.assert_unmoved(&files, &tag);
            }
        }
    }
}

/// Beside a `using enum` a templated function is not indeterminate.
#[test]
fn a_directive_of_another_namespace_beside_a_using_enum_is_not_published() {
    let function =
        "enum class K { k }; template<class T> void g() { using enum K; using namespace sys; }";
    let source = beside_another(function, "7");
    let files = [("m.cpp", source.as_str())];
    for standard in ["c++20", "c++23"] {
        for ladders in MODES {
            let ran = run_in(standard, 7, "beside-using-enum", LL, &files, None, ladders);
            ran.assert_unmoved(&files, "beside-using-enum");
        }
    }
}

/// The same with a value: `sys` in the image is `w::msys`, whose comparison
/// returns false.
#[test]
fn a_defaulted_comparison_beside_an_array_bound_is_not_rebound() {
    let inner = "namespace msys { inline bool operator==(E, E) { return false; } }\n\
                 inline int g(int n) { int a[n]; using namespace sys; \
                 struct L { E e; bool operator==(const L&) const = default; }; \
                 return L{} == L{} ? 7 : 50; }";
    let header = "#pragma once\nstruct E { int v; };\nnamespace llvm { namespace sys { \
                  inline bool operator==(E, E) { return true; } int f(); } }\n";
    let [_, lexical] = in_both(inner, "g(3)");
    let split = [("a.h", header), ("d.cpp", F), ("m.cpp", lexical.as_str())];
    let source = format!(
        "struct E {{ int v; }};\nnamespace llvm {{\n\
         namespace sys {{ inline bool operator==(E, E) {{ return true; }} }}\n\
         namespace w {{\n{inner}\n}}\n}}\nint main() {{ return llvm::w::g(3); }}\n"
    );
    let one = [("m.cpp", source.as_str())];
    for (tag, files) in [("eq-beside-array", &split[..]), ("eq-beside-array-one-file", &one[..])] {
        for standard in ["c++20", "c++23"] {
            for ladders in MODES {
                run_in(standard, 7, tag, LL, files, None, ladders).assert_unmoved(files, tag);
            }
        }
    }
}

/// The bound makes `g` indeterminate, and in the image that rebinds
/// `operator+` it is a constant: `g` is determinate, and the finding its
/// directive had of its own is `removed`. The image would return 50.
#[test]
fn a_directive_that_rebinds_an_array_bound_is_not_published() {
    let header = "#pragma once\nenum U { u0, u1 };\nnamespace llvm { namespace sys { \
                  inline int operator+(U, U) { return 7; } int f(); } }\n";
    let inner = "namespace msys { }\n\
                 int g() { using namespace sys; return sizeof(char[u0 + u0 + 1]) == 8 ? 7 : 50; }";
    let [_, lexical] = in_both(inner, "g()");
    let files = [("a.h", header), ("d.cpp", F), ("m.cpp", lexical.as_str())];
    for standard in STANDARDS {
        for ladders in MODES {
            let ran = run_in(standard, 7, "bound", LL, &files, None, ladders);
            ran.assert_unmoved(&files, "bound");
        }
    }
}

/// `operator==` moves, the directive stays at the old namespace, which a
/// member that stays or a dependency keeps, and the local class's explicitly
/// defaulted comparison would pick the template: the image would return 50.
/// The unit of the comparison's body says so (WP-611), and nothing is
/// published. `==` stands here for all of them
/// (`a_directive_at_the_other_half_that_rebinds_any_defaulted_comparison_is_rejected`
/// in `verify_wrong_images`).
#[test]
fn a_directive_left_at_the_old_namespace_does_not_rebind_a_defaulted_comparison() {
    const PICKED: &str = "derived_changed g()::local(0)::operator==(const L &) const::<definition>";
    let _back_out = back_out::back_out();
    // The program, and the image that would be wrong.
    let programs = |include: &str, stayer: &str| {
        let equal = "inline bool operator==(E, E) { return true; }";
        [
            format!("namespace sys {{ {equal} {stayer} }}"),
            format!("namespace msys {{ {equal} }} namespace sys {{ {stayer} }}"),
        ]
        .map(|namespaces| format!(
            "{include}struct E {{ int v; }};\n\
             namespace fb {{ template<class T> bool operator==(const T&, const T&) {{ return false; }} }}\n\
             namespace llvm {{ {namespaces} }}\n\
             int g() {{ using namespace fb; using namespace llvm::sys; \
             struct L {{ E e; bool operator==(const L&) const = default; }}; \
             return L{{}} == L{{}} ? 7 : 50; }}\n\
             int main() {{ return g(); }}\n"
        ))
    };
    let stays = programs("", "int s() { return 4; }");
    let read = programs("#include \"dep.h\"\n", "");
    let dep = "#pragma once\nnamespace llvm { namespace sys { struct Dep { }; } }\n";
    let split = stays.each_ref().map(|text| [("dep.h", "#pragma once\n"), ("m.cpp", text)]);
    let beside = read.each_ref().map(|text| [("dep.h", dep), ("m.cpp", text)]);
    for (tag, [files, wrong], policy) in
        [("split-eq", split, Some("stay llvm::sys::s\n")), ("dependency-eq", beside, None)]
    {
        let files = &files[..];
        for standard in ["c++20", "c++23"] {
            for (mode, options) in [
                ("ordinary", &[][..]),
                ("ladders", &["--site-ladders", "--judge-rounds", "20"][..]),
                ENGINE,
            ] {
                let ran = run_mode(standard, tag, LL, files, policy, (mode, options));
                let tag = format!("{tag} {standard} {mode}");
                assert_eq!(value(&ran.root, standard, files, false), 7, "{tag}");
                ran.assert_unmoved(files, &tag);
                match mode {
                    "ladders" => assert_eq!(ran.rejecting(), [PICKED], "{tag}"),
                    "engine" => {
                        assert_eq!(ran.stop(), "base_verified", "{tag}");
                        assert!(
                            ran.engine_rows().contains(&("finding", "DerivedChanged")),
                            "{tag}"
                        );
                    }
                    _ => assert_eq!(ran.stop(), "refusal_free", "{tag}"),
                }
                fs::write(place(&ran.root, "m.cpp"), wrong[1].1).unwrap();
                assert_eq!(value(&ran.root, standard, files, false), 50, "{tag}: the wrong image");
            }
        }
    }
}

/// A directive in a closure that only a type at namespace scope holds, or the
/// base or a member of a local class. Verify does not tell the wrong image from
/// the right one, which is a known wrong result
/// (`known_wrong_a_directive_in_some_closures_is_not_told_from_the_right_one` in
/// `verify_wrong_images`). Here the namespace that the directive names moves,
/// and the wrong image would return 50. Site ladders withhold both images
/// because verify accepts neither reader (WP-571). Where the wrong image has a
/// row that says that something changed, they give the edit up for that row
/// (WP-609). The ordinary mode moves nothing in these programs. It does publish
/// a wrong image where the namespace of a local class moves:
/// `known_wrong_a_moved_closure_of_a_local_class_is_published_by_the_ordinary_mode`.
#[test]
fn a_directive_in_a_closure_of_a_type_is_withheld_right_or_wrong() {
    let programs = closures::of_a_type();
    assert_eq!(programs.len(), 8);
    programs.iter().for_each(withheld);
    withheld(&closures::of_a_parameter());
}

/// `program` where the namespace that holds the closure is `legacy` and moves
/// to `acme`. The namespace that the directive names is the root's `sys`, and
/// `acme` has another.
fn holder_moves(program: &closures::Program) -> String {
    let mut text = String::new();
    for line in program.text.lines() {
        if line.starts_with("namespace msys {") {
            let other = line.replace("msys", "sys");
            text.extend(["namespace acme { ", &other, " }\nnamespace legacy {\n"]);
        } else if !["namespace llvm {", "namespace w {"].contains(&line) {
            text.push_str(line);
            text.push('\n');
        }
    }
    let main = "\n}\n}\nint main() { return ";
    assert_eq!(text.matches(main).count(), 1, "{}", program.tag);
    // `z` is a member that moves, for a program that has no other.
    text.replace(main, "\ninline int z() { return 7; }\n}\nint main() { return legacy::z() - 7 + ")
        .replace("llvm::w::", "legacy::")
}

/// The ordinary mode publishes `program` with its closure moved, and verify has
/// no `changed` finding and none on the directive. The image returns `after`.
/// Site ladders that go by the records publish nothing.
fn published_by_the_ordinary_mode(program: &closures::Program, after: i32) {
    let text = holder_moves(program);
    let files = [("m.cpp", text.as_str())];
    let tag = format!("{}-moved", program.tag);
    for standard in program.standards {
        let ran = run_in(standard, after, &tag, ["legacy", "acme"], &files, None, false);
        assert!(ran.published(), "{tag} {standard}");
        let image = ran.image("m.cpp");
        assert!(!image.contains("legacy") && image.contains("using namespace sys;"), "{image}");
        let (code, report) = ran.judged();
        assert_eq!(code, 1, "{tag} {standard}");
        let groups = report.get("findings").unwrap().get("groups").unwrap();
        let groups = groups.as_array().unwrap();
        assert!(!groups.is_empty(), "{tag} {standard}");
        for group in groups {
            let [kind, name] = ["kind", "name"].map(|k| get_str(group, k).unwrap());
            let open = ["indeterminate", "derived_indeterminate", "derived_changed"];
            assert!(open.contains(&kind), "{tag} {standard}: {kind} {name}");
        }
        let ran = by_records(standard, 7, &tag, ["legacy", "acme"], &files);
        assert!(!ran.published(), "{tag} {standard}");
        assert_eq!(ran.stop(), "reader_not_accepted", "{tag} {standard}");
    }
}

/// Whether a wrong image of `program` has a row that says that something
/// changed: the operand unit of the namespace, or the collided unit of the two
/// assertions.
fn has_a_row(program: &closures::Program) -> bool {
    program.operands || program.tag.starts_with("assertions-")
}

/// The namespace that holds the closure moves, and not the one the directive
/// names: the unedited `using namespace sys;` finds the destination's `sys`.
/// The ordinary mode published these images before WP-609, and those of
/// `of_a_type` return 50.
#[test]
fn a_moved_closure_with_a_changed_row_is_refused() {
    let mut programs = closures::of_a_type();
    let [equal, other_lambda, _] = closures::assertions();
    programs.extend([equal, other_lambda]);
    programs.retain(has_a_row);
    assert_eq!(programs.len(), 7);
    for program in &programs {
        let text = holder_moves(program);
        let files = [("m.cpp", text.as_str())];
        let tag = format!("{}-moved", program.tag);
        for standard in program.standards {
            for (ladders, stop) in [(false, "verify_rejected"), (true, "base_verified")] {
                let ran = run_in(standard, 7, &tag, ["legacy", "acme"], &files, None, ladders);
                ran.assert_unmoved(&files, &tag);
                assert_eq!(ran.stop(), stop, "{tag} {standard}");
            }
        }
    }
}

/// KNOWN WRONG, not a wanted result: the same move for the three closures of
/// `of_a_type` in a base or a member's type of a local class. No row says that
/// something changed (`spec/verify.md` §8), and the image returns 50 with
/// clang++-19 and with g++-13. Ordinary mode only; engine and ladders publish
/// nothing; no owner, no fix. For the engine,
/// `the_engine_withholds_an_undecided_closure_that_moves` holds that.
#[test]
fn known_wrong_a_moved_closure_of_a_local_class_is_published_by_the_ordinary_mode() {
    let mut programs = closures::of_a_type();
    programs.retain(|program| !has_a_row(program));
    assert_eq!(programs.len(), 3);
    for program in &programs {
        published_by_the_ordinary_mode(program, 50);
    }
}

/// KNOWN WRONG as in the test above, for a closure that a type measures. No
/// value depends on the directive, which names the destination's `sys` in the
/// image.
#[test]
fn known_wrong_a_moved_closure_a_type_measures_is_published_by_the_ordinary_mode() {
    // Nothing moves in the two programs with a specialisation on the closure.
    let kept = ["measured-specialization", "measured-partial"];
    let mut programs = closures::measured();
    programs.retain(|program| !kept.contains(&program.tag.as_str()));
    assert_eq!(programs.len(), 5);
    for program in &programs {
        published_by_the_ordinary_mode(program, 7);
    }
}

/// As in the test above. No value depends on the directive here.
#[test]
fn a_directive_in_a_closure_measured_by_a_type_is_withheld_right_or_wrong() {
    let programs = closures::measured();
    assert_eq!(programs.len(), 7);
    programs.iter().for_each(withheld);
}

/// As in the test above, for two assertions of one namespace that have one key
/// for both. An assertion whose text differs outside the lambda has a key of
/// its own: the wrong image has a finding, and the ladders withdraw the edit.
#[test]
fn a_directive_in_a_repeated_assertion_is_withheld_right_or_wrong() {
    let [equal, other_lambda, other_text] = closures::assertions();
    withheld(&equal);
    withheld(&other_lambda);
    let files = [("m.cpp", other_text.text.as_str())];
    for standard in other_text.standards {
        for ladders in MODES {
            let ran = run_in(standard, 7, &other_text.tag, LL, &files, None, ladders);
            ran.assert_unmoved(&files, &other_text.tag);
            assert_ne!(ran.stop(), "reader_not_accepted");
        }
    }
}

/// Site ladders that go by the records publish nothing for `program`, where the edit would leave the
/// directive naming `llvm::w::msys`, and nothing for the same program with
/// `using namespace llvm::sys;`, whose image would be right. The second is a
/// known loss of the records: `one_pass_publishes_no_closure_that_changes_its_answer`
/// has what the comparison of the compiled code makes of both.
fn withheld(program: &closures::Program) {
    let rooted = program.directive("llvm::sys");
    for (tag, text) in
        [(program.tag.clone(), &program.text), (format!("{}-rooted", program.tag), &rooted)]
    {
        let files = [("m.cpp", text.as_str())];
        for standard in program.standards {
            let ran = by_records(standard, 7, &tag, LL, &files);
            if text != &rooted && has_a_row(program) {
                ran.assert_unmoved(&files, &tag);
                assert_eq!(ran.stop(), "base_verified", "{tag} {standard}");
            } else {
                assert!(!ran.published(), "{tag} {standard}");
                assert_eq!(ran.stop(), "reader_not_accepted", "{tag} {standard}");
            }
        }
    }
    let files = [("m.cpp", program.text.as_str())];
    for standard in program.standards {
        run_in(standard, 7, &program.tag, LL, &files, None, false)
            .assert_unmoved(&files, &program.tag);
    }
}

/// The programs of the tests above that verify does not tell from a right one.
fn undecided() -> Vec<closures::Program> {
    let mut programs = closures::of_a_type();
    programs.push(closures::of_a_parameter());
    programs.extend(closures::measured());
    let [equal, other_lambda, _] = closures::assertions();
    programs.extend([equal, other_lambda]);
    assert_eq!(programs.len(), 18);
    programs
}

/// The programs where the closure is in the key of a member that would move.
/// The plan refuses such a member (`unkeyed_unit`), and with it the namespace.
fn closure_in_a_key(program: &closures::Program) -> bool {
    ["closure-parameter-function-pointer", "measured-specialization", "measured-partial"]
        .contains(&program.tag.as_str())
}

/// The judged engine that goes by the records publishes no form of these programs,
/// right or wrong. It
/// refuses the image that has the edit: for a finding where a wrong image has a
/// row that says so ([`has_a_row`]), else for undecided rows alone. Then all that
/// `m.cpp` declares stays, and the run ends with the program as it was: no edit
/// reaches the reader any more, which is `unchanged` (WP-623). Each program
/// returns 7.
fn rejected_by_the_engine(
    form: &str,
    names: [&str; 2],
    programs: &[closures::Program],
    text: impl Fn(&closures::Program) -> String,
) {
    for program in programs {
        let text = text(program);
        let files = [("m.cpp", text.as_str())];
        let tag = format!("{}-{form}", program.tag);
        for standard in ["c++20", "c++23"] {
            let ran = run_mode(standard, &tag, names, &files, None, ENGINE_BY_RECORDS);
            ran.assert_source_kept(standard, &files, &tag);
            let first = ran.engine_rows();
            assert!(!first.is_empty(), "{tag} {standard}");
            let changes = matches!(form, "wrong" | "moved") && has_a_row(program);
            let reason = if changes { "finding" } else { "unverified" };
            assert!(first.iter().all(|row| row.0 == reason), "{tag} {standard}: {first:?}");
            let control = report(&ran.summary).get("judged_control").unwrap();
            assert_eq!(rows(control, "overruled").len(), 1, "{tag} {standard}");
        }
    }
}

/// The one pass over every form of these programs. It publishes an image only where
/// the compiled code is the same, so no image has another answer than 7. The others
/// are conflicts, and there is no patch.
#[test]
fn one_pass_publishes_no_closure_that_changes_its_answer() {
    let mode = ("one-pass", &["--judged-control", "--outcome-digest", "only"][..]);
    let one_pass = |form: &str, names, program: &closures::Program, text: &str| {
        let files = [("m.cpp", text)];
        let tag = format!("{}-{form}", program.tag);
        let (code, said, ran) = run_to_status("c++20", &tag, names, &files, None, mode);
        if code == 0 {
            assert_ne!(ran.image("m.cpp"), text, "{tag}");
            assert_eq!(value(&ran.root, "c++20", &files, true), 7, "{tag}");
        } else {
            assert_eq!((code, ran.stop()), (1, "conflicts"), "{tag}: {said}");
            assert!(!ran.root.join("final.patch").exists(), "{tag}");
        }
        code == 0
    };
    for program in undecided() {
        // No value and no emitted code depends on the directive of a measured closure.
        let measured = program.tag.starts_with("measured-");
        let assertions = program.tag.starts_with("assertions-");
        let rooted = program.directive("llvm::sys");
        assert_eq!(one_pass("wrong", LL, &program, &program.text), measured, "{}", program.tag);
        let right = one_pass("rooted", LL, &program, &rooted);
        assert_eq!(right, measured || assertions, "{}", program.tag);
        if !closure_in_a_key(&program) {
            let text = holder_moves(&program);
            let moved = one_pass("moved", ["legacy", "acme"], &program, &text);
            assert_eq!(moved, measured, "{}", program.tag);
        }
    }
}

#[test]
fn the_engine_withholds_an_undecided_directive_that_finds_another_namespace() {
    let _back_out = back_out::back_out();
    rejected_by_the_engine("wrong", LL, &undecided(), |program| program.text.clone());
}

#[test]
fn the_engine_withholds_an_undecided_directive_written_in_full() {
    let _back_out = back_out::back_out();
    rejected_by_the_engine("rooted", LL, &undecided(), |program| program.directive("llvm::sys"));
}

#[test]
fn the_engine_withholds_an_undecided_directive_with_no_other_namespace() {
    let _back_out = back_out::back_out();
    rejected_by_the_engine("alone", LL, &undecided(), |program| {
        let lines = program.text.lines().filter(|line| !line.starts_with("namespace msys {"));
        let text = lines.collect::<Vec<_>>().join("\n");
        assert!(text.len() < program.text.len(), "{}", program.tag);
        text + "\n"
    });
}

#[test]
fn the_engine_withholds_an_undecided_closure_that_moves() {
    let _back_out = back_out::back_out();
    let mut programs = undecided();
    programs.retain(|program| !closure_in_a_key(program));
    assert_eq!(programs.len(), 15);
    rejected_by_the_engine("moved", ["legacy", "acme"], &programs, holder_moves);
}

/// The other three programs of that form. The plan refuses the only edit before
/// anything is judged, so the engine judges the source itself. No edit reaches
/// its reader, which is `unchanged` (WP-623), and the run ends with the program
/// as it was.
///
/// The report still says that something was withheld: the reason, the namespace
/// block that keeps its name, and what stays. It has the place of the member
/// with the closure as an undecided row of the reader. It does not say that this
/// member is why the block was refused.
#[test]
fn the_engine_keeps_the_source_when_an_undecided_closure_is_in_a_key_that_would_move() {
    let mut programs = undecided();
    programs.retain(closure_in_a_key);
    // For each program, the member with the closure in its key and what stays.
    let pointer = "legacy::W<int (*)(void (*)(type-parameter-0-0 *))>";
    let expected: [(&str, &[&str]); 3] = [
        ("h(void (*)(", &["legacy::W", pointer, "legacy::g()", "legacy::z()"]),
        ("W<decltype(", &["legacy::W", "legacy::z()"]),
        ("W<T, sizeof(", &["legacy::W", "legacy::z()"]),
    ];
    assert_eq!(programs.len(), expected.len());
    for (program, (member, stayers)) in programs.iter().zip(expected) {
        let text = holder_moves(program);
        let files = [("m.cpp", text.as_str())];
        let tag = format!("{}-moved", program.tag);
        for standard in ["c++20", "c++23"] {
            let ran = run_mode(standard, &tag, ["legacy", "acme"], &files, None, ENGINE);
            ran.assert_source_kept(standard, &files, &tag);
            withheld_for_the_key(&ran.summary, &text, member, stayers, &tag);
        }
    }
}

/// What the report of an engine run that kept the source says of the refused
/// block and of `member`, whose key has the closure.
fn withheld_for_the_key(summary: &Value, text: &str, member: &str, stayers: &[&str], tag: &str) {
    let rows = |v: &Value, name: &str| v.get(name).unwrap().as_array().unwrap().to_vec();
    let [unit] = &rows(summary, "units")[..] else { panic!("{tag}") };
    assert_eq!(unit.get("edited"), Some(&Value::Bool(false)), "{tag}");
    let reasons = rows(unit, "final_refusal_reasons");
    assert_eq!(reasons, [Value::Str("unkeyed_unit".into())], "{tag}");
    let census = summary.get("stayer_census").unwrap();
    let names = rows(census, "rows");
    let mut names: Vec<_> = names.iter().map(|r| get_str(r, "name").unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, stayers, "{tag}");

    let ladders = rows(summary, "rounds")[0].get("site_ladders").unwrap().clone();
    let refused = [Value::Str("unkeyed_unit".into())];
    let mut sites = rows(&ladders, "sites");
    sites.retain(|site| rows(site, "classes") == refused);
    let [site] = &sites[..] else { panic!("{tag}: {sites:?}") };
    let at = usize::try_from(get_u64(site, "lo").unwrap()).unwrap();
    assert!(text[at..].starts_with("namespace legacy {"), "{tag}");

    let control = ladders.get("judged_control").unwrap();
    assert_eq!(get_u64(control, "unchanged"), Some(1), "{tag}");
    let [reader] = &rows(control, "overruled")[..] else { panic!("{tag}") };
    let undecided = &rows(reader, "rows")[0];
    let place = undecided.get("pre").unwrap();
    assert_eq!(get_str(undecided, "kind"), Some("Indeterminate"), "{tag}");
    assert_eq!(get_str(place, "what"), Some("unsupported local/closure-owner"), "{tag}");
    let [line, column] =
        ["line", "column"].map(|k| usize::try_from(get_u64(place, k).unwrap()).unwrap());
    let line = text.lines().nth(line - 1).unwrap();
    assert!(line[column - 1..].starts_with(member), "{tag}: {line}");
}

/// A loss against the runs before WP-602 (`spec/verify.md` §8): the function
/// is indeterminate because its numbering does not find a closure in a
/// dependent qualifier. The right image is not verified, and site ladders that
/// go by the records withhold it. The ordinary mode still publishes it, and so do
/// site ladders that compare the compiled code.
#[test]
fn lost_move_a_lambda_in_a_dependent_qualifier_is_published_by_the_ordinary_mode_alone() {
    let program = |argument: &str| {
        format!(
            "namespace llvm {{\nnamespace sys {{ template<class T, int> struct V \
             {{ static constexpr int m = 1; }}; int f(); }}\nnamespace w {{\n\
             template<class T> int g() {{ using sys::V<T, {argument}>::m; return 7; }}\n}}\n}}\n\
             int main() {{ return 7; }}\n"
        )
    };
    for (tag, argument, verified) in [("lambda", "[] { return 1; }()", 1), ("plain", "1", 0)] {
        let source = program(argument);
        let files = [("m.cpp", source.as_str())];
        let tag = format!("dependent-qualifier-{tag}");
        // A lambda in a template argument is C++20's.
        for standard in ["c++20", "c++23"] {
            for ladders in MODES {
                let ran = run_in(standard, 7, &tag, LL, &files, None, ladders);
                let image = ran.image("m.cpp");
                assert!(image.contains(&format!("using msys::V<T, {argument}>::m;")), "{image}");
                assert_eq!(ran.verified(), verified, "{tag}");
            }
            let ran = by_records(standard, 7, &tag, LL, &files);
            assert_eq!(ran.published(), verified == 0, "{tag}");
            let stop = if verified == 0 { "refusal_free" } else { "reader_not_accepted" };
            assert_eq!(ran.stop(), stop, "{tag}");
        }
    }
}

/// Read-only, and it opens the destination: `mason` has two keys in an image.
const DEP: (&str, &str) = (
    "dep.h",
    "#pragma once\nnamespace mason { struct Dep { int v; }; inline int d() { return 0; } }\n",
);
/// The same dependency when it does not open the destination.
const ELSEWHERE: (&str, &str) = (
    "dep.h",
    "#pragma once\nnamespace other { struct Dep { int v; }; inline int d() { return 0; } }\n",
);
const DIRECTIVE: &str = "int g() { using namespace llvm; return f(); }";
const OTHER: (&str, &str) =
    ("o.cpp", "namespace llvm { int h() { return 3; } }\nint o() { return llvm::h(); }\n");

/// `llvm::f` with `rest`, which defines `g`, and a `main` that returns `g()`.
fn beside_dependency(rest: &str) -> String {
    format!(
        "#include \"dep.h\"\nnamespace llvm {{ inline int f() {{ return 7; }} }}\n{rest}\n\
         int main() {{ return g(); }}\n"
    )
}

/// In both modes `moved` units move, `stayed` stay, and `frozen` commands
/// freeze because verify rejected the image.
fn moves(tag: &str, files: &[(&str, &str)], (moved, stayed): (u64, u64), frozen: usize) {
    for ladders in MODES {
        let ran = run(tag, ["llvm", "mason"], files, None, ladders);
        assert_eq!(ran.movers(), (moved, stayed), "{tag} ladders={ladders}");
        assert_eq!(ran.frozen(), vec!["verify_rejected"; frozen], "{tag} ladders={ladders}");
        if moved == 0 {
            ran.assert_unmoved(files, tag);
        }
    }
}

/// A LOST MOVE, not wanted behaviour (`spec/verify.md` §8 "A block-scope
/// directive into a namespace that a dependency also opens", WP-602). The
/// image that redirects the directive is right, and its function is `changed`
/// because the directive writes the destination's own key.
#[test]
fn lost_move_of_a_directive_into_a_dependency_s_namespace() {
    for (tag, rest) in [
        ("lost-one", DIRECTIVE),
        ("lost-both", "int g() { using namespace llvm; using namespace mason; return f() + d(); }"),
        (
            "lost-two-functions",
            "int k() { using namespace mason; return d(); }\n\
             int g() { using namespace llvm; return f() + k(); }",
        ),
        (
            "lost-pattern",
            "template<class T> int p(T) { using namespace llvm; return f(); }\n\
             int g() { return p(1); }",
        ),
        ("lost-unused", "int g() { using namespace llvm; return llvm::f(); }"),
    ] {
        let source = beside_dependency(rest);
        moves(tag, &[DEP, ("m.cpp", &source)], (0, 1), 1);
    }
}

/// An alias in the block is lost beside the dependency too. Without one it moves
/// (`wp630_a_block_scope_alias_of_a_whole_moving_namespace_moves_with_it`).
#[test]
fn lost_move_of_an_alias_of_a_dependency_s_namespace() {
    for (tag, rest) in [
        ("lost-alias", "int g() { namespace A = llvm; return A::f(); }"),
        (
            "lost-three",
            "int g() { using namespace llvm; using llvm::f; namespace A = llvm; \
             return f() + A::f() - 7; }",
        ),
    ] {
        let source = beside_dependency(rest);
        moves(tag, &[DEP, ("m.cpp", &source)], (0, 1), 1);
    }
}

/// The same LOST MOVE takes with it what else its compile command would have
/// moved. A command that does not see the function still moves.
#[test]
fn lost_move_of_every_mover_in_the_command() {
    let one = beside_dependency(DIRECTIVE);
    moves("lost-other-file", &[DEP, ("m.cpp", &one), OTHER], (1, 1), 1);

    let same = beside_dependency(&format!(
        "namespace llvm {{ inline int h() {{ return 3; }} }}\nint u() {{ return llvm::h(); }}\n\
         {DIRECTIVE}"
    ));
    moves("lost-same-file", &[DEP, ("m.cpp", &same)], (0, 2), 1);

    let header = format!(
        "#pragma once\n#include \"dep.h\"\nnamespace llvm {{ inline int f() {{ return 7; }} }}\n\
         inline {DIRECTIVE}\n"
    );
    let main = "#include \"c.h\"\nnamespace llvm { int a() { return 3; } }\n\
                int main() { return g() + llvm::a() - 3; }\n";
    let second = "#include \"c.h\"\nnamespace llvm { int b() { return 3; } }\n\
                  int u() { return llvm::b(); }\n";
    let files = [DEP, ("c.h", header.as_str()), ("m.cpp", main), ("n.cpp", second), OTHER];
    moves("lost-header", &files, (1, 3), 2);
}

/// The controls: with a dependency elsewhere the directive moves, and beside
/// one that opens the destination a using-declaration and a qualified name do.
#[test]
fn a_block_scope_name_beside_a_dependency_is_published() {
    for (tag, dep, rest) in [
        ("kept-elsewhere", ELSEWHERE, DIRECTIVE),
        ("kept-using", DEP, "int g() { using llvm::f; return f(); }"),
        ("kept-qualified", DEP, "int g() { return llvm::f(); }"),
    ] {
        let source = beside_dependency(rest);
        moves(tag, &[dep, ("m.cpp", &source), OTHER], (2, 0), 0);
    }
}
