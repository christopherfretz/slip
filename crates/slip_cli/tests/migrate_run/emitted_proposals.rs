//! Symbols that the front end does not name, paired by their order
//! (`spec/landed/migrate/WP-862.md`), in runs of the command with each
//! compiler. Images written by hand are in `emitted_module/judged.rs`.

use super::emitted_images::{Compiler, Program, Ran, STANDARDS, clang, gccs};
use super::wp463_ladders::rows;
use super::*;

const JUDGED: &str = "--judged-control";
const SAID: &str = "the compiler emits something else";
const O0: &[&str] = &["-O0"];

fn compilers(what: &str) -> Vec<Compiler> {
    let mut all = gccs(what);
    all.push(clang());
    all
}

/// `[pairs, refused by the rule]` of the summary.
pub(super) fn by_order(ran: &Ran, rule: &str) -> [u64; 2] {
    let readers = ran.summary.get("emitted_readers").unwrap();
    let counts = readers.get("paired_by_order").unwrap();
    let refused = counts.get("refused").unwrap();
    [get_u64(counts, "pairs").unwrap(), get_u64(refused, rule).unwrap()]
}

/// §1: a static local of an inline function and its guard, a closure and what
/// it is called by, and a name with an ABI tag.
#[test]
fn wp862_a_symbol_without_a_name_is_published() {
    let forms = [
        (
            "static-local",
            "namespace legacy { inline int &count() { static int n = 3; return ++n; } }
int main() { return legacy::count() + 3; }
",
        ),
        (
            "closure",
            "namespace legacy { inline int k() { auto f = [](int x) { return x + 4; }; return f(3); } }
int main() { return legacy::k(); }
",
        ),
        (
            "abi-tag",
            "namespace legacy { inline __attribute__((abi_tag(\"v2\"))) int made() { return 7; } }
int main() { return legacy::made(); }
",
        ),
    ];
    for (tag, main) in forms {
        let program = Program { tag, dep: "", main };
        for compiler in &compilers("a symbol without a name") {
            for standard in STANDARDS {
                let ran = program.run_with(compiler, standard, JUDGED, O0);
                ran.published(compiler, standard, [7, 7]);
                // A closure is local, and the tag is in the proposal.
                let pairs = u64::from(tag == "static-local");
                assert_eq!(by_order(&ran, "undefined"), [pairs, 0], "{}", ran.at);
            }
        }
    }
}

/// §1: the text that holds the function's name changes, and is refused as ever.
#[test]
fn wp862_a_changed_text_beside_a_static_local_is_refused() {
    let _back_out = back_out::back_out();
    let main = "namespace legacy {
inline int &count() { static int n = 3; return __PRETTY_FUNCTION__[5] == 'l' ? ++n : n; }
}
int main() { return legacy::count() + 3; }
";
    let program = Program { tag: "static-local-text", dep: "", main };
    for compiler in &compilers("a text beside a static local") {
        for standard in STANDARDS {
            let ran = program.run_with(compiler, standard, JUDGED, O0);
            // g++ reads the character out of the text.
            let gcc = compiler.name != "clang";
            ran.refused_for(if gcc { "the operand 108 became 97" } else { SAID });
        }
    }
}

