//! A rename edits a macro argument that a macro also pastes, and says so: the
//! entry, the macro and the made token (`spec/edits.md` §2.2,
//! `spec/landed/edits/WP-1102.md`). Each test is a program of its own. Work
//! package WP-1102.

use super::{Out, Tree, oracle, proc, run_bounded};

const LIT: &[&str] = &["--from", "n::Lit", "--to", "Str", "--kind", "class"];
const SUMMARY: &str = "pasted arguments: 1 edited argument(s) are also pasted by a macro; the \
    `report note` at each names the macro and the made token";

struct End {
    t: Tree,
    out: Out,
    units: Vec<String>,
}

/// One run with `--write` over every `.cpp` of `files`; `flags` are of each
/// command.
fn run_with(name: &str, flags: &str, files: &[(&str, &str)], rename: &[&str]) -> End {
    let t = Tree::new(&format!("wp1102-{name}"));
    for (path, text) in files {
        t.write(path, text);
    }
    let units: Vec<&str> =
        files.iter().map(|f| f.0).filter(|p| matches!(*p, "src/a.cpp" | "src/b.cpp")).collect();
    t.db(&units);
    t.write("cdb.json", &t.read("cdb.json").replace("c++17", &format!("c++20{flags}")));
    let before = t.snapshot();
    let plan = t.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(plan.code(), Some(0), "{plan:?}");
    let (id, root) = (plan.id("plan"), t.path(""));
    let mut args = vec!["rename", "--plan", &id];
    args.extend(rename);
    args.extend(["--owned", "src", "--store", "store", "--write"]);
    args.extend(["--relative-to", root.to_str().unwrap()]);
    let out = t.slip(&args);
    let written = out.has_line("state verified");
    assert_eq!(out.code(), Some(i32::from(!written)), "{out:?}");
    assert_eq!(out.has_line("written "), written, "{out:?}");
    if !written {
        assert_eq!(t.snapshot(), before, "{out:?}");
    }
    End { units: units.into_iter().map(str::to_owned).collect(), t, out }
}

fn run(name: &str, files: &[(&str, &str)], rename: &[&str]) -> End {
    run_with(name, "", files, rename)
}

/// A rename of the class `n::Lit` in one unit.
fn lit(name: &str, text: &str) -> End {
    run(name, &[("src/a.cpp", text)], LIT)
}

impl End {
    /// The notes, each without its `report note: `, and the summary.
    fn told(&self) -> Vec<&str> {
        let lines = self.out.stdout.lines();
        lines
            .filter(|l| l.starts_with("report ") || l.starts_with("pasted "))
            .map(|l| l.strip_prefix("report note: ").unwrap_or(l))
            .collect()
    }

    /// The edit set stands and the image is not verified: `not_parsed` of the
    /// readers do not parse, `verified` are.
    #[track_caller]
    fn not_verified(&self, verified: usize, not_parsed: usize) {
        assert!(self.out.has_line("state accepted"), "{:?}", self.out);
        assert!(self.out.has_line("state not_verified"), "{:?}", self.out);
        let verify = format!(
            "verify: verified {verified}, unchanged 0, mismatch 0, not_parsed {not_parsed},"
        );
        assert!(self.out.has_line(&verify), "{:?}", self.out);
    }

    /// The image is verified and written, and `src/a.cpp` holds `text`; what
    /// is written is built and run, and exits with `value`.
    #[track_caller]
    fn written(&self, text: &str, value: i32) {
        assert!(self.out.has_line("written 1 file(s)"), "{:?}", self.out);
        assert!(self.t.read("src/a.cpp").contains(text), "{:?}", self.out);
        let mut c = oracle::oracle().link();
        c.env("TMPDIR", self.t.path("")).current_dir(self.t.path(""));
        c.args(["-std=c++20", "-w", "-o", "m"]).args(&self.units);
        let out = run_bounded(c);
        assert_eq!(out.code(), Some(0), "{out:?}");
        assert_eq!(run_bounded(proc::built(&self.t.path("m"))).code(), Some(value));
    }
}

// (a), (b), (f), (g): the image fails, and the notes lead to the entry.

