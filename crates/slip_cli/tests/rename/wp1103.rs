//! WP-1103, `spec/landed/edits/WP-1103.md`: a reference written in a macro's
//! own body is renamed there when every expansion, in every reader, means the
//! renamed entity.
//!
//! In every program `@` marks a place where the renamed entity `T` is named:
//! the tree is the text with `T` there, and what a rename must write is the
//! text with `U`. A plain `T` or `U` names something else, or stays. Every
//! text is compiled, linked and run by the reference compiler, and every
//! program exits with 0, so a wrong mark is seen too.
use std::path::Path;

use slip_model::edits::{Claim, Stance, tiers};
use slip_model::{Digest, Phase, Plan, Shard};

use super::{Out, Tree, last_state, oracle, proc, run_bounded};

type File<'a> = (&'a str, &'a str);

const STD: &str = "-std=c++17";
const CLASS: &[&str] = &["--kind", "class"];
const FUNCTION: &[&str] = &["--kind", "function"];

/// One program and its rename of `n::T` to `n::U`.
struct Case<'a> {
    name: &'a str,
    files: Vec<File<'a>>,
    /// More words of each compile command.
    flags: &'a str,
    kind: &'a [&'a str],
}

impl<'a> Case<'a> {
    fn new(name: &'a str, files: &[File<'a>]) -> Case<'a> {
        Case { name, files: files.to_vec(), flags: "", kind: CLASS }
    }

    /// The files that are compiled: all but the headers.
    fn units(&self) -> Vec<&'a str> {
        let source = |p: &&str| Path::new(p).extension().is_some_and(|e| e != "h");
        self.files.iter().map(|f| f.0).filter(source).collect()
    }

    fn tree(&self) -> Tree {
        let t = Tree::new(&format!("wp1103-{}", self.name));
        for (path, text) in &self.files {
            t.write(path, &text.replace('@', "T"));
        }
        let dir = t.root.to_str().unwrap().to_owned();
        let row = |u: &&str| {
            format!(
                "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \
                 \"clang++ {STD} -I. {} -c {u}\"}}",
                self.flags
            )
        };
        let rows: Vec<String> = self.units().iter().map(row).collect();
        t.write("cdb.json", &format!("[\n{}\n]\n", rows.join(",\n")));
        t
    }

    /// Compiles, links and runs what the tree holds: it must exit with 0.
    fn builds(&self, t: &Tree) {
        let mut c = oracle::oracle().link();
        c.env("TMPDIR", t.path("")).current_dir(t.path(""));
        c.args([STD, "-I.", "-w", "-o", "m"]).args(self.flags.split_whitespace());
        c.args(self.units());
        let out = run_bounded(c);
        assert_eq!(out.code(), Some(0), "{}: {out:?}", self.name);
        let ran = run_bounded(proc::built(&t.path("m")));
        assert_eq!(ran.code(), Some(0), "{}: {ran:?}", self.name);
    }

    /// `slip rename --write` over the files of `src`, and the claims of every
    /// reader.
    fn rename(&self, t: &Tree) -> (Out, Vec<Claim>) {
        let plan = t.plan("store");
        let mut args = vec!["rename", "--plan", &plan, "--from", "n::T", "--to", "U"];
        args.extend(["--owned", "src", "--store", "store", "--write"]);
        args.extend(self.kind);
        (t.slip(&args), claims(t, &plan))
    }

    /// The rename ends in `state`, which writes exactly the marked places, and
    /// the result builds and runs.
    fn renamed(&self, state: &str) -> (Out, Vec<Claim>) {
        let t = self.tree();
        self.builds(&t);
        let (out, claims) = self.rename(&t);
        assert_eq!(last_state(&out), Some(state), "{}: {out:?}", self.name);
        assert_eq!(out.code(), Some(0), "{}: {out:?}", self.name);
        let readers = self.units().len();
        let every = out.value("verify:").unwrap();
        assert!(every.contains("mismatch 0, not_parsed 0, "), "{}: {out:?}", self.name);
        assert!(out.has_line(&format!("map: selected {readers}, ok {readers}, ")), "{out:?}");
        for (path, text) in &self.files {
            assert_eq!(t.read(path), text.replace('@', "U"), "{}: {path}", self.name);
        }
        self.builds(&t);
        (out, claims)
    }

    /// The rename ends with status 1 and each of `lines`, and writes nothing.
    fn not_written(&self, lines: &[&str]) -> (Out, Vec<Claim>) {
        let t = self.tree();
        self.builds(&t);
        let before = t.snapshot();
        let (out, claims) = self.rename(&t);
        for line in lines {
            assert!(out.has_line(line), "{}: no line `{line}`: {out:?}", self.name);
        }
        assert_eq!(out.code(), Some(1), "{}: {out:?}", self.name);
        assert!(!out.has_line("written "), "{}: {out:?}", self.name);
        assert_eq!(t.snapshot(), before, "{}", self.name);
        (out, claims)
    }
}

