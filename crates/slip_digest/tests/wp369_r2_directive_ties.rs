//! WP-369 (tier-2 trusted base): a using-directive's or a namespace alias's
//! target written in a replacement list (tier 2), expanded in two places
//! whose whole readings differ. `legacy` is still opened by a read-only
//! dependency, so the owned `acme` (keyed `legacy`) is one of two namespaces
//! of that key: a directive naming `acme` alone is a part reading, one beside
//! a directive naming `legacy` in the same scope and file is whole (A3). An
//! alias of `acme` holds at every scope: what is written through it is
//! compared where it is written. Each expansion's piece is judged by its own
//! directive or alias, and the obligation holds only when every expansion's
//! does. A lookup that fails closed when two declarations
//! match does not refuse one declaration Kiln instantiates in a function
//! template's body (pattern and instantiation share one location).

use slip_digest::query::Keys;
use slip_digest::spelling::{Obligation, Spelling, check_spellings};
use slip_digest::{Input, ReadOnly, ReadOnlyFiles};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::transform::Ownership;

const ROOT: &str = "/case";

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

/// `check_spellings` on `main` for one obligation at the `acme` right after
/// `marker`, with the read-only dependency `dep` (path, text).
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

const DEP: (&str, &str) = ("dep.h", "namespace legacy { int g(char); }\n");

fn ans(main: &str, marker: &str) -> Spelling {
    answer_with(main, marker, DEP)
}

const DHEAD: &str =
    "namespace acme { int f(int); }\n#include \"dep.h\"\n#define D using namespace acme;\n";
const DMARK: &str = "#define D using namespace ";
const X: &str = "namespace x { D using namespace legacy; }\n";
const Y: &str = "namespace y { D }\n";

#[test]
fn wp369_r2_directive_each_alone() {
    let x = ans(&format!("{DHEAD}{X}"), DMARK);
    let y = ans(&format!("{DHEAD}{Y}"), DMARK);
    assert_eq!(x, Spelling::Holds, "x: whole reading");
    assert!(matches!(y, Spelling::Fails { .. }), "y: part reading: {y:?}");
}

#[test]
fn wp369_r2_directive_both_fails() {
    let xy = ans(&format!("{DHEAD}{X}{Y}"), DMARK);
    let yx = ans(&format!("{DHEAD}{Y}{X}"), DMARK);
    assert!(matches!(xy, Spelling::Fails { .. }), "x then y: {xy:?}");
    assert!(matches!(yx, Spelling::Fails { .. }), "y then x: {yx:?}");
}

const AHEAD: &str =
    "namespace acme { int f(int); }\n#include \"dep.h\"\n#define A(n) namespace n = acme;\n";
const AMARK: &str = "#define A(n) namespace n = ";
const AF: &str = "void g() { A(p) }\n";
const AN: &str = "A(q)\n";

/// A namespace with an `acme` of its own, which the expansion names.
const AZ: &str = "namespace z { namespace acme { int f(int); } A(r) }\n";

/// An alias at namespace scope failed here, because its reading never was whole.
#[test]
fn wp369_r2_alias_each_alone() {
    let f = ans(&format!("{AHEAD}{AF}"), AMARK);
    let n = ans(&format!("{AHEAD}{AN}"), AMARK);
    let z = ans(&format!("{AHEAD}{AZ}"), AMARK);
    assert_eq!(f, Spelling::Holds, "in a function");
    assert_eq!(n, Spelling::Holds, "at namespace scope");
    assert!(matches!(z, Spelling::Fails { .. }), "the `acme` of `z`: {z:?}");
}

#[test]
fn wp369_r2_alias_both() {
    for order in [[AF, AN], [AN, AF]] {
        assert_eq!(ans(&format!("{AHEAD}{}", order.concat()), AMARK), Spelling::Holds, "{order:?}");
    }
}

/// One expansion that names another namespace fails the obligation, in both orders.
#[test]
fn wp369_r2_alias_that_disagrees_fails() {
    for holds in [AF, AN] {
        for order in [[holds, AZ], [AZ, holds]] {
            let got = ans(&format!("{AHEAD}{}", order.concat()), AMARK);
            assert!(matches!(got, Spelling::Fails { .. }), "{order:?}: {got:?}");
        }
    }
}

// A lookup that fails when two declarations match (`one_of`) must not
// refuse one written declaration: in a function template's body Kiln
// instantiates the declaration (pattern + instantiation, one location).
const UNUSED: (&str, &str) = ("dep.h", "namespace other { int g(char); }\n");
const TPL_HEAD: &str = "namespace acme { int f(int); }\n";

fn tpl(body: &str, inst: bool, marker: &str) -> Spelling {
    let main = format!(
        "{TPL_HEAD}template <class T> int g(T t) {{ {body} }}\n{}",
        if inst { "int v = g(1);\n" } else { "" }
    );
    answer_with(&main, marker, UNUSED)
}

#[test]
fn wp369_r2_tpl_using_decl_instantiated_holds() {
    let b = "using acme::f; return f(t);";
    let (a, i) = (tpl(b, false, "{ using "), tpl(b, true, "{ using "));
    assert_eq!(a, Spelling::Holds);
    assert_eq!(i, Spelling::Holds, "instantiated");
}

#[test]
fn wp369_r2_tpl_using_directive_instantiated_holds() {
    let b = "using namespace acme; return f(t);";
    let m = "{ using namespace ";
    let (a, i) = (tpl(b, false, m), tpl(b, true, m));
    assert_eq!(a, Spelling::Holds);
    assert_eq!(i, Spelling::Holds, "instantiated");
}

#[test]
fn wp369_r2_tpl_alias_instantiated_holds() {
    let b = "namespace n = acme; return n::f(t);";
    let m = "{ namespace n = ";
    let (a, i) = (tpl(b, false, m), tpl(b, true, m));
    assert_eq!(a, Spelling::Holds);
    assert_eq!(i, Spelling::Holds, "instantiated");
}