/// The value of the source of a run and that of its published image, of
/// `files`.
fn values(ran: &Ran, compiler: &Compiler, standard: &str, files: &[&str]) -> [Option<i32>; 2] {
    let vfs = json::parse(&fs::read(ran.root.join("vfs.json")).unwrap()).unwrap();
    let changed: Vec<_> =
        rows(&vfs, "roots").iter().flat_map(|dir| rows(dir, "contents")).collect();
    let own = |image: bool| {
        let mut build = (compiler.build)();
        build.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(ran.root.join("src"));
        for name in files {
            let new = changed.iter().find(|file| get_str(file, "name") == Some(name));
            let new = new.filter(|_| image).map(|file| get_str(file, "external-contents").unwrap());
            let copy = ran.root.join(format!("own-{name}"));
            fs::copy(new.map_or_else(|| ran.root.join("src").join(name), PathBuf::from), &copy)
                .unwrap();
            build.arg(copy);
        }
        let out = build.arg("-o").arg(ran.root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{}: {}", ran.at, String::from_utf8_lossy(&out.stderr));
        proc::program(ran.root.join("prog")).status().unwrap().code()
    };
    [false, true].map(own)
}

/// §2: `g` is only used here, so nothing says what its new name stands for. A
/// second file that defines it does. The first form has a row in the file that uses
/// it (for g++ 13 since Kiln WP-6792), and needs no guess there.
#[test]
fn wp862_a_symbol_that_is_only_used_needs_a_reader_that_defines_it() {
    let _back_out = back_out::back_out();
    let forms = [
        ("requires", "template <class T> requires(sizeof(T) > 1) int g(const T &)"),
        ("alias", "template <class T, enable<(sizeof(T) > 1)> = 0> int g(const T &)"),
    ];
    let enable = "template <bool, class T> struct when {};
template <class T> struct when<true, T> { using type = T; };
template <bool B> using enable = typename when<B, int>::type;
";
    let class = "namespace legacy { struct E { int v; }; }\n";
    let uses = "extern int off;\nint main() { return off ? g(legacy::E{}) : 7; }\n";
    for (tag, g) in forms {
        let main = format!("{enable}{g};\n{class}{uses}");
        let other = format!(
            "{enable}{g} {{ return 7; }}\n{class}int off = 1;\ntemplate int g(const legacy::E &);\n"
        );
        let alone = Program { tag: &format!("only-used-{tag}"), dep: "", main: &main };
        let beside = Program { tag: &format!("only-used-defined-{tag}"), dep: "", main: &main };
        for compiler in &gccs("a function that is only used") {
            for standard in STANDARDS {
                let ran = alone.run_with(compiler, standard, JUDGED, O0);
                let named = tag == "requires";
                if named {
                    assert_eq!(by_order(&ran, "undefined"), [0, 0], "{}", ran.at);
                    assert!(ran.patch.contains("namespace acme"), "{}", ran.said);
                } else {
                    ran.refused_for("nothing compared defines the symbol");
                    assert_eq!(by_order(&ran, "undefined")[1], 1, "{}", ran.at);
                }
                let more = [("other.cpp", &*other)];
                let ran = beside.run_beside(compiler, standard, JUDGED, O0, &more);
                assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}", ran.said);
                // The file that defines it: g++ 14 has a second name there.
                let guess = u64::from(!named || compiler.name == "gcc-14");
                assert_eq!(by_order(&ran, "undefined"), [guess, 0], "{}", ran.at);
                let files = ["m.cpp", "other.cpp"];
                assert_eq!(values(&ran, compiler, standard, &files), [Some(7); 2], "{}", ran.at);
            }
        }
    }
}

/// §3: the type descriptor of an enumeration has no name, and shows nothing but
/// its own.
#[test]
fn wp862_a_type_descriptor_without_a_name_is_refused() {
    let _back_out = back_out::back_out();
    let main = "namespace legacy { enum class E { a }; }
int main() { try { throw legacy::E::a; } catch (legacy::E) { return 7; } }
";
    let program = Program { tag: "type-descriptor", dep: "", main };
    for compiler in &compilers("a type descriptor") {
        for standard in STANDARDS {
            let ran = program.run_with(compiler, standard, JUDGED, O0);
            ran.refused_for("a type descriptor shows nothing but its own name");
            assert_eq!(by_order(&ran, "type_descriptor")[1], 1, "{}", ran.at);
        }
    }
}

/// §1: a name that no text of g++ holds, of the front end's list for `v<int>`,
/// whose tag g++ leaves out, and proposed for what calls the closure through a
/// pointer. The symbol that g++ writes is then one without a name, and the
/// entity is counted.
#[test]
fn wp862_a_wrong_name_leaves_a_symbol_without_a_name() {
    let forms = [
        (
            "wrong-tag",
            "namespace legacy {
template <class T> __attribute__((abi_tag(\"t\"))) inline int v = 1;
template <> inline int v<int> = 7;
}
int main() { return legacy::v<int>; }
",
        ),
        (
            "wrong-closure",
            "namespace legacy {
inline int k() { int (*p)(int) = [](int x) { return x + 4; }; return p(3); }
}
int main() { return legacy::k(); }
",
        ),
    ];
    for (tag, main) in forms {
        let program = Program { tag, dep: "", main };
        for compiler in &compilers("a wrong name") {
            for standard in STANDARDS {
                let ran = program.run_with(compiler, standard, JUDGED, O0);
                ran.published(compiler, standard, [7, 7]);
                let readers = ran.summary.get("emitted_readers").unwrap();
                let counts = readers.get("paired_by_order").unwrap();
                let in_vain = get_u64(counts, "named_not_in_text").unwrap();
                let gcc = compiler.name != "clang";
                assert_eq!(by_order(&ran, "undefined"), [u64::from(gcc), 0], "{}", ran.at);
                assert_eq!(in_vain > 0, gcc, "{}: {in_vain}", ran.at);
            }
        }
    }
}