/// The claims in the map shards of round 1, in plan order.
fn claims(t: &Tree, plan: &str) -> Vec<Claim> {
    let id = Digest::from_hex(plan).unwrap();
    let bytes = std::fs::read(t.path("store").join("plans").join(format!("{id}.plan"))).unwrap();
    let store = t.store("store");
    let shard = |o: &Digest| store.read_shard(&id, Phase::Map, 1, o).unwrap();
    let observers = Plan::from_bytes(&bytes).unwrap().observers;
    let shards = observers.iter().filter_map(|o| shard(&o.id));
    shards.flat_map(|b| Shard::from_bytes(&b).unwrap().edits.unwrap().claims).collect()
}

/// The stance, the votes and the notes of each claim in a macro's body.
fn in_bodies(claims: &[Claim]) -> Vec<(Stance, u64, Vec<String>)> {
    let text = |n: &Vec<u8>| String::from_utf8(n.clone()).unwrap();
    let body = claims.iter().filter(|c| c.tiers == tiers::T2);
    body.map(|c| (c.stance, c.votes, c.notes.iter().map(text).collect())).collect()
}

const REFUSED: &str = "state refused";
const MACRO_BODY: &str = "refusal site_refused macro_body: ";

/// (a): one place in the `#define`, and two expansions in each of two readers.
#[test]
fn wp1103_a_qualifier_in_a_case_label() {
    let case = Case::new(
        "case-label",
        &[
            (
                "src/h.h",
                "#pragma once\nnamespace n { struct @ { enum K { A, B }; K k; }; }\n\
                 #define CASE(C) case n::@::C: return 1;\n",
            ),
            (
                "src/a.cpp",
                "#include \"h.h\"\nint g(n::@ t);\n\
                 int f(n::@ t) { switch (t.k) { CASE(A) CASE(B) } return 0; }\n\
                 int main() { return f({n::@::A}) + g({n::@::B}) - 2; }\n",
            ),
            (
                "src/b.cpp",
                "#include \"h.h\"\nint g(n::@ t) { switch (t.k) { CASE(A) CASE(B) } return 0; }\n",
            ),
        ],
    );
    let (out, claims) = case.renamed("verified");
    assert!(out.value("verify:").unwrap().starts_with("verified 2, "), "{out:?}");
    assert!(out.has_line("written 3 file(s)"), "{out:?}");
    let replaced = (Stance::Replace, 2, vec![]);
    assert_eq!(in_bodies(&claims), [replaced.clone(), replaced]);
    let site = claims.iter().find(|c| c.tiers == tiers::T2).unwrap().macro_site.as_ref();
    assert_eq!(site.unwrap().name, b"CASE");
}

