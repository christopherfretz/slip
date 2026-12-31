//! WP-901: a read-only library header that includes a file through a macro,
//! migrated end to end (`spec/verify.md` §2.1 rule (2)(g)). A directive whose
//! operand read only the library's own definitions is judged as the inclusion of
//! the same header written out, and the readers of the library are published.
//! Where the plan leaves a command of the database out, every such directive keeps
//! the reader back, and so does an operand that owned text defines in either.
use super::one_pass::by_digest;
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const WHOLE: &[&str] = &["--judged-control"];
/// A command of a compiler that Slip does not read is in the database too.
const LEFT_OUT: &[&str] = &["--judged-control", "--allow-not-compiled=cl"];
const CAUSE: &str = "ownership/skipped-group-reads-owned-macro";

const BOX: &str = "namespace vend { template <class T> struct Box { T t; }; }\n";
const USER: (&str, &str) = ("dep/user.h", "#pragma once\n");
/// Its value is 1.
const READER: &str = "#include \"lib.h\"
namespace legacy { struct W { int x; }; int use(W w) { vend::Box<W> b{w}; return b.t.x; } }
int main() { return legacy::use(legacy::W{1}); }
";

/// The library names the file, unless its user does.
const DEFAULTED: &str = "#pragma once
#if !defined(VEND_USER_CONFIG) && !defined(VEND_NO_USER_CONFIG)
#  define VEND_USER_CONFIG <user.h>
#endif
#ifdef VEND_USER_CONFIG
#  include VEND_USER_CONFIG
#endif
";
const FIXED: &str = "#pragma once
#define VEND_USER_CONFIG <user.h>
#include VEND_USER_CONFIG
";

struct Ran {
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
}

impl Ran {
    /// The program's value before the published change and after it.
    fn values(&self, units: &[&str], standard: &str) -> (i32, i32) {
        // `value_of` compiles in `src`, and gives no search directory.
        let units = [units, &["-Idep", "-DCFG=\"a.h\""]].concat();
        let before = value_of(&self.root, "src", &units, standard);
        apply(&self.root);
        (before, value_of(&self.root, "src", &units, standard))
    }

    /// Nothing is published, and the run names the rule.
    fn is_kept_back(&self, at: &str) {
        assert!(self.patch.is_empty(), "{at}: {}", self.patch);
        assert!(format!("{:?}", self.summary).contains(CAUSE), "{at}: {:?}", self.summary);
    }
}

fn run(name: &str, world: &[&str], standard: &str, main: &str, files: &[(&str, &str)]) -> Ran {
    let root = test_root(&format!("computed-include-{name}-{}-{}", world.len(), &standard[3..]));
    let configure = |db: &Path| {
        let raw = fs::read_to_string(db).unwrap();
        let dep = root.join("src/dep");
        let flags = format!("\"-std={standard}\", \"-I{}\", \"-DCFG=\\\"a.h\\\"\"", dep.display());
        let mut raw = raw.replace("\"-std=c++20\"", &flags);
        if world == LEFT_OUT {
            let command = format!(
                ", {{\"directory\": \"{}\", \"file\": \"left.cpp\", \
                 \"arguments\": [\"cl\", \"/c\", \"left.cpp\"]}}",
                db.parent().unwrap().display()
            );
            raw.insert_str(raw.rfind(']').unwrap(), &command);
        }
        fs::write(db, raw).unwrap();
    };
    let (code, said, summary) = run_to_end(&root, "", main, "", files, (world, "c++20"), configure);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    // A patch that a command of the database did not judge has its own status.
    let expected = if world == LEFT_OUT && !patch.is_empty() { 4 } else { 0 };
    assert_eq!(code, expected, "{said}");
    Ran { root, summary, patch }
}

#[test]
fn library_that_names_its_own_file_is_published() {
    let _back_out = back_out::back_out();
    for (name, library) in [("defaulted", DEFAULTED), ("fixed", FIXED)] {
        let library = format!("{library}{BOX}");
        let files = [("dep/lib.h", library.as_str()), USER];
        for standard in STANDARDS {
            let at = format!("{name} {standard}");
            run(name, LEFT_OUT, standard, READER, &files).is_kept_back(&at);
            let ran = run(name, WHOLE, standard, READER, &files);
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{at}");
            let census = get_field(&ran.summary, "stayer_census").unwrap();
            assert_eq!(get_u64(census, "movers"), Some(2), "{at}: {census:?}");
            assert!(ran.patch.contains("+namespace acme { struct W"), "{at}: {}", ran.patch);
            assert_eq!(ran.values(&["m.cpp"], standard), (1, 1), "{at}: {}", ran.patch);
        }
    }
}

