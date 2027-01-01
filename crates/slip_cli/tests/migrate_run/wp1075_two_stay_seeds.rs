//! WP-1075 (`spec/verify.md` §2.1, `spec/migrate.md` §4.3 S2,
//! `spec/landed/migrate/WP-1075.md`). Two rules kept an entity in the old namespace
//! before anything was judged, and no symbol needed it: an entity local to its
//! translation unit whose name a read-only macro spells in an owned opening, and a
//! function or variable with C language linkage that the run only sees declared. Both
//! move now, and the digest judges every reader.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp636_stays::same_value;
use super::*;

const OPTIONS: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];

const SLOT: &str = r"#pragma once
#define BIND_LABEL(TEXT)                                 \
namespace {                                              \
static const char* label_cell(int) { return TEXT; }      \
enum { label_width = sizeof(TEXT) };                     \
}
#define LABEL() label_cell(0)
";
const ENUM: &str = "enum { label_width = sizeof(TEXT) };                     \\\n";
const DIAL: &str = r#"#include "dep/slot.h"
namespace legacy { namespace panel {
BIND_LABEL("PANEL")
struct Dial { int first() const { return LABEL()[0] == 'P' ? label_width : 0; } };
} }
int main() { return legacy::panel::Dial{}.first() - 6; }
"#;
/// The patch of `DIAL`, which has nothing in the header of the macro.
const DIAL_MOVES: &str = r#"--- m.cpp
+++ m.cpp
@@ -1,6 +1,6 @@
 #include "dep/slot.h"
-namespace legacy { namespace panel {
+namespace acme { namespace panel {
 BIND_LABEL("PANEL")
 struct Dial { int first() const { return LABEL()[0] == 'P' ? label_width : 0; } };
 } }
-int main() { return legacy::panel::Dial{}.first() - 6; }
+int main() { return acme::panel::Dial{}.first() - 6; }
"#;

const PROBE: &str = r#"#pragma once
namespace legacy { namespace probe {
extern "C" {
int raw_sample_(int channel);
int raw_reset_();
}
struct Reader { int read(); };
} }
"#;
const READER: &str = r#"#include "probe.h"
namespace legacy { namespace probe {
int Reader::read() { return raw_sample_(2); }
} }
extern "C" int raw_sample_(int channel) { return channel + 1; }
extern "C" int raw_reset_() { return 0; }
int main() { legacy::probe::Reader r; return r.read() - 3; }
"#;

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
    patch: String,
}

/// Every program returns 0 from the sources, and from the image if one is published.
fn run(tag: &str, main: &str, files: &[(&str, &str)], policy: &str) -> Ran {
    let root = test_root(&format!("wp1075-{tag}"));
    let rounds = root.join("rounds");
    let options = [&OPTIONS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, summary) =
        run_to_end(&root, "3", main, policy, files, (&options, "c++23"), |_| {});
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    same_value("c++23", &root, &summary, 0);
    Ran { root, code, said, summary, patch }
}

impl Ran {
    fn end(&self) -> (i32, &str) {
        (self.code, get_str(&self.summary, "stop_reason").unwrap())
    }

    /// Name and rule of every unit that stays.
    fn stayers(&self) -> Vec<(&str, &str)> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let all = rows(census, "rows").iter();
        all.map(|row| (get_str(row, "name").unwrap(), get_str(row, "rule").unwrap())).collect()
    }

    /// The lines of the patch without those that it only shows: the names of the files
    /// and every line that goes or comes.
    fn changes(&self) -> String {
        let changed = |line: &&str| line.starts_with(['-', '+']);
        self.patch.split_inclusive('\n').filter(changed).collect()
    }

    /// Published, and nothing stays.
    fn moves(&self) {
        assert_eq!(self.end(), (0, "refusal_free"), "{}", self.said);
        assert_eq!(self.stayers(), [], "{}", self.patch);
        assert_eq!(get_u64(&self.summary, "decided_by_digest"), Some(1), "{}", self.said);
    }

    /// Nothing is published. The class and the kind of the only item, and its place.
    fn item(&self) -> ([String; 2], (String, u64)) {
        assert_eq!((self.end(), &*self.patch), ((1, "conflicts"), ""), "{}", self.said);
        let list = json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap();
        let [item] = items(&list) else { panic!("{list:?}") };
        let [class, kind, ..] = what(item);
        let (file, line, _) = at(item);
        ([class.into(), kind.into()], (file.into(), line))
    }
}