/// (b): a name without its qualifier, in every form a body has it; a function
/// and a static member.
#[test]
fn wp1103_b_an_unqualified_name_in_a_body() {
    for (name, kind, text) in [
        (
            "qualifier",
            CLASS,
            "namespace n { struct @ { enum K { A, B }; };\n#define IS(C) (k == @::C)\n\
             int is(@::K k) { return IS(A) + 2 * IS(B); } }\n\
             int main() { return n::is(n::@::B) - 2; }\n",
        ),
        (
            "template-argument",
            CLASS,
            "namespace n { struct @ { int v; };\n#define AS(p) static_cast<@ *>(p)\n\
             int get(void *p) { return AS(p)->v + AS(p)->v; } }\n\
             int main() { n::@ t{0}; return n::get(&t); }\n",
        ),
        (
            "in-the-argument-of-another",
            CLASS,
            "namespace n { struct @ { int v = 0; };\n#define ID(x) x\n#define TWICE(x) x a; x b;\n\
             #define BOTH TWICE(ID(@))\nint get() { BOTH return a.v + b.v; } }\n\
             int main() { return n::get(); }\n",
        ),
        (
            "constructor-and-destructor",
            CLASS,
            "void *operator new(decltype(sizeof 0), void *p) noexcept { return p; }\n\
             namespace n { struct @ { int v; @(int x) : v(x) { } ~@() { } }; }\n\
             #define MAKE n::@(0)\n#define END(p) (p)->~@()\n\
             int main() { alignas(n::@) char b[sizeof(n::@)]; n::@ *p = ::new ((void *)b) MAKE;\n\
             int r = p->v; END(p); return r; }\n",
        ),
        (
            "function",
            FUNCTION,
            "namespace n { int @(int x) { return x; } }\n#define CALL(x) n::@(x)\n\
             int main() { return CALL(1) - CALL(CALL(1)); }\n",
        ),
    ] {
        Case { kind, ..Case::new(name, &[("src/a.cpp", text)]) }.renamed("verified");
    }
}

/// (c): one expansion in the same reader finds a local class.
#[test]
fn wp1103_c_an_expansion_that_means_another_entity() {
    let text = "namespace n { struct T { int v = 0; };\n#define MAKE(x) T x;\n\
                int f() { MAKE(a) return a.v; }\n\
                int g() { struct T { int w = 0; }; MAKE(b) return b.w; } }\n\
                int main() { return n::f() + n::g(); }\n";
    let case = Case::new("other-in-one-reader", &[("src/a.cpp", text)]);
    let (out, claims) = case.not_written(&[REFUSED, MACRO_BODY]);
    assert!(out.stdout.contains(" in macro MAKE "), "{out:?}");
    let noted = vec!["cause use_unrecorded".to_owned()];
    assert_eq!(in_bodies(&claims), [(Stance::Keep, 1, vec![]), (Stance::Refuse, 1, noted)]);
}

/// (d): the same, each meaning in a reader of its own.
#[test]
fn wp1103_d_another_reader_means_another_entity() {
    let files = [
        (
            "src/h.h",
            "#pragma once\nnamespace n { struct T { int v = 0; }; }\n#define MAKE(x) T x;\n",
        ),
        (
            "src/a.cpp",
            "#include \"h.h\"\nusing n::T;\nint g();\nint main() { MAKE(a) return a.v + g(); }\n",
        ),
        (
            "src/b.cpp",
            "#include \"h.h\"\nstruct T { int w = 0; };\nint g() { MAKE(b) return b.w; }\n",
        ),
    ];
    let case = Case::new("other-in-another-reader", &files);
    let (out, claims) = case.not_written(&[REFUSED, "refusal contested: "]);
    assert!(out.stdout.contains("src/h.h:3:17: n::T in macro MAKE "), "{out:?}");
    let one = |s| (s, 1, vec![]);
    assert_eq!(in_bodies(&claims), [one(Stance::Replace), one(Stance::Keep)]);
}

/// (e): the token of the body is pasted too.
#[test]
fn wp1103_e_a_token_that_is_pasted_too() {
    let text = "namespace n { struct T { int v = 0; }; struct T_x { int v = 0; };\n\
                #define BOTH(t) t a; t##_x b;\n#define MAKE BOTH(T)\n\
                int f() { MAKE return a.v + b.v; } }\nint main() { return n::f(); }\n";
    let case = Case::new("pasted", &[("src/a.cpp", text)]);
    let (_, claims) = case.not_written(&[REFUSED, "refusal site_refused pasted: "]);
    let noted = vec!["cause pasted".to_owned()];
    assert_eq!(in_bodies(&claims), [(Stance::Refuse, 1, noted)]);
}

