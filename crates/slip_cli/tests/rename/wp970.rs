//! A name that a macro only makes a string of, or pastes into another one, does
//! not refuse a rename (`spec/landed/verify/WP-948.md` §2). What is written is
//! built and run. The programs are reduced from real code. Work package WP-970.

use slip_model::json::Value;

use super::wp957::{COMPARE, End, Run};
use super::{Tree, proc, run_bounded};

/// A test macro: the test's name makes a class's name and a string. And a
/// check that prints its argument.
const TEST: &str = "#define TEST_(suite, name) \\\n  \
    struct suite##_##name##_Test { static const char *n() { return #name; } void body(); }; \\\n  \
    void suite##_##name##_Test::body()\n\
    #define EXPECT(c) check((c), #c)\n\
    extern \"C\" int puts(const char *);\n\
    void check(bool, const char *s) { puts(s); }\n";

const DIGIT: &str = "namespace old { inline bool isDigit(char c) { return c >= '0' && c <= '9'; } }\n\
    namespace dst { inline bool isDigit(unsigned u) { return u < 10; } }\n";

/// Runs the test, prints its name, and returns 3.
const MAIN: &str = "int main() { CharInfo_isDigit_Test t; t.body(); puts(t.n()); return 3; }\n";

const TO: (&str, &str) = ("old::isDigit", "isDigitChar");
const FREE: &[&str] = &["--kind", "function", "--free-in", "dst"];

const PASTED: &str = "a macro pastes the name to another token";
const INTO: &str = "a macro pastes the name into the old or the new name";
const ASM: &str = "an asm label or the text of an asm names it";

fn end_of(name: &str, std: &str, text: &str, rename: (&str, &str), more: &[&str]) -> End {
    let files = [("src/a.cpp", text)];
    Run { name, std, files: &files, rename, more, ..Run::default() }.end()
}

/// `text` renamed in a reader with undecided keys, at C++23.
fn undecided(name: &str, text: &str, rename: (&str, &str)) -> End {
    end_of(name, "gnu++23", &format!("{COMPARE}{text}"), rename, &[])
}

impl End {
    /// How many names were left out as only stringized and only pasted.
    fn inert(&self) -> [u64; 2] {
        ["stringized", "pasted"].map(|w| self.row().get(w).unwrap().as_u64().unwrap())
    }

    /// The rule refuses the reader for this alone, and nothing is written.
    #[track_caller]
    fn refused_by_records(&self, why: &str, name: &str) {
        self.unreleased();
        assert!(self.keys() > 0, "{:?}", self.out);
        assert_eq!(self.condition("records"), ["fails", why, name], "{:?}", self.out);
    }

    /// Whether the report lists a place that is a macro's operand and stays.
    fn leaves_an_operand(&self) -> bool {
        self.out.stdout.lines().any(|l| l.ends_with(": made_operand, left"))
    }
}

/// Builds and runs the tree: its exit status and what it prints.
#[track_caller]
fn built(t: &Tree, std: &str) -> (Option<i32>, String) {
    let out = Run { name: "built", std, ..Run::default() }.links(t);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let out = run_bounded(proc::built(&t.path("m")));
    (out.code(), out.stdout)
}

#[track_caller]
fn built_before(name: &str, std: &str, text: &str) -> (Option<i32>, String) {
    let t = Tree::new(&format!("wp970-{name}-before"));
    t.write("src/a.cpp", text);
    built(&t, std)
}

// Test 1.

/// The test's name stays; the call that the check prints is renamed, and its
/// text with it. The class is still the one that `main` names.
#[test]
fn wp970_a_test_with_the_name_of_the_function() {
    let text = format!(
        "{COMPARE}{TEST}{DIGIT}using namespace old;\n\
         TEST_(CharInfo, isDigit) {{ EXPECT(isDigit('0')); }}\n{MAIN}"
    );
    let end = end_of("test", "gnu++23", &text, TO, FREE);
    end.released();
    end.written();
    let image = text
        .replace("bool isDigit(char", "bool isDigitChar(char")
        .replace("EXPECT(isDigit(", "EXPECT(isDigitChar(");
    assert_eq!(end.t.read("src/a.cpp"), image);
    assert!(end.leaves_an_operand(), "{:?}", end.out);
    // The test's name is both; the call is delivered and stringized.
    assert_eq!(end.inert(), [2, 1], "{:?}", end.out);
    let line = "\n  only in a made token: stringized 2, pasted 1\n";
    assert!(end.out.stdout.contains(line), "{:?}", end.out);
    let before = built_before("test", "gnu++23", &text);
    assert_eq!(before, (Some(3), "isDigit('0')\nisDigit\n".to_owned()));
    assert_eq!(built(&end.t, "gnu++23"), (Some(3), "isDigitChar('0')\nisDigit\n".to_owned()));
}