#[test]
fn wp1102_a_note_names_the_entry_the_macro_and_the_made_token() {
    let end = lit(
        "entry",
        "namespace n { struct Lit { }; }\n\
         #define NODE(C) n::C *mk##C();\n\
         NODE(Lit)\n\
         int main() { return mkLit() == nullptr; }\n",
    );
    end.not_verified(0, 1);
    assert!(end.out.stderr.contains("undeclared identifier 'mkLit'"), "{:?}", end.out);
    assert_eq!(
        end.told(),
        [
            "src/a.cpp:2:9: the macro `NODE` pastes `mk` and `Lit` into `mkLit` \
             (1 observer(s), first src/a.cpp)",
            "src/a.cpp:3:6: the argument `Lit` is also pasted by the macro `NODE`: the made token \
             `mkLit` becomes `mkStr` (1 observer(s), first src/a.cpp)",
            SUMMARY,
        ]
    );
}

#[test]
fn wp1102_an_entry_of_a_header_is_told_of_once_for_all_its_readers() {
    let header = "namespace n { struct Lit { }; }\n\
        #define NODE(C) n::C *first(); n::C *second(); n::C *mk##C();\n\
        NODE(Lit)\n";
    let end = run(
        "header",
        &[
            ("src/h.h", header),
            ("src/a.cpp", "#include \"h.h\"\nint main() { return mkLit() == nullptr; }\n"),
            ("src/b.cpp", "#include \"h.h\"\nbool other() { return mkLit() == nullptr; }\n"),
        ],
        LIT,
    );
    end.not_verified(0, 2);
    // Which of the two readers is the first follows their ids.
    let told: Vec<String> =
        end.told().iter().map(|l| l.replace("first src/b.cpp", "first src/a.cpp")).collect();
    assert_eq!(
        told,
        [
            "src/h.h:2:9: the macro `NODE` pastes `mk` and `Lit` into `mkLit` \
             (2 observer(s), first src/a.cpp)",
            "src/h.h:3:6: the argument `Lit` is also pasted by the macro `NODE`: the made token \
             `mkLit` becomes `mkStr` (2 observer(s), first src/a.cpp)",
            SUMMARY,
        ]
    );
}

/// Two definitions of one macro: only the reader that pastes says so, and the
/// other one is verified.
#[test]
fn wp1102_only_the_reader_whose_macro_pastes_says_so() {
    let header = "namespace n { struct Lit { }; }\n\
        #ifdef PASTE\n\
        #define NODE(C) n::C *mk##C();\n\
        #else\n\
        #define NODE(C) n::C *other();\n\
        #endif\n\
        NODE(Lit)\n";
    let pastes = "#define PASTE\n#include \"h.h\"\nint main() { return mkLit() == nullptr; }\n";
    let end = run(
        "two-definitions",
        &[
            ("src/h.h", header),
            ("src/a.cpp", pastes),
            ("src/b.cpp", "#include \"h.h\"\nbool g() { return other() == nullptr; }\n"),
        ],
        LIT,
    );
    end.not_verified(1, 1);
    assert_eq!(
        end.told(),
        [
            "src/h.h:3:9: the macro `NODE` pastes `mk` and `Lit` into `mkLit` \
             (1 observer(s), first src/a.cpp)",
            "src/h.h:7:6: the argument `Lit` is also pasted by the macro `NODE`: the made token \
             `mkLit` becomes `mkStr` (1 observer(s), first src/a.cpp)",
            SUMMARY,
        ]
    );
}

const BATCH: &[&str] = &["--renames", "renames.txt"];
const TWO: &str = "rename n::Lit Str class\nrename n::Ref Link class\n";

#[test]
fn wp1102_a_batch_says_which_entry_is_pasted() {
    let text = "namespace n { struct Lit { }; struct Ref { }; }\n\
        #define NODE(C) n::C *mk##C();\n\
        NODE(Lit)\n\
        n::Ref *r;\n\
        int main() { return mkLit() == nullptr; }\n";
    let end = run("batch", &[("src/a.cpp", text), ("renames.txt", TWO)], BATCH);
    end.not_verified(0, 1);
    assert_eq!(
        end.told(),
        [
            "src/a.cpp:2:9: the macro `NODE` pastes `mk` and `Lit` into `mkLit` \
             (1 observer(s), first src/a.cpp)",
            "src/a.cpp:3:6: the argument `Lit` is also pasted by the macro `NODE`: the made token \
             `mkLit` becomes `mkStr` (1 observer(s), first src/a.cpp)",
            SUMMARY,
        ]
    );
    let of_lines = |l: &&str| l.starts_with("rename ") || l.starts_with("refused reader ");
    assert_eq!(
        end.out.stdout.lines().filter(of_lines).collect::<Vec<_>>(),
        [
            "refused reader src/a.cpp: not_parsed; lines 1, 2",
            "rename 1 n::Lit -> Str: accepted in 0 readers, refused in 1: not_parsed",
            "rename 2 n::Ref -> Link: accepted in 0 readers, refused in 1: not_parsed",
        ]
    );
}