/// Program A. Before, `label_cell` stayed, no text could hold it in the old namespace,
/// and the run ended with nothing moved.
#[test]
fn wp1075_what_a_read_only_macro_writes_for_one_unit_moves() {
    let ran = run("label", DIAL, &[("dep/slot.h", SLOT)], "");
    ran.moves();
    assert_eq!(ran.patch, DIAL_MOVES);
}

/// Without the enumeration the opening was written, and the image did not parse. The
/// same for a function that is `static` and has no unnamed namespace around it.
#[test]
fn wp1075_a_function_alone_moves_with_its_opening() {
    let dial = DIAL.replace("? label_width", "? 6");
    let alone = SLOT.replace(ENUM, "");
    let unnamed = "namespace {                                              \\\n";
    let is_static = alone.replace(unnamed, "").replace("}      \\\n}\n", "}\n");
    assert!(!is_static.contains("namespace") && is_static.contains("static"), "{is_static}");
    let expected = DIAL_MOVES.replace("? label_width", "? 6");
    for (tag, slot) in [("alone", alone), ("static", is_static)] {
        let ran = run(tag, &dial, &[("dep/slot.h", &slot)], "");
        ran.moves();
        assert_eq!(ran.patch, expected, "{tag}");
    }
}

/// Control: the header of the macro is owned. The patch is that of before.
#[test]
fn wp1075_the_macro_of_an_owned_header_is_as_before() {
    let ran = run("owned", &DIAL.replace("dep/", ""), &[("slot.h", SLOT)], "");
    ran.moves();
    assert_eq!(ran.patch, DIAL_MOVES.replace("dep/", ""));
}

/// Control: the function has external linkage, so a binary may define it. It stays the
/// dependency's, and the run ends as before.
#[test]
fn wp1075_a_function_with_external_linkage_is_the_dependencys_as_before() {
    let slot = "#pragma once
#define BIND_LABEL(TEXT) const char* label_cell(int) { return TEXT; }
#define LABEL() label_cell(0)\n";
    let dial = DIAL.replace("? label_width", "? 6");
    let ran = run("external", &dial, &[("dep/slot.h", slot)], "");
    let expected = ["spelling", "sema_undeclared_var_use"].map(String::from);
    assert_eq!(ran.item(), (expected, ("slot.h".into(), 3)));
    let dial = ("legacy::panel::Dial", "-:abandoned");
    assert_eq!(ran.stayers()[0], dial, "{:?}", ran.stayers());
}

/// The macro that is used names the old namespace, and no edit reaches its text. Nothing
/// is published, and the one item has the place of the text and of the use.
#[test]
fn wp1075_a_read_only_macro_that_names_the_old_namespace_is_an_item() {
    let slot = SLOT.replace("LABEL() label", "LABEL() ::legacy::panel::label");
    let ran = run("names-it", DIAL, &[("dep/slot.h", &slot)], "");
    let expected = ["spelling", "sema_no_member"].map(String::from);
    assert_eq!(ran.item(), (expected, ("slot.h".into(), 7)));
    let list = json::parse(file(&ran.root, "conflicts.json").as_bytes()).unwrap();
    let [used] = rows(&items(&list)[0], "used_at") else { panic!("{list:?}") };
    assert!(get_str(used, "file").unwrap().ends_with("src/m.cpp"), "{used:?}");
    assert_eq!(get_u64(used, "line"), Some(4), "{used:?}");
}

/// Control: a person's `stay` holds the function, and the run ends as before.
#[test]
fn wp1075_a_stay_that_a_person_writes_is_kept() {
    let policy = "stay legacy::panel::(anonymous namespace)::label_cell\n";
    let ran = run("stay", DIAL, &[("dep/slot.h", SLOT)], policy);
    assert_eq!((ran.end(), &*ran.patch), ((0, "base_verified"), ""), "{}", ran.said);
    let stays = ran.stayers();
    assert_eq!(stays.len(), 3, "{stays:?}");
    let held = ("legacy::panel::(anonymous namespace)::label_cell(int)", "S3:policy");
    assert!(stays.contains(&held), "{stays:?}");
}

