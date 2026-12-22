//! A declaration in some other reader cannot supply a local import.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const HEADER: &str = "namespace legacy { struct Label { Label(const char*) {} }; }\nnamespace legacy { int other(); }\n";
const TABLE: &str =
    "struct Entry { legacy::Label name; };\nEntry items[] = {{legacy::Label(\"cpu\")}};\n";

#[test]
fn wp556_private_cut_precedes_the_include_and_spares_the_other_reader() {
    let root = test_root("wp556-requester");
    let inc = root.join("src/gen.inc");
    let summary = run_with_options(
        &root,
        "20",
        "#include \"def.h\"\n#include \"gen.inc\"\n",
        "stay legacy::other\n",
        &[
            ("def.h", HEADER),
            ("gen.inc", TABLE),
            (
                "unrelated.cpp",
                "#include \"def.h\"\nusing namespace legacy;\nint other_use(){return other();}\n",
            ),
        ],
        &["--judged-control", "--rebuilt", inc.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let aliases = rows(report(&summary), "aliases");
    assert_eq!(aliases.len(), 1, "{patch}");
    assert!(patch.contains("+ namespace legacy { using ::acme::Label; }"), "{patch}");
    let at = aliases[0].get("insertion").unwrap();
    assert!(get_str(at, "path").unwrap().ends_with("/m.cpp"));
    assert_eq!(get_str(at, "slot"), Some("Before/2"));
    assert_eq!(get_u64(at, "lo"), Some(b"#include \"def.h\"\n".len() as u64));
    assert!(!patch.contains("+++ gen.inc"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    wp343_compile_image(
        "private",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "unrelated.cpp"],
        &patch,
    );
}

#[test]
fn wp556_visible_shared_close_is_required_in_both_readers() {
    let root = test_root("wp556-common");
    let inc = root.join("src/gen.inc");
    let a = "#include \"def.h\"\n#include \"gen.inc\"\n";
    let b = "#include \"via.h\"\n#include \"gen.inc\"\n";
    let summary = run_with_options(
        &root,
        "20",
        a,
        "stay legacy::other\n",
        &[("def.h", HEADER), ("gen.inc", TABLE), ("via.h", "#include \"def.h\"\n"), ("b.cpp", b)],
        &["--judged-control", "--rebuilt", inc.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(rows(report(&summary), "aliases").len(), 1, "{patch}");
    let at = rows(report(&summary), "aliases")[0].get("insertion").unwrap();
    assert!(get_str(at, "path").unwrap().ends_with("/def.h"));
    assert_eq!(get_str(at, "slot"), Some("After/2"));
    assert_eq!(get_u64(at, "lo"), Some(HEADER.find('\n').unwrap() as u64));
    assert!(patch.contains("+namespace acme { struct Label { Label(const char*) {} }; }  namespace legacy { using ::acme::Label; }"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    wp343_compile_image(
        "common",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}

#[test]
fn wp556_stringized_argument_keeps_its_bytes_and_imports_before_the_member() {
    let root = test_root("wp556-argument");
    let source = r#"#include "def.h"
#define CHECK(expr) ((void)(expr), #expr)
const char *probe() {
#define acme bad
return CHECK(legacy::Label("name"));
#undef acme
}
#include "a.h"
"#;
    // The macro inside the member refutes the new spelling. The import
    // must precede the member, where the destination is still nameable.
    // The redeclaration is in this reader's inputs, but only after the use.
    let summary = run_with_options(
        &root,
        "20",
        source,
        "stay legacy::other\n",
        &[("def.h", HEADER), ("a.h", "namespace legacy { struct Label; }\n")],
        &["--judged-control"],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let ladder = report(&summary);
    assert_eq!(rows(ladder, "aliases").len(), 1, "{patch}");
    assert!(patch.contains("+ namespace legacy { using ::acme::Label; }"), "{patch}");
    let at = rows(ladder, "aliases")[0].get("insertion").unwrap();
    assert!(get_str(at, "path").unwrap().ends_with("/m.cpp"));
    assert_eq!(get_str(at, "slot"), Some("Before/2"));
    assert_eq!(get_u64(at, "lo"), Some(source.find("const char *probe").unwrap() as u64));
    assert!(!patch.contains("-return CHECK"), "{patch}");
    assert_eq!(get_str(ladder.get("judged_control").unwrap(), "stop"), Some("published"));
    wp343_compile_image("argument", &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}