/// At C++17 no key of this reader is undecided, so the digests decide it
/// without the rule.
#[test]
fn wp970_a_test_with_the_name_of_the_function_at_cxx17() {
    let text = format!(
        "{TEST}{DIGIT}using namespace old;\n\
         TEST_(CharInfo, isDigit) {{ EXPECT(isDigit('0')); }}\n{MAIN}"
    );
    let end = end_of("test-17", "c++17", &text, TO, FREE);
    end.written();
    assert!(end.leaves_an_operand(), "{:?}", end.out);
    assert_eq!(built(&end.t, "c++17"), (Some(3), "isDigitChar('0')\nisDigit\n".to_owned()));
}

/// Not of this rule: the rename edits the last component of `old::isDigit`, and
/// verify accepts the changed string of an argument only for an edit of the
/// whole written name.
#[test]
fn limit_wp970_a_qualified_name_in_a_printed_argument() {
    for (std, more) in [("c++17", ""), ("gnu++23", COMPARE)] {
        let text = format!(
            "{more}{TEST}{DIGIT}TEST_(CharInfo, isDigit) {{ EXPECT(old::isDigit('0')); }}\n{MAIN}"
        );
        let end = end_of(&format!("qualified-{std}"), std, &text, TO, FREE);
        end.unreleased();
        assert!(end.out.has_line("finding changed"), "{std}: {:?}", end.out);
        assert_eq!(end.condition("records")[0], "holds", "{std}: {:?}", end.out);
        assert_eq!(end.keys(), 0, "{std}: {:?}", end.out);
    }
}

// Test 2.

/// `##` with nothing makes no token: the name is copied and delivered, so the
/// rename writes it.
#[test]
fn wp970_a_paste_with_nothing_is_written() {
    let text = format!(
        "{COMPARE}{DIGIT}#define CAT(a, b) a##b\nusing namespace old;\n\
         int main() {{ return CAT(isDigit, )('0') ? 3 : 4; }}\n"
    );
    let end = end_of("nothing", "gnu++23", &text, TO, &[]);
    end.released();
    end.written();
    assert!(end.t.read("src/a.cpp").contains("CAT(isDigitChar, )"), "{:?}", end.out);
    assert_eq!(end.inert(), [0, 0], "{:?}", end.out);
    assert_eq!(built(&end.t, "gnu++23").0, Some(3));
}

/// The old name made of pieces: the edit is refused before any verify.
#[test]
fn wp970_a_call_whose_name_a_paste_makes_is_refused() {
    let head = format!("{COMPARE}{DIGIT}#define C2(a, b) a##b\n#define C1(a, b) C2(a, b)\n");
    for (name, call) in [("pieces", "C2(is, Digit)"), ("twice", "C1(C2(is, Dig), it)")] {
        let text =
            format!("{head}using namespace old;\nint main() {{ return {call}('0') ? 3 : 4; }}\n");
        let end = end_of(name, "gnu++23", &text, TO, &[]);
        end.unreleased();
        assert!(end.out.has_line("state refused"), "{name}: {:?}", end.out);
        assert!(end.out.has_line("refused site_refused 1"), "{name}: {:?}", end.out);
    }
}