/// The usual form of a list: each of its inclusions defines the macro anew.
/// The one that pastes names the class nowhere else.
#[test]
fn wp1102_a_list_included_twice_is_told_of_by_each_inclusion_that_pastes() {
    let text = "namespace n { struct Lit { }; }\n\
        #define NODE(C) n::C *plain;\n\
        #include \"list.def\"\n\
        #undef NODE\n\
        #define NODE(C) int mk##C();\n\
        #include \"list.def\"\n\
        int main() { return mkLit(); }\n";
    let end = run("list", &[("src/a.cpp", text), ("src/list.def", "NODE(Lit)\n")], LIT);
    end.not_verified(0, 1);
    assert_eq!(
        end.told(),
        [
            "src/a.cpp:5:9: the macro `NODE` pastes `mk` and `Lit` into `mkLit` \
             (1 observer(s), first src/a.cpp)",
            "src/list.def:1:6: the argument `Lit` is also pasted by the macro `NODE`: the made \
             token `mkLit` becomes `mkStr` (1 observer(s), first src/a.cpp)",
            SUMMARY,
        ]
    );
}

/// A reader that only pastes the entry names no subject, so it claims nothing
/// and says nothing, although the edit another reader asks for breaks it.
#[test]
fn limit_wp1102_a_reader_that_only_pastes_the_entry_says_nothing() {
    let header = "namespace n { struct Lit { }; }\n\
        #ifdef PASTE\n\
        #define NODE(C) int mk##C();\n\
        #else\n\
        #define NODE(C) n::C *other();\n\
        #endif\n\
        NODE(Lit)\n";
    let end = run(
        "only-pastes",
        &[
            ("src/h.h", header),
            ("src/a.cpp", "#define PASTE\n#include \"h.h\"\nint main() { return mkLit(); }\n"),
            ("src/b.cpp", "#include \"h.h\"\nbool g() { return other() == nullptr; }\n"),
        ],
        LIT,
    );
    end.not_verified(1, 1);
    assert_eq!(end.told(), [""; 0]);
}

// The made token takes part in more: a second paste, a macro's name.

#[test]
fn wp1102_a_paste_of_a_paste_is_told_of_by_the_last_token() {
    let end = lit(
        "nested",
        "namespace n { struct Lit { }; }\n\
         #define CAT(a, b) a##b\n\
         #define XCAT(a, b) CAT(a, b)\n\
         #define NODE(C) n::C *v; int XCAT(mk##C, _z)();\n\
         NODE(Lit)\n\
         int main() { return mkLit_z(); }\n",
    );
    end.not_verified(0, 1);
    assert_eq!(
        end.told(),
        [
            "src/a.cpp:2:9: the macro `CAT` pastes `mkLit` and `_z` into `mkLit_z` \
             (1 observer(s), first src/a.cpp)",
            "src/a.cpp:5:6: the argument `Lit` is also pasted by the macro `CAT`: the made token \
             `mkLit_z` becomes `mkStr_z` (1 observer(s), first src/a.cpp)",
            SUMMARY,
        ]
    );
}

#[test]
fn wp1102_a_made_token_that_names_a_macro_is_told_of() {
    let end = lit(
        "macro-name",
        "namespace n { struct Lit { int v = 0; }; }\n\
         #define VAL_Lit 3\n\
         #define NODE(C) n::C x; int y = VAL_##C;\n\
         NODE(Lit)\n\
         int main() { return y + x.v; }\n",
    );
    end.not_verified(0, 1);
    assert_eq!(
        end.told()[1],
        "src/a.cpp:4:6: the argument `Lit` is also pasted by the macro `NODE`: the made token \
         `VAL_Lit` becomes `VAL_Str` (1 observer(s), first src/a.cpp)"
    );
}

// Renames that are verified although a made name changes: they stay so.