/// (f): a `#define` that may not be edited: in a read-only file, and on the
/// command line.
#[test]
fn wp1103_f_a_definition_that_is_not_owned() {
    let files = [
        ("ro/r.h", "#define MAKE(x) n::T x;\n"),
        (
            "src/a.cpp",
            "#include \"ro/r.h\"\nnamespace n { struct T { int v = 0; }; }\n\
             int main() { MAKE(a) return a.v; }\n",
        ),
    ];
    let case = Case::new("read-only", &files);
    let (_, claims) = case.not_written(&[REFUSED, MACRO_BODY]);
    assert_eq!(in_bodies(&claims), [(Stance::Refuse, 1, vec![])]);
    let text = "namespace n { struct T { int v = 0; }; }\nint main() { TYPE a; return a.v; }\n";
    let files = [("src/a.cpp", text)];
    let case = Case { flags: "-DTYPE=n::T", ..Case::new("command-line", &files) };
    case.not_written(&[REFUSED, "refusal site_refused not_a_file: "]);
}

/// (g): one expansion of the definition only makes a string of the token.
#[test]
fn wp1103_g_an_expansion_that_only_makes_a_string() {
    let text = "namespace n { struct T { int v = 0; }; }\nusing n::T;\n#define ID(x) x\n\
                #define STR(x) #x\n#define WITH(f) f(T)\n\
                int main() { WITH(ID) a; return a.v + WITH(STR)[0] - 'T'; }\n";
    let case = Case::new("stringized", &[("src/a.cpp", text)]);
    let (_, claims) = case.not_written(&[REFUSED, MACRO_BODY]);
    let noted = vec!["cause stringized_only".to_owned()];
    assert_eq!(in_bodies(&claims), [(Stance::Refuse, 1, noted)]);
}

/// (h): a reader that defines the macro and never expands it makes no claim,
/// and the edit is right for it too.
#[test]
fn wp1103_h_a_reader_that_never_expands_the_macro() {
    let case = Case::new(
        "not-expanded-in-one",
        &[
            (
                "src/h.h",
                "#pragma once\nnamespace n { struct @ { int v = 0; }; }\n#define MAKE(x) n::@ x;\n",
            ),
            ("src/a.cpp", "#include \"h.h\"\nint g();\nint main() { MAKE(a) return a.v + g(); }\n"),
            ("src/b.cpp", "#include \"h.h\"\nint g() { return n::@().v; }\n"),
        ],
    );
    let (_, claims) = case.renamed("verified");
    assert_eq!(in_bodies(&claims), [(Stance::Replace, 1, vec![])]);
}

/// (i): each definition of one name is a site of its own, and a definition
/// that is read twice is one site.
#[test]
fn wp1103_i_a_macro_defined_twice() {
    let text = "namespace n { struct @ { int v = 0; }; }\n#define MAKE n::@ a;\n\
                int f() { MAKE return a.v; }\n#undef MAKE\n#define MAKE n::@ b{1};\n\
                int main() { MAKE return f() + b.v - 1; }\n";
    let case = Case::new("undef", &[("src/a.cpp", text)]);
    let (_, claims) = case.renamed("verified");
    assert_eq!(in_bodies(&claims).len(), 2);
    // No guard: the definition is read twice, and each reading is expanded.
    let case = Case::new(
        "read-twice",
        &[
            ("src/m.h", "#undef MAKE\n#define MAKE(x) @ x;\n"),
            (
                "src/a.cpp",
                "namespace n { struct @ { int v = 0; };\n#include \"m.h\"\n\
                 int f() { MAKE(a) return a.v; }\n#include \"m.h\"\n\
                 int g() { MAKE(b) return b.v; } }\nint main() { return n::f() + n::g(); }\n",
            ),
        ],
    );
    let (_, claims) = case.renamed("verified");
    assert_eq!(in_bodies(&claims), [(Stance::Replace, 2, vec![])]);
    // The second reading is expanded where the name is another class's.
    let case = Case::new(
        "read-twice-two-entities",
        &[
            ("src/m.h", "#undef MAKE\n#define MAKE(x) T x;\n"),
            (
                "src/a.cpp",
                "namespace n { struct T { int v = 0; };\n#include \"m.h\"\n\
                 int f() { MAKE(a) return a.v; } }\n#include \"m.h\"\n\
                 struct T { int w = 0; };\nint main() { MAKE(b) return n::f() + b.w; }\n",
            ),
        ],
    );
    let (_, claims) = case.not_written(&[REFUSED, MACRO_BODY]);
    let noted = vec!["cause use_unrecorded".to_owned()];
    assert!(in_bodies(&claims).contains(&(Stance::Refuse, 1, noted)), "{claims:?}");
}

