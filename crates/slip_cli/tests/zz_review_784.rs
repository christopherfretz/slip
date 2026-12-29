//! Review probes for WP-944. The first holds a limit of the rename of a
//! class; the other two are refusals of programs that need no refusal.
use std::path::PathBuf;
use std::process::Command;

fn run(name: &str, text: &str) -> (String, String) {
    let root: PathBuf = std::env::temp_dir().join(format!("zz-wp944-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.cpp"), text).unwrap();
    let dir = root.to_str().unwrap();
    std::fs::write(
        root.join("cdb.json"),
        format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"src/a.cpp\", \
             \"command\": \"clang++ -std=c++20 -c src/a.cpp\"}}]"
        ),
    )
    .unwrap();
    let slip = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_slip")).args(args).current_dir(&root).output();
        String::from_utf8(out.unwrap().stdout).unwrap()
    };
    let plan = slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    let plan = plan.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().to_owned();
    let owned = root.join("src");
    let out = slip(&[
        "rename", "--plan", &plan, "--from", "n::T", "--to", "U", "--kind", "class", "--owned",
        owned.to_str().unwrap(), "--store", "store", "--write",
    ]);
    let after = std::fs::read_to_string(root.join("src/a.cpp")).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    (out, after)
}

/// The string `__func__` gives in a constructor changes with the class's
/// name, and the rename is verified and written. `typeid` is not the only
/// such read.
#[test]
fn zz_review_function_name_strings_follow_the_class() {
    let text = "extern \"C\" int puts(const char*);\n\
        namespace n { struct T { T() { puts(__func__); puts(__PRETTY_FUNCTION__); } }; }\n\
        int main() { n::T t; return 0; }\n";
    let (out, after) = run("func", text);
    assert!(out.lines().any(|l| l == "state verified"), "{out}");
    assert!(after.contains("struct U { U()"), "{after}");
}

/// A destructor whose name is a macro's argument after a `~` of the macro's
/// body: refused `subject_unreachable` at this head.
#[test]
fn zz_review_destructor_name_from_a_macro_argument() {
    let text = "#define DTOR(N) ~N() {}\nnamespace n { struct T { DTOR(T) int v = 0; }; }\n\
        int main() { n::T t; return t.v; }\n";
    let (out, after) = run("dtor", text);
    assert!(after.contains("DTOR(U)"), "{out}");
}

/// `using A<int>::A;` with an alias template: the alias keeps its name, so
/// only `n::T` changes. Refused `site_refused not_plain` at this head.
#[test]
fn zz_review_alias_template_names_the_constructor() {
    let text = "namespace n { struct T { int v; T(int x) : v(x) {} }; \
        template <class X> using A = T; }\n\
        struct D : n::A<int> { using n::A<int>::A; };\nint main() { D d(1); return d.v - 1; }\n";
    let (out, after) = run("alias", text);
    assert!(after.contains("struct U {") && after.contains("using n::A<int>::A;"), "{out}");
}