#[test]
fn wp1102_a_pasted_local_variable_is_verified_and_told_of() {
    let end = lit(
        "local",
        "namespace n { struct Lit { int v = 3; }; }\n\
         #define WITH(C) { n::C x_##C; r += x_##C.v; }\n\
         int f() { int r = 0; WITH(Lit) return r; }\n\
         int main() { return f(); }\n",
    );
    end.written("WITH(Str)", 3);
    assert_eq!(
        end.told(),
        [
            "src/a.cpp:2:9: the macro `WITH` pastes `x_` and `Lit` into `x_Lit` \
             (1 observer(s), first src/a.cpp)",
            "src/a.cpp:3:27: the argument `Lit` is also pasted by the macro `WITH`: the made \
             token `x_Lit` becomes `x_Str` (1 observer(s), first src/a.cpp)",
        ]
    );
}

#[test]
fn wp1102_a_pasted_parameter_is_verified_and_told_of() {
    let end = lit(
        "parameter",
        "namespace n { struct Lit { int v = 3; }; }\n\
         #define WITH(C) int f(n::C p_##C) { return p_##C.v; }\n\
         WITH(Lit)\n\
         int main() { return f({}); }\n",
    );
    end.written("WITH(Str)", 3);
    assert_eq!(
        end.told()[1..],
        ["src/a.cpp:3:6: the argument `Lit` is also pasted by the macro `WITH`: the made token \
          `p_Lit` becomes `p_Str` (1 observer(s), first src/a.cpp)"]
    );
}

#[test]
fn wp1102_a_pasted_label_is_verified_and_told_of() {
    let end = lit(
        "label",
        "namespace n { struct Lit { int v = 3; }; }\n\
         #define WITH(C) int f() { n::C a; goto l_##C; l_##C: return a.v; }\n\
         WITH(Lit)\n\
         int main() { return f(); }\n",
    );
    end.written("WITH(Str)", 3);
    assert_eq!(
        end.told()[1..],
        ["src/a.cpp:3:6: the argument `Lit` is also pasted by the macro `WITH`: the made token \
          `l_Lit` becomes `l_Str` (1 observer(s), first src/a.cpp)"]
    );
}

/// Nobody gets the made token: there is nothing to tell.
#[test]
fn wp1102_a_made_token_that_a_macro_drops_is_not_told_of() {
    let end = lit(
        "dropped",
        "namespace n { struct Lit { int v = 3; }; }\n\
         #define DROP(x)\n\
         #define WITH(C) n::C g; DROP(reg_##C)\n\
         WITH(Lit)\n\
         int main() { return g.v; }\n",
    );
    end.written("WITH(Str)", 3);
    assert_eq!(end.told(), [""; 0]);
}

/// Both operands are edited: what the token becomes has both edits.
#[test]
fn wp1102_two_edited_arguments_of_one_paste() {
    let end = lit(
        "two-arguments",
        "namespace n { struct Lit { int v = 3; }; }\n\
         #define TWO(A, B) int f() { n::A a; n::B b; int A##B = 1; return A##B + a.v + b.v; }\n\
         TWO(Lit, Lit)\n\
         int main() { return f(); }\n",
    );
    end.written("TWO(Str, Str)", 7);
    let becomes = |column| {
        format!(
            "src/a.cpp:3:{column}: the argument `Lit` is also pasted by the macro `TWO`: the made \
             token `LitLit` becomes `StrStr` (1 observer(s), first src/a.cpp)"
        )
    };
    assert_eq!(end.told()[1..], [becomes(5), becomes(10)]);
}

/// Each rename of a batch says what its own edit makes of the token.
#[test]
fn limit_wp1102_two_renames_of_one_paste_each_tell_their_own_edit() {
    let text = "namespace n { struct Lit { int v = 1; }; struct Ref { int v = 2; }; }\n\
        #define TWO(A, B) int f() { n::A a; n::B b; int A##B = 1; return A##B + a.v + b.v; }\n\
        TWO(Lit, Ref)\n\
        int main() { return f(); }\n";
    let end = run("batch-one-paste", &[("src/a.cpp", text), ("renames.txt", TWO)], BATCH);
    end.written("TWO(Str, Link)", 4);
    assert_eq!(
        end.told()[1..],
        [
            "src/a.cpp:3:5: the argument `Lit` is also pasted by the macro `TWO`: the made token \
             `LitRef` becomes `StrRef` (1 observer(s), first src/a.cpp)",
            "src/a.cpp:3:10: the argument `Ref` is also pasted by the macro `TWO`: the made token \
             `LitRef` becomes `LitLink` (1 observer(s), first src/a.cpp)",
        ]
    );
}

// (c): the name itself is made by a paste.