/// Program B. Before, the C function stayed, nothing could hold it in an opening with a
/// class that is pinned, and the item was `opening_not_written`.
#[test]
fn wp1075_a_c_function_that_is_only_declared_moves() {
    let ran = run("probe", READER, &[("probe.h", PROBE)], "");
    ran.moves();
    let opening = "-namespace legacy { namespace probe {\n+namespace acme { namespace probe {\n";
    assert!(ran.patch.contains(&format!("{opening} extern \"C\" {{\n")), "{}", ran.patch);
    assert!(ran.patch.contains(&format!("{opening} int Reader::read()")), "{}", ran.patch);
    assert!(!ran.patch.contains("+extern"), "{}", ran.patch);
}

/// The same with a variable in the block.
#[test]
fn wp1075_a_c_variable_that_is_only_declared_moves() {
    let probe = PROBE.replace("raw_reset_();", "raw_reset_();\nextern int raw_level_;");
    let reader = READER
        .replace("raw_sample_(2)", "raw_sample_(2) + raw_level_")
        .replace("int main", "extern \"C\" { int raw_level_ = 0; }\nint main");
    let ran = run("level", &reader, &[("probe.h", &probe)], "");
    ran.moves();
    // The block and the definition of the variable keep their text.
    let expected = "--- m.cpp
+++ m.cpp
-namespace legacy { namespace probe {
+namespace acme { namespace probe {
-int main() { legacy::probe::Reader r; return r.read() - 3; }
+int main() { acme::probe::Reader r; return r.read() - 3; }
--- probe.h
+++ probe.h
-namespace legacy { namespace probe {
+namespace acme { namespace probe {
";
    assert_eq!(ran.changes(), expected);
}

/// The block is in an unnamed namespace. Before, the front end had no movement for the
/// stay (`StayInUnnamedNamespace`), and the reader was refused.
#[test]
fn wp1075_a_c_function_in_an_unnamed_namespace_moves() {
    let main = r#"namespace legacy { namespace probe {
namespace { extern "C" { int raw_tick_(); } int once() { return raw_tick_(); } }
int run() { return once(); }
} }
extern "C" int raw_tick_() { return 3; }
int main() { return legacy::probe::run() - 3; }
"#;
    let ran = run("tick", main, &[], "");
    ran.moves();
    assert!(!ran.patch.contains("legacy::probe::raw_tick_"), "{}", ran.patch);
    let expected = "--- m.cpp
+++ m.cpp
-namespace legacy { namespace probe {
+namespace acme { namespace probe {
-int main() { return legacy::probe::run() - 3; }
+int main() { return acme::probe::run() - 3; }
";
    assert_eq!(ran.changes(), expected);
}

/// Control: with C++ language linkage the namespace is in the symbol. The function stays
/// by S2, and the caller that moves names it.
#[test]
fn wp1075_a_cxx_function_that_is_only_declared_stays() {
    for (tag, declared) in [
        ("cxx", "int raw_sample_(int channel);"),
        ("extern", "extern int raw_sample_(int channel);"),
    ] {
        let main = format!(
            "namespace legacy {{ namespace probe {{\n{declared}\n\
             int run() {{ return raw_sample_(2); }}\n}} }}\n\
             int main() {{ return legacy::probe::run() - 3; }}\n"
        );
        // The unit that defines it is no part of the run.
        let library =
            "namespace legacy { namespace probe { int raw_sample_(int c) { return c + 1; } } }\n";
        let root = test_root(&format!("wp1075-{tag}"));
        let (code, said, summary) =
            run_to_end(&root, "3", &main, "", &[], (&OPTIONS, "c++23"), |_| {});
        fs::write(root.join("src/library.cpp"), library).unwrap();
        same_value("c++23", &root, &summary, 0);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let ran = Ran { root, code, said, summary, patch };
        assert_eq!(ran.end(), (0, "refusal_free"), "{tag}: {}", ran.said);
        let stays = [("legacy::probe::raw_sample_(int)", "S2:declared_only")];
        assert_eq!(ran.stayers(), stays, "{tag}: {}", ran.patch);
        assert!(ran.patch.contains("::legacy::probe::raw_sample_(2)"), "{tag}: {}", ran.patch);
    }
}

/// A C function that a sibling with C++ language linkage keeps company, which stays. The
/// definition and a declaration at global scope declare where they stand, so they keep
/// their text, and so does a call that finds them. With the path of the namespace on the
/// declaration, `extern "C" int acme::p::raw_a_(int);`, that call found nothing.
#[test]
fn wp1075_a_c_declaration_at_global_scope_keeps_its_text() {
    let block = "namespace legacy { namespace p {\nextern \"C\" { int raw_a_(int); }\n";
    let rest = "int run() { return raw_a_(2); }\n} }\n";
    let global = "extern \"C\" int raw_a_(int);\nint g() { return raw_a_(2); }\n";
    let defined = "extern \"C\" int raw_a_(int c) { return c + 1; }\n";
    let main = "int main() { return legacy::p::run() - 3; }\n";
    let provided = "int legacy::p::other_() { return 0; }\n";
    let sibling = ("legacy::p::other_()", "S3:policy");
    for (tag, near, text, policy, stays) in [
        // The overload is only declared, and nothing calls it, so it moves too.
        ("defined", "int raw_a_(char *);\n", defined.to_owned(), "", &[][..]),
        (
            "global",
            "int other_();\n",
            [provided, global, defined].concat(),
            "stay legacy::p::other_()\n",
            &[sibling],
        ),
        (
            "sibling",
            "int other_();\n",
            [provided, defined].concat(),
            "stay legacy::p::other_()\n",
            &[sibling],
        ),
    ] {
        let source = [block, near, rest, &text, main];
        let ran = run(tag, &source.concat(), &[], policy);
        assert_eq!(ran.end(), (0, "refusal_free"), "{tag}: {}", ran.said);
        assert!(!ran.patch.contains("p::raw_a_(int"), "{tag}: {}", ran.patch);
        assert_eq!(ran.stayers(), stays, "{tag}: {}", ran.patch);
        // Only the sibling that stays splits the opening.
        let split = "-int other_();\n+}} namespace legacy { namespace p { int other_(); }} \
                     namespace acme { namespace p {\n";
        let expected = format!(
            "--- m.cpp\n+++ m.cpp\n-namespace legacy {{ namespace p {{\n\
             +namespace acme {{ namespace p {{\n{}-{main}+{}",
            if stays.is_empty() { "" } else { split },
            main.replace("legacy", "acme")
        );
        assert_eq!(ran.changes(), expected, "{tag}");
    }
}

/// A read-only header declares the C variable or function in the old namespace too, before
/// the owned file or after it. The declaration of the owned file moves with its opening,
/// which had to be split for it. All of them name one entity.
#[test]
fn wp1075_a_c_name_that_a_dependency_declares_too_moves_with_its_opening() {
    let variable = ("extern int raw_a_;", "raw_a_", "int raw_a_ = 1;");
    let function = ("int raw_a_(int);", "raw_a_(1)", "int raw_a_(int c) { return c; }");
    for (tag, (declared, used, defined), first) in [
        ("dep-variable", variable, true),
        ("dep-function", function, true),
        ("dep-variable-after", variable, false),
        ("dep-function-after", function, false),
    ] {
        let include = "#include \"dep/c.h\"\n";
        let (before, after) = if first { (include, "") } else { ("", include) };
        let block = format!("extern \"C\" {{ {declared} }}\n");
        let header = format!("#pragma once\nnamespace legacy {{\n{block}}}\n");
        let main = format!(
            "{before}namespace legacy {{\nstruct M {{ int v; }};\n{block}\
             namespace n {{ constexpr int two = 2; }}\n\
             int own() {{ return {used}; }}\n}}\n{after}using namespace legacy::n;\n\
             int far() {{ return legacy::{used}; }}\nextern \"C\" {{ {defined} }}\n\
             int main() {{ return far() + legacy::own() + legacy::M{{0}}.v - two; }}\n"
        );
        let ran = run(tag, &main, &[("dep/c.h", &header)], "");
        assert_eq!(ran.end(), (0, "refusal_free"), "{tag}: {}", ran.said);
        assert!(ran.stayers().is_empty(), "{tag}: {}", ran.patch);
        for kept in [&block, &format!("int far() {{ return legacy::{used}; }}\n"), defined] {
            assert!(!ran.patch.contains(&format!("+{}", kept.trim_end())), "{tag}: {}", ran.patch);
        }
        assert!(!ran.patch.contains("+} namespace legacy"), "{tag}: {}", ran.patch);
        let expected = "--- m.cpp
+++ m.cpp
-namespace legacy {
+namespace acme {
-using namespace legacy::n;
+using namespace acme::n;
-int main() { return far() + legacy::own() + legacy::M{0}.v - two; }
+int main() { return far() + acme::own() + acme::M{0}.v - two; }
";
        assert_eq!(ran.changes(), expected, "{tag}");
    }
}