/// (j): the name that a declaration declares, in a body.
#[test]
fn wp1103_j_the_name_of_a_declaration() {
    for (name, kind, text) in [
        (
            "class-head",
            CLASS,
            "namespace n {\n#define OPEN struct T {\nOPEN int v = 0; }; }\n\
             int main() { return n::T().v; }\n",
        ),
        (
            "function-declarator",
            FUNCTION,
            "namespace n {\n#define HEAD int T()\nHEAD; HEAD { return 0; } }\n\
             int main() { return n::T(); }\n",
        ),
        (
            "using-declaration",
            CLASS,
            "namespace n { struct T { int v = 0; }; }\n#define USE using n::T;\nUSE\n\
             int main() { return T().v; }\n",
        ),
        // One token, a declaration's name in one expansion and a reference in
        // another.
        (
            "declaration-and-reference",
            CLASS,
            "#define NAME T\nnamespace n { struct NAME { int v = 0; }; }\n\
             int main() { return n::NAME().v; }\n",
        ),
    ] {
        let files = [("src/a.cpp", text)];
        let case = Case { kind, ..Case::new(name, &files) };
        case.not_written(&[REFUSED, MACRO_BODY]);
    }
}

/// What one reader's record does not show, and the verification finds: the
/// edit is accepted, its image is not, and nothing is written.
#[test]
fn wp1103_what_the_verification_finds() {
    let h = "#pragma once\nnamespace n { struct S { int v; }; inline int T(S s) { return s.v; } }\n\
             #define CALL(x) T(x)\n";
    for (name, kind, files) in [
        // The new name is a parameter of the macro.
        (
            "parameter",
            CLASS,
            vec![(
                "src/a.cpp",
                "namespace n { struct T { int v = 0; }; }\n#define MAKE(U) n::T U;\n\
                 int main() { MAKE(a) return a.v; }\n",
            )],
        ),
        // The new name is a local variable's where the macro is expanded.
        (
            "hidden",
            &["--kind", "variable"],
            vec![(
                "src/a.cpp",
                "namespace n { int T = 0;\n#define GET (T)\n\
                 int f() { int U = 5; return GET + U - 5; } }\nint main() { return n::f(); }\n",
            )],
        ),
        // Another reader has the name in a pattern it never instantiates.
        (
            "pattern",
            FUNCTION,
            vec![
                ("src/h.h", h),
                (
                    "src/a.cpp",
                    "#include \"h.h\"\nusing n::T;\nint main() { return CALL(n::S{0}); }\n",
                ),
                (
                    "src/b.cpp",
                    "#include \"h.h\"\ntemplate <class X> int k(X x) { return CALL(x); }\n",
                ),
            ],
        ),
        // Another reader only makes a string of the name.
        (
            "string",
            CLASS,
            vec![
                (
                    "src/h.h",
                    "#pragma once\nnamespace n { struct T { int v = 0; }; }\nusing n::T;\n\
                     #define WITH(f) f(T)\n",
                ),
                (
                    "src/a.cpp",
                    "#include \"h.h\"\n#define ID(x) x\nint g();\n\
                     int main() { WITH(ID) a; return a.v + g(); }\n",
                ),
                (
                    "src/b.cpp",
                    "#include \"h.h\"\n#define STR(x) #x\nint g() { return WITH(STR)[0] - 'T'; }\n",
                ),
            ],
        ),
    ] {
        let case = Case { kind, ..Case::new(name, &files) };
        let (_, claims) = case.not_written(&["state accepted", "state not_verified"]);
        assert_eq!(in_bodies(&claims), [(Stance::Replace, 1, vec![])], "{name}");
    }
}