#[test]
fn wp1102_a_refused_pasted_name_names_the_macro_and_the_argument() {
    let end = run(
        "made-name",
        &[(
            "src/a.cpp",
            "namespace n { struct PointerType { }; }\n\
             #define T(C) n::C##Type *p##C;\n\
             T(Pointer)\n\
             int main() { return pPointer != nullptr; }\n",
        )],
        &["--from", "n::PointerType", "--to", "PtrType", "--kind", "class"],
    );
    assert!(end.out.has_line("state refused"), "{:?}", end.out);
    assert!(!end.out.has_line("verify:"), "{:?}", end.out);
    assert!(
        end.out.has_line(
            "refusal site_refused pasted: src/a.cpp:3:1: n::PointerType in macro T \
             (1 observer(s), first src/a.cpp)"
        ),
        "{:?}",
        end.out
    );
    assert_eq!(
        end.told(),
        [
            "src/a.cpp:2:9: the macro `T` pastes `Pointer` and `Type` into `PointerType` \
             (1 observer(s), first src/a.cpp)",
            "src/a.cpp:3:3: the argument `Pointer` is pasted into `PointerType` by the macro `T` \
             (1 observer(s), first src/a.cpp)",
        ]
    );
}

/// The made name went through another macro's argument, and its pieces are
/// arguments of an invocation in an argument.
#[test]
fn wp1102_a_pasted_name_is_followed_through_the_macros_that_pass_it_on() {
    let end = lit(
        "passed-on",
        "namespace n { struct Lit { }; }\n\
         #define CAT(a, b) a##b\n\
         #define ID(x) x\n\
         n::ID(CAT(L, it)) *p;\n\
         int main() { return p != nullptr; }\n",
    );
    assert!(end.out.has_line("refusal site_refused pasted: src/a.cpp:4:4:"), "{:?}", end.out);
    assert_eq!(
        end.told(),
        [
            "src/a.cpp:2:9: the macro `CAT` pastes `L` and `it` into `Lit` \
             (1 observer(s), first src/a.cpp)",
            "src/a.cpp:4:11: the argument `L` is pasted into `Lit` by the macro `CAT` \
             (1 observer(s), first src/a.cpp)",
            "src/a.cpp:4:14: the argument `it` is pasted into `Lit` by the macro `CAT` \
             (1 observer(s), first src/a.cpp)",
        ]
    );
}

/// A definition on the command line has no place in a file.
#[test]
fn wp1102_a_macro_of_the_command_line_is_named_without_a_place() {
    let text = "namespace n { struct Lit { }; }\nn::CAT(Li, t) *p;\n\
        int main() { return p != nullptr; }\n";
    let end = run_with("command-line", " -DCAT(a,b)=a##b", &[("src/a.cpp", text)], LIT);
    assert!(end.out.has_line("refusal site_refused pasted: src/a.cpp:2:4:"), "{:?}", end.out);
    assert_eq!(
        end.told()[0],
        "the macro `CAT`, which no file defines, pastes `Li` and `t` into `Lit` \
         (1 observer(s), first src/a.cpp)"
    );
    assert_eq!(end.told().len(), 3, "{:?}", end.out);
}

// (d), (e): no copy is pasted.

/// Only `#` reads the other copy: the edit stands, the string changes, and no
/// note speaks of a paste.
#[test]
fn wp1102_an_argument_that_is_only_stringized_is_not_told_of() {
    let end = run(
        "stringized",
        &[("src/a.cpp", "#define SS(x) int x = 0; const char *s = #x;\nSS(foo)\nint main() { }\n")],
        &["--from", "foo", "--to", "bar"],
    );
    assert!(end.out.has_line("state accepted"), "{:?}", end.out);
    assert!(end.out.has_line("edit 1 in 1 file(s)"), "{:?}", end.out);
    assert!(end.out.has_line("state not_verified"), "{:?}", end.out);
    assert!(end.out.has_line("finding changed s:"), "{:?}", end.out);
    assert_eq!(end.told(), [""; 0]);
}

/// A paste with nothing makes no token: the front end records the argument as
/// delivered.
#[test]
fn wp1102_an_argument_pasted_with_nothing_is_written_and_not_told_of() {
    let end = run(
        "nothing",
        &[(
            "src/a.cpp",
            "#define CAT(a, b) a##b\nint foo() { return 3; }\n\
             int main() { return CAT(foo, )() + CAT(, foo)(); }\n",
        )],
        &["--from", "foo", "--to", "bar"],
    );
    end.written("CAT(bar, )() + CAT(, bar)()", 6);
    assert_eq!(end.told(), [""; 0]);
}