/// The argument is the call and a piece of another name: the image names a
/// function that is not there.
#[test]
fn wp970_an_edited_argument_that_is_also_pasted_is_refused() {
    let text = format!(
        "{DIGIT}#define CALL(f) f('0') + reg_##f()\nusing namespace old;\n\
         int reg_isDigit() {{ return 2; }}\nint main() {{ return CALL(isDigit); }}\n"
    );
    let end = undecided("call", &text, TO);
    end.unreleased();
    assert!(end.out.stderr.contains("reg_isDigitChar"), "{:?}", end.out);
    let note = "the argument `isDigit` is also pasted by the macro `CALL`: the made token \
                `reg_isDigit` becomes `reg_isDigitChar`";
    assert!(end.out.stdout.contains(note), "{:?}", end.out);
    // With a function of that name the image parses, and the rule refuses.
    let text = text.replace("int main", "int reg_isDigitChar() { return 9; }\nint main");
    let end = undecided("call-other", &text, TO);
    end.unreleased();
    assert!(end.out.stdout.contains(note), "{:?}", end.out);
    assert_eq!(end.condition("records"), ["fails", PASTED, "isDigitChar"], "{:?}", end.out);
}

/// A paste, or a paste of a paste, that ends in the new name: a name that the
/// parser receives and the rename did not write.
#[test]
fn wp970_a_paste_that_ends_in_the_new_name_is_refused() {
    let head = "namespace old { struct S {}; inline int f(S) { return 3; } }\n\
                #define C2(a, b) a##b\n#define C1(a, b) C2(a, b)\n";
    for (name, made, to) in [("new", "C2(f, 2)", "f2"), ("new-twice", "C1(C2(f, _), 2)", "f_2")] {
        let text = format!(
            "{head}namespace m {{ inline int {made}(int) {{ return 0; }} }}\n\
             int main() {{ return f(old::S{{}}) + m::{to}(1); }}\n"
        );
        let end = undecided(name, &text, ("old::f", to));
        end.refused_by_records(INTO, "f");
        assert_eq!(end.condition("n1")[0], "fails", "{:?}", end.out);
    }
}

/// The new name is a piece already: of a third name it is inert, and with a
/// piece that makes the old name it is not.
#[test]
fn wp970_the_new_name_as_a_piece() {
    let head = "namespace old { struct S {}; inline int f2(S) { return 3; } }\n\
                #define C2(a, b) a##b\n";
    let main = "int main() { return f2(old::S{}); }\n";
    let text = format!("{head}int C2(f, _x) = 1;\n{main}");
    let end = undecided("piece", &text, ("old::f2", "f"));
    end.released();
    assert_eq!(end.inert(), [0, 1], "{:?}", end.out);
    assert_eq!(built(&end.t, "gnu++23").0, Some(3));
    let text = format!("{head}namespace m {{ int C2(f, 2) = 1; }}\n{main}");
    undecided("piece-old", &text, ("old::f2", "f")).refused_by_records(INTO, "f");
}

/// The operand of a `_Pragma` made of the name is a directive's word.
#[test]
fn wp970_a_string_that_a_pragma_reads_is_refused() {
    let text = format!(
        "{DIGIT}#define DO(x) _Pragma(#x)\nDO(weak isDigit)\n\
         int main() {{ return old::isDigit('0') ? 3 : 4; }}\n"
    );
    undecided("pragma", &text, TO).refused_by_records("a directive names it", "isDigit");
}

// Test 3.

const COUNTER: (&str, &str) = ("counter", "counter2");

/// A string that is a symbol's name is a use of the name, whoever made it.
#[test]
fn wp970_a_string_made_for_a_symbols_name_is_refused() {
    let label = "extern int n##_other __asm__(#n);";
    let set = "__asm__(\".globl counter_other\\n.set counter_other, \" #n);\n\
               extern int counter_other;";
    for (name, of, why) in [
        ("alias", "extern int n##_other __attribute__((alias(#n)));", None),
        ("label", label, Some(ASM)),
        ("file", &set.replace('\n', " "), Some(ASM)),
    ] {
        let text = format!(
            "int counter = 3;\n#define OTHER(n) {of}\nOTHER(counter)\n\
             int main() {{ return counter_other; }}\n"
        );
        let end = undecided(name, &text, COUNTER);
        match why {
            Some(why) => end.refused_by_records(why, "counter"),
            None => end.refused_by_records("an alias attribute names a symbol", ""),
        }
        assert_eq!(built_before(name, "gnu++23", &format!("{COMPARE}{text}")).0, Some(3));
    }
    // An operand of a statement, and a mangled name of pieces.
    let load = "int counter = 3;\n\
        #define LOAD(r, n) __asm__(\"movl \" #n \"(%%rip), %0\" : \"=r\"(r))\n\
        int main() { int r; LOAD(r, counter); return r; }\n";
    undecided("statement", load, COUNTER).refused_by_records(ASM, "counter");
    let mangled = format!(
        "{DIGIT}#define LABEL(n) extern int n##_l(char) __asm__(\"_ZN3old7\" #n \"Ec\");\n\
         LABEL(isDigit)\nint main() {{ return old::isDigit('0') ? 3 : 4; }}\n"
    );
    undecided("mangled", &mangled, TO).refused_by_records(ASM, "isDigit");
}

