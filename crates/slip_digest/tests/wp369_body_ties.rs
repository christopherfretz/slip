//! WP-369 review round 1 (F1): a namespace piece written in a replacement
//! list (tier 2). Every expansion of the body gives its declaration at the
//! one body range, so a check that picks "the declaration around the piece"
//! by its file range picks the same one for every expansion. Each
//! expansion's piece must be judged by its own expansion's declaration
//! (Kiln's locations), and the obligation fails when one of them fails.
//!
//! Post-image of `relocate legacy => :: acme` (rule: owned `acme` is keyed
//! `legacy`), with a read-only dependency that also opens `acme` (so
//! `acme` has two views). `U` is `using acme::f;`. Expanded in `x` before
//! the dependency's `acme::f(char)` is declared, its shadows are the owned
//! `f(int)` only; expanded in `y` after, they are `f(int)` and the
//! dependency's `f(char)`.

use slip_digest::query::Keys;
use slip_digest::spelling::{Obligation, Spelling, check_spellings};
use slip_digest::{Input, ReadOnly, ReadOnlyFiles};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::transform::Ownership;

const ROOT: &str = "/case";
const DEP: &str = "namespace acme { int f(char); }\n";

fn table() -> RuleTable {
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    RuleTable::new(vec![rule]).expect("one rule")
}

/// The pre-image key of the root namespace `legacy` (no rules).
fn legacy_key() -> Digest {
    let files = [("main.cpp", "namespace legacy { int f(int); }\n")];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        let path = |_f: FileId| b"main.cpp".to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let mut keys = Keys::new(&input);
        let d = p
            .ast
            .decls
            .ids()
            .find(|&d| p.ast.decls.get(d).kind() == DeclKind::Namespace)
            .expect("legacy");
        keys.key_id(d).expect("a key")
    })
    .unwrap()
}

/// `check_spellings` on `main` (with `dep.h` read-only) for one
/// obligation at the bytes of the first `acme` after `#define U `.
fn answer(main: &str) -> Spelling {
    answer_at(main, "#define U using ")
}

/// [`answer`] for the `acme` right after the first `marker`.
fn answer_at(main: &str, marker: &str) -> Spelling {
    answer_with(main, marker, ("dep.h", DEP))
}

/// [`answer_at`] with `dep2.h` (a read-only `acme::h(char)`) for the
/// dependency.
fn answer_dep(main: &str, marker: &str) -> Spelling {
    answer_with(main, marker, ("dep2.h", "namespace acme { void h(char); }\n"))
}

/// [`answer_at`] with the read-only dependency `dep` (path, text).
fn answer_with(main: &str, marker: &str, dep: (&str, &str)) -> Spelling {
    let at = (main.find(marker).expect("marker") + marker.len()) as u32;
    assert_eq!(&main[at as usize..at as usize + 4], "acme");
    let ob = Obligation { file: b"main.cpp".to_vec(), lo: at, hi: at + 4, key: legacy_key() };
    let files = [("main.cpp", main), dep];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let table = table();
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let path = |f: FileId| paths.get(f.index()).cloned().unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let o = Ownership {
            owned: vec![ROOT.as_bytes().to_vec()],
            readonly: vec![format!("{ROOT}/{}", dep.0).into_bytes()],
            rebuilt: Vec::new(),
        };
        let subject = |f| {
            let p = (input.subject_path)(f);
            if p.is_empty() { p } else { [format!("{ROOT}/").as_bytes(), &p].concat() }
        };
        let ro = ReadOnlyFiles::new(Some(&o), input.sm, &subject);
        let got =
            check_spellings(p.unit(), &input, &table, ReadOnly::files(&ro), &[], &[], &[], &[ob]);
        got[0].clone()
    })
    .unwrap()
}

const HEAD: &str = "namespace acme { int f(int); }\n#define U using acme::f;\n";

#[test]
fn wp369_tier2_using_decl_piece_each_expansion_alone() {
    let x_only = format!("{HEAD}namespace x {{ U }}\n#include \"dep.h\"\n");
    let y_only = format!("{HEAD}#include \"dep.h\"\nnamespace y {{ U }}\n");
    let a = answer(&x_only);
    let b = answer(&y_only);
    assert_eq!(a, Spelling::Holds, "x's expansion alone: shadows f(int), the owned view");
    assert!(matches!(b, Spelling::Fails { .. }), "y's expansion alone: {b:?}");
}

/// Both expansions: `y`'s piece fails alone, so the obligation must fail
/// (`using_around` ties each piece to its own expansion's declaration).
#[test]
fn wp369_tier2_using_decl_piece_every_expansion_judged_by_its_own() {
    let both = format!("{HEAD}namespace x {{ U }}\n#include \"dep.h\"\nnamespace y {{ U }}\n");
    let got = answer(&both);
    assert!(matches!(got, Spelling::Fails { .. }), "y's expansion fails alone; both: {got:?}");
}

/// The same with the expansions the other way round: the failing one
/// first. A lookup that took the last declaration would hold here.
#[test]
fn wp369_tier2_using_decl_piece_failing_expansion_first() {
    let both = format!("{HEAD}#include \"dep.h\"\nnamespace y {{ U }}\nnamespace x {{ U }}\n");
    assert!(matches!(answer(&both), Spelling::Fails { .. }));
}

/// The name a body piece qualifies (`next_ref` / `next_dep`): `CALL(v)` is
/// `acme::h(v)`, a call in a template. In `a`, before the dependency
/// declares `acme::h(char)`, Kiln resolves it to the owned `h(int)` (a
/// reference); in `b`, after, it stays a dependent name finding both, which
/// fails. Each expansion's piece is judged by the name after it in its own
/// expansion (Kiln's locations): by bytes, `b`'s piece would take `a`'s
/// reference (same bytes, and no dependent name before it) and hold.
const CALL: &str = "namespace acme { void h(int); }\n#define CALL(v) acme::h(v)\n";
const CALL_A: &str = "template <class T> void a(T t) { CALL(t); }\n";
const CALL_B: &str = "template <class T> void b(T t) { CALL(t); }\n";

#[test]
fn wp369_tier2_dependent_call_qualifier_every_expansion_judged_by_its_own() {
    let mark = "#define CALL(v) ";
    let inc = "#include \"dep2.h\"\n";
    let a_only = format!("{CALL}{CALL_A}{inc}");
    let b_only = format!("{CALL}{inc}{CALL_B}");
    let ab = format!("{CALL}{CALL_A}{inc}{CALL_B}");
    assert_eq!(answer_dep(&a_only, mark), Spelling::Holds);
    assert!(matches!(answer_dep(&b_only, mark), Spelling::Fails { .. }));
    assert!(matches!(answer_dep(&ab, mark), Spelling::Fails { .. }));
}
