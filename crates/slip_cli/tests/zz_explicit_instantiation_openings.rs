//! Review probes for the Kiln pin that records each explicit instantiation
//! directive's own written opening (Kiln WP-4738/WP-4753) and the removal of
//! the `explicit_instantiation_opening_unknown` guard (ledger row 120).
//!
//! Each case moves `legacy` to `acme` with `slip migrate run` and checks that
//! the plan completes in one round with no frozen reader, that every directive
//! lands in the namespace its template lands in, and that Clang accepts the
//! main file with and without the overlay.

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::fs;
use std::path::Path;

use slip_model::json::{self, Value};

fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(entries) = v else { return None };
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    match field(v, key) {
        Some(Value::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn int(v: &Value, key: &str) -> Option<i128> {
    match field(v, key) {
        Some(Value::Int(n)) => Some(*n),
        _ => None,
    }
}

/// The overlay image of `file`, or `None` when the run did not change it.
fn image(vfs: &Path, file: &str) -> Option<String> {
    let overlay = json::parse(&fs::read(vfs).unwrap()).unwrap();
    let Some(Value::Array(dirs)) = field(&overlay, "roots") else { panic!("no roots") };
    dirs.iter()
        .filter_map(|d| match field(d, "contents") {
            Some(Value::Array(files)) => Some(files),
            _ => None,
        })
        .flatten()
        .find(|e| text(e, "name") == Some(file))
        .map(|e| fs::read_to_string(text(e, "external-contents").unwrap()).unwrap())
}

fn syntax_ok(main: &Path, include: &Path, vfs: Option<&Path>) -> bool {
    let mut clang = oracle::oracle().compile();
    clang.args(["-std=c++20", "-fsyntax-only"]).arg(format!("-I{}", include.display()));
    if let Some(vfs) = vfs {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    let out = clang.arg(main).output().unwrap();
    if !out.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    }
    out.status.success()
}

/// Runs one case: `files` under `src/`, `definition.cpp` the only observer.
/// `expect` lists `(file, needle)` pairs each overlay image must contain.
fn case(name: &str, files: &[(&str, &str)], policy: &str, expect: &[(&str, &str)]) {
    let root = case_scratch::Scratch::in_test_root_or_temp(&format!("slip-cli-zz-ei-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (f, t) in files {
        fs::write(src.join(f), t).unwrap();
    }
    let main = src.join("definition.cpp");
    let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let s = src.display();
    fs::write(
        src.join("compile_commands.json"),
        format!(
            "[{{\"directory\": \"{s}\", \"file\": \"{s}/definition.cpp\", \"arguments\": \
             [\"{cc}\", \"-std=c++20\", \"-I{s}\", \"-c\", \"{s}/definition.cpp\"]}}]\n"
        ),
    )
    .unwrap();
    assert!(syntax_ok(&main, &src, None), "{name}: the input compiles");
    let summary = root.join("summary.json");
    let vfs = root.join("vfs.json");
    let mut cmd = proc::program(env!("CARGO_BIN_EXE_slip"));
    cmd.args(["migrate", "run", "--db"])
        .arg(src.join("compile_commands.json"))
        .args(["--from", "legacy", "--to", "acme", "--owned"])
        .arg(&src)
        .arg("--store")
        .arg(root.join("store"))
        .arg("--rounds-dir")
        .arg(root.join("rounds"))
        .arg("--summary")
        .arg(&summary)
        .arg("--vfs")
        .arg(&vfs)
        .args(["-j", "1"])
        .env("SLIP_HARNESS", "1");
    if !policy.is_empty() {
        fs::write(root.join("policy.txt"), policy).unwrap();
        cmd.arg("--policy").arg(root.join("policy.txt"));
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    assert_eq!(text(&summary, "plan_state"), Some("complete"), "{name}");
    assert_eq!(text(&summary, "stop_reason"), Some("refusal_free"), "{name}");
    let Some(Value::Array(rounds)) = field(&summary, "rounds") else { panic!("{name}: rounds") };
    let [round] = rounds.as_slice() else { panic!("{name}: expected one round") };
    assert_eq!(int(round, "unparsed"), Some(0), "{name}");
    assert_eq!(int(round, "frozen_total"), Some(0), "{name}");
    assert_eq!(text(round, "edit_set_state"), Some("accepted"), "{name}");
    for (file, needle) in expect {
        let img = image(&vfs, file).unwrap_or_else(|| panic!("{name}: {file} unchanged"));
        assert!(img.contains(needle), "{name}: {file} lacks {needle:?}:\n{img}");
    }
    assert!(syntax_ok(&main, &src, Some(&vfs)), "{name}: the image compiles");
}

const BOX_H: &str = "namespace legacy {\nnamespace cl {\n\
    template<class T> struct Box { T value; int get() const { return 1; } };\n\
    extern template struct Box<int>;\nint after() { return 0; }\n}\n}\n";

/// A class template's definition in another file moves with it.
#[test]
fn zz_ei_class_definition_in_another_file_moves() {
    case(
        "a",
        &[
            ("declarations.h", BOX_H),
            (
                "definition.cpp",
                "#include \"declarations.h\"\n\
                 namespace legacy { namespace cl { template struct Box<int>; } }\n\
                 int main() { return legacy::cl::Box<int>{legacy::cl::after()}.value; }\n",
            ),
        ],
        "",
        &[("definition.cpp", "namespace acme { namespace cl { template struct Box<int>; } }")],
    );
}

/// A definition written with a qualified name at file scope is respelled.
#[test]
fn zz_ei_qualified_definition_at_file_scope_is_respelled() {
    case(
        "b",
        &[
            ("declarations.h", BOX_H),
            (
                "definition.cpp",
                "#include \"declarations.h\"\ntemplate struct legacy::cl::Box<int>;\n\
                 int main() { return legacy::cl::Box<int>{legacy::cl::after()}.value; }\n",
            ),
        ],
        "",
        &[("definition.cpp", "template struct acme::cl::Box<int>;")],
    );
}

/// A member function's directive in another opening moves with its class.
#[test]
fn zz_ei_member_definition_in_another_opening_moves() {
    case(
        "d",
        &[
            ("declarations.h", BOX_H),
            (
                "definition.cpp",
                "#include \"declarations.h\"\n\
                 namespace legacy { namespace cl { template int Box<int>::get() const; } }\n\
                 int main() { return legacy::cl::Box<int>{legacy::cl::after()}.get() - 1; }\n",
            ),
        ],
        "",
        &[("definition.cpp", "namespace acme { namespace cl { template int Box<int>::get() const; } }")],
    );
}

/// A directive in the namespace enclosing an inline namespace moves.
#[test]
fn zz_ei_directive_outside_inline_namespace_moves() {
    case(
        "e",
        &[
            (
                "declarations.h",
                "namespace legacy {\ninline namespace v1 {\ntemplate<class T> struct Box { T value; };\n\
                 extern template struct Box<int>;\n}\nint after() { return 0; }\n}\n",
            ),
            (
                "definition.cpp",
                "#include \"declarations.h\"\nnamespace legacy { template struct Box<int>; }\n\
                 int main() { return legacy::Box<int>{legacy::after()}.value; }\n",
            ),
        ],
        "",
        &[("definition.cpp", "namespace acme { template struct Box<int>; }")],
    );
}

/// The template stays; a mover shares the directive's opening, which splits
/// and leaves the directive in `legacy::cl`.
#[test]
fn zz_ei_staying_template_keeps_its_directive_when_the_opening_splits() {
    case(
        "f",
        &[
            ("declarations.h", BOX_H),
            (
                "definition.cpp",
                "#include \"declarations.h\"\n\
                 namespace legacy { namespace cl { template struct Box<int>; int mover() { return 0; } } }\n\
                 int main() { return legacy::cl::Box<int>{legacy::cl::mover()}.value; }\n",
            ),
        ],
        "stay legacy::cl::Box\n",
        &[("definition.cpp", "namespace legacy { namespace cl {\n template struct Box<int>;")],
    );
}

/// The template moves; a stayer shares the directive's opening.
#[test]
fn zz_ei_moving_template_takes_its_directive_out_of_a_split_opening() {
    case(
        "g",
        &[
            ("declarations.h", BOX_H),
            (
                "definition.cpp",
                "#include \"declarations.h\"\n\
                 namespace legacy { namespace cl { template struct Box<int>; int stayer() { return 0; } } }\n\
                 int main() { return legacy::cl::Box<int>{legacy::cl::stayer()}.value; }\n",
            ),
        ],
        "stay legacy::cl::stayer()\n",
        &[("definition.cpp", "namespace acme { namespace cl { template struct Box<int>;")],
    );
}

/// Static data member, member function and variable template directives in
/// three openings, one of them split by a stayer.
#[test]
fn zz_ei_member_and_variable_directives_in_three_openings() {
    case(
        "j",
        &[
            (
                "declarations.h",
                "namespace legacy {\ntemplate<class T> struct S { static int n; int get() const; };\n\
                 template<class T> int S<T>::n = 1;\n\
                 template<class T> int S<T>::get() const { return n - 1; }\n\
                 template<class T> T zero = T();\nextern template struct S<int>;\n\
                 extern template int zero<int>;\nint keep() { return 0; }\n}\n",
            ),
            (
                "definition.cpp",
                "#include \"declarations.h\"\nnamespace legacy { template int S<int>::n; }\n\
                 namespace legacy { template int zero<int>; int keep2() { return 0; } }\n\
                 namespace legacy { template int S<int>::get() const; }\n\
                 int main() { return legacy::S<int>{}.get() + legacy::zero<int> + legacy::keep() + legacy::keep2(); }\n",
            ),
        ],
        "stay legacy::keep()\nstay legacy::keep2()\n",
        &[
            ("definition.cpp", "namespace acme { template int S<int>::n; }"),
            ("definition.cpp", "namespace acme { template int zero<int>;"),
            ("definition.cpp", "namespace acme { template int S<int>::get() const; }"),
        ],
    );
}

/// Two `extern template` declarations in two headers and a definition in a
/// split opening.
#[test]
fn zz_ei_two_extern_declarations_and_a_split_definition() {
    case(
        "k",
        &[
            (
                "declarations.h",
                "namespace legacy { namespace cl { template<class T> struct Box { T value; }; } }\n\
                 namespace legacy { namespace cl { extern template struct Box<int>; } }\n",
            ),
            (
                "other.h",
                "namespace legacy { namespace cl { extern template struct Box<int>; int other() { return 0; } } }\n",
            ),
            (
                "definition.cpp",
                "#include \"declarations.h\"\n#include \"other.h\"\n\
                 namespace legacy { namespace cl { int here() { return 0; } template struct Box<int>; } }\n\
                 int main() { return legacy::cl::Box<int>{legacy::cl::other()}.value + legacy::cl::here(); }\n",
            ),
        ],
        "stay legacy::cl::other()\nstay legacy::cl::here()\n",
        &[
            ("other.h", "namespace acme { namespace cl { extern template struct Box<int>;"),
            ("definition.cpp", "}} namespace acme { namespace cl {\n template struct Box<int>; } }"),
        ],
    );
}