#[test]
fn operand_that_owned_text_defines_keeps_the_reader_back() {
    let _back_out = back_out::back_out();
    let library = format!("{DEFAULTED}{BOX}");
    let hooks = ("hooks.h", "#define VEND_USER_CONFIG <user.h>\n");
    let files = [("dep/lib.h", library.as_str()), USER, hooks];
    let reader = format!("#include \"hooks.h\"\n{READER}");
    for standard in STANDARDS {
        for world in [LEFT_OUT, WHOLE] {
            run("owned", world, standard, &reader, &files)
                .is_kept_back(&format!("{world:?} {standard}"));
        }
    }
}

/// A reader of `dep/dep.h`, which starts with `head`, and the library's own
/// source, which is no reader of the run: the file `dep.h` includes in its own
/// build is `b.h`, which reads `own.h`. When `legacy::size(int)` moves, that
/// source calls its own overload, and the program's value goes from 7 to 44.
/// `build` stands for the options of the library's own build.
fn another_build(name: &str, world: &[&str], first: &str, head: &str, build: &str) -> Ran {
    let main = format!(
        "{first}#include \"own.h\"\n#include \"dep/dep.h\"\n\
         int main() {{ return dep::call() + legacy::size(0); }}\n"
    );
    let dep = format!("#pragma once\n{head}namespace dep {{ int call(); }}\n");
    let files = [
        ("own.h", "#pragma once\nnamespace legacy { int size(int v); }\n"),
        ("own.cpp", "#include \"own.h\"\nint legacy::size(int v) { return v + 3; }\n"),
        ("dep/dep.h", &*dep),
        ("dep/a.h", ""),
        ("dep/b.h", "#include \"../own.h\"\n"),
        ("dep/pre.h", "#pragma once\n#define a b\n"),
    ];
    let ran = run(name, world, "c++20", &main, &files);
    let library = "#include \"dep.h\"\n\
                   namespace legacy { inline int size(long v) { return v + 40; } }\n\
                   int dep::call() { return legacy::size(1); }\n";
    fs::write(ran.root.join("src/dep/dep.cpp"), format!("{build}{library}")).unwrap();
    ran
}

/// The run publishes, and the build that the database does not show has another
/// value after the change.
fn changes_the_other_build(ran: &Ran, at: &str) {
    assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{at}");
    let values = ran.values(&["m.cpp", "own.cpp", "dep/dep.cpp"], "c++20");
    assert_eq!(values, (7, 44), "{at}: no longer this limit");
}

fn only_a_whole_plan_publishes(name: &str, first: &str, head: &str, build: &str) {
    another_build(name, LEFT_OUT, first, head, build).is_kept_back(name);
    changes_the_other_build(&another_build(name, WHOLE, first, head, build), name);
}

/// The library's own build has no owned `#undef a` and includes `b.h`; the
/// database does not show it.
#[test]
fn wp901_known_limit_identifier_left_in_the_operand() {
    let _back_out = back_out::back_out();
    let first = "#include \"dep/pre.h\"\n#undef a\n";
    let head = "#include \"pre.h\"\n#define H <a.h>\n#include H\n";
    only_a_whole_plan_publishes("left", first, head, "");
}

/// The library's own build has no owned `OWN_X`, takes the group skipped here
/// and includes `b.h`; the database does not show it.
#[test]
fn wp901_known_limit_operand_defined_in_a_skipped_group() {
    let _back_out = back_out::back_out();
    let head = "#ifndef OWN_X\n#define H \"b.h\"\n#endif\n#ifndef H\n#define H \"a.h\"\n#endif\n\
                #include H\n";
    only_a_whole_plan_publishes("skipped", "#define OWN_X 1\n", head, "");
    let head = "#define H \"a.h\"\n#ifndef OWN_X\n#undef H\n#define H \"b.h\"\n#endif\n\
                #include H\n";
    only_a_whole_plan_publishes("redefined", "#define OWN_X 1\n", head, "");
}

/// The library's own build has another `-DCFG`, and includes `b.h`; the database
/// does not show it.
#[test]
fn wp901_known_limit_operand_of_the_command_line() {
    let _back_out = back_out::back_out();
    let build = "#undef CFG\n#define CFG \"b.h\"\n";
    only_a_whole_plan_publishes("cmdline", "", "#include CFG\n", build);
}

/// The library's own build has no owned `OWN_X` and includes `b.h`; the database
/// does not show it. Both inclusions are written out, and both plans publish,
/// as they did before WP-901 (limit (ii)).
#[test]
fn wp901_known_limit_written_choice_in_a_skipped_group() {
    let _judge = by_digest();
    let head = "#ifndef OWN_X\n#define S 1\n#endif\n#ifndef S\n#include \"a.h\"\n#else\n\
                #include \"b.h\"\n#endif\n";
    for world in [LEFT_OUT, WHOLE] {
        let ran = another_build("written", world, "#define OWN_X 1\n", head, "");
        changes_the_other_build(&ran, &format!("{world:?}"));
    }
}