/// The string's way to the label is not recorded, so a label that the source
/// writes itself refuses too, in a reader with an operand of the name.
#[test]
fn wp970_a_written_label_beside_an_operand_of_the_name() {
    let text = format!(
        "{TEST}int counter = 3;\nextern int other __asm__(\"counter\");\n\
         TEST_(S, counter) {{ EXPECT(true); }}\n\
         int main() {{ S_counter_Test t; t.body(); return other; }}\n"
    );
    undecided("beside", &text, COUNTER).refused_by_records(ASM, "counter");
}

/// The section's name is no symbol: it is the same in the image.
#[test]
fn wp970_a_string_that_names_a_section() {
    let text = format!(
        "{DIGIT}#define IN(n) __attribute__((section(#n))) int n##_v = 3;\nIN(isDigit)\n\
         int main() {{ return old::isDigit('0') ? isDigit_v : 4; }}\n"
    );
    let end = undecided("section", &text, TO);
    end.released();
    assert_eq!(end.inert(), [1, 1], "{:?}", end.out);
    assert_eq!(built(&end.t, "gnu++23").0, Some(3));
}

// Test 4.

/// Two readers have the header's string; one of them also pastes the header's
/// word into the new name. Only that one is refused.
#[test]
fn wp970_only_the_reader_that_makes_the_name_is_refused() {
    let header = format!(
        "#pragma once\n{COMPARE}namespace old {{ struct S {{}}; inline int f(S) {{ return 3; }} }}\n\
         #define S(n) #n\n#define C2(a, b) a##b\ninline const char *name() {{ return S(f); }}\n\
         #ifdef MAKE\nnamespace m {{ inline int C2(f, 2) = 1; }}\n#endif\n"
    );
    let t = Tree::new("wp970-two");
    t.write("src/h.h", &header);
    t.write("src/a.cpp", "#include \"h.h\"\nint main() { return f(old::S{}); }\n");
    t.write("src/b.cpp", "#define MAKE\n#include \"h.h\"\nint g() { return f(old::S{}); }\n");
    t.db(&["src/a.cpp", "src/b.cpp"]);
    t.write("cdb.json", &t.read("cdb.json").replace("c++17", "gnu++23"));
    let plan = t.plan("store");
    let mut args = vec!["rename", "--plan", &plan, "--from", "old::f", "--to", "f2"];
    args.extend(["--owned", "src", "--store", "store", "--report", "report.json", "--write"]);
    let before = t.snapshot();
    let out = t.slip(&args);
    assert_eq!(out.code(), Some(1), "{out:?}");
    let report = super::wp957::report(&t);
    let rows = report.get("fresh_name").unwrap().as_array().unwrap();
    let why = |main: &str| {
        let of = |r: &&Value| r.get("main").and_then(Value::as_str).unwrap().ends_with(main);
        let c = rows.iter().find(of).and_then(|r| r.get("records")).unwrap();
        ["state", "why"].map(|w| c.get(w).and_then(Value::as_str).unwrap_or_default())
    };
    assert_eq!(rows.len(), 2, "{out:?}");
    assert_eq!(why("a.cpp"), ["holds", ""], "{out:?}");
    assert_eq!(why("b.cpp"), ["fails", INTO], "{out:?}");
    assert!(out.has_line("decided by records: 1, of which fresh_name: 1 readers"), "{out:?}");
    std::fs::remove_file(t.path("report.json")).unwrap();
    assert_eq!(t.snapshot(), before, "{out:?}");
}
