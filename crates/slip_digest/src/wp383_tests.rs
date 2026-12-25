//! WP-383 (`spec/landed/digest/WP-383.md`): every row Kiln holds on an
//! explicit instantiation's written declaration (Kiln `spec/ast.md`
//! §18.3, WP-5011) reaches its unit's operand unit, and a row of a holder
//! no stream reads that no trigger writes is refused, never dropped.

use std::collections::BTreeMap;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_model::keys::RuleTable;

use crate::operands::ledger::{self, Unread};
use crate::operands::{NO_T6, UNREAD, WRITTEN};
use crate::walk::Walk;
use crate::{Cause, Detail, Input, Options, Output};

/// Every form of explicit instantiation the package names: function
/// (type, value and template-template arguments, `sizeof`, `alignof`,
/// `decltype`, `noexcept` operands, a nested template-id, a trailing
/// return type, a deduced one), `extern template` then `template`, a
/// class, a variable, a member function, a static data member, a member
/// class, a member template, one in an inline namespace, one after an
/// explicit specialisation (a function's and a class's: no effect, which
/// Clang warns of), a parameter whose type holds a function prototype, and
/// a parameter whose type alone names `X` (a function's and a member
/// function's: review round 1), and a lone `extern template` of a class,
/// whose written declaration is the specialisation itself, kind
/// `ExplicitInstantiationDeclaration` with no directive flag or dump kind
/// (Kiln `spec/ast.md` §4.1, §18.3; review round 3), and a directive
/// inside a linkage specification, whose nested prototype parameters have
/// the `LinkageSpec` as context (review round 4).
const SHAPES: &str = r#"
namespace dep { struct X { int a; }; template <class T> struct W {}; }
struct X { int b; };
constexpr int make(X) { return 1; }
namespace legacy {
using dep::W;
template <int N> int at() { return N; }
template int at<sizeof(X)>();
template <int N> int al() { return N; }
template int al<alignof(X)>();
template <int N> int dt() { return N; }
template int dt<sizeof(decltype(make(X{})))>();
template <class T> int ty() { return 0; }
template int ty<W<X>>();
template <template <class> class TT> int tt() { return 0; }
template int tt<W>();
template <class T> void ne(T) noexcept(sizeof(T) > 0) {}
template void ne(X) noexcept(sizeof(X) > 0);
template <class T> auto tr(T) -> T { return T(); }
template auto tr(X) -> X;
template <class T> T& keep(T& x) { return x; }
extern template X& keep(X&);
template X& keep(X&);
template <class T> struct C { T t; };
extern template struct C<X>;
template struct C<X>;
template <class T> T vt = T();
template X vt<X>;
template <class T> struct Q {
    int f() { return 0; }
    static int s;
    template <class U> int g() { return 0; }
    struct In { int h() { return 1; } };
};
template <class T> int Q<T>::s = 0;
template int Q<X>::f();
template int Q<X>::s;
template int Q<int>::g<X>();
template struct Q<long>::In;
inline namespace in { template <class T> int ii() { return 0; } }
template int ii<X>();
template <class T> int sp() { return 0; }
template <> int sp<X>() { return 1; }
template int sp<X>();
template <class F> void cb(F) {}
template void cb<void (*)(X)>(void (*)(X));
template <int N> struct CS { int f() { return N; } };
template <> struct CS<4> { int f() { return 9; } };
template struct CS<sizeof(X)>;
template <int N> int pa(int (&)[N]) { return N; }
template int pa(int (&)[sizeof(X)]);
template <int N> struct QP { int f(int (*)[N]) { return N; } };
template int QP<4>::f(int (*)[sizeof(X)]);
template <int N> struct E { int f() { return N; } };
extern template struct E<sizeof(X)>;
extern "C++" {
template <class F> void lk(F) {}
template void lk<void (*)(X)>(void (*)(X));
}
}
"#;

/// The parts of the walk of [`SHAPES`] the tests read.
struct Walked {
    /// The rows of Kiln's table that take part (L1) and whose holder is
    /// an explicit instantiation's written declaration or a parameter of
    /// it, read from Kiln's table, not the ledger.
    rows: u64,
    /// Those of `rows` no site-9 entry wrote (by any trigger, or unmet).
    unwritten: Vec<String>,
    /// The rows of Kiln's table that take part and are written on a line
    /// of [`SHAPES`] that is an explicit-instantiation directive, found
    /// from the text alone ([`directive_lines`]): independent of the
    /// ledger's predicate, so a holder it misses is still here.
    in_directives: u64,
    /// Those of `in_directives` no site-9 entry wrote under any holder.
    directive_unwritten: Vec<String>,
    /// The holders of `in_directives` rows that are function-prototype
    /// parameters whose redeclaration context is a namespace (Kiln gives a
    /// nested prototype parameter of a directive the directive's enclosing
    /// context, a namespace possibly through a linkage specification, and
    /// the directive as `prototype_param_owner`, §18.3.2), counted per row.
    prototype_rows: u64,
    /// Those of `prototype_rows` no site-9 entry wrote.
    prototype_unwritten: Vec<String>,
    /// The holders of `in_directives` rows that are prototype parameters
    /// (Kiln `prototype_param_owner`) whose context is a `LinkageSpec`,
    /// counted per row.
    linkage_rows: u64,
    /// Those of `linkage_rows` no site-9 entry wrote.
    linkage_unwritten: Vec<String>,
    /// Site-9 entries written under T6.
    t6: u64,
    /// `names.unread`.
    unread: u64,
    /// Each operand unit by name, with its cause.
    operands: BTreeMap<String, Option<Cause>>,
}

/// Digests [`SHAPES`] with T6 on or off (`no_t6`).
fn walked(no_t6: bool) -> Walked {
    let files = [("main.cpp", SHAPES)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let rules = RuleTable::empty();
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let (ast, sm) = (p.ast, p.sm);
        std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(s, || {
                    NO_T6.with(|c| c.set(no_t6));
                    WRITTEN.with(|v| v.borrow_mut().clear());
                    let path = |_: slip_kiln::kiln::source::FileId| b"main.cpp".to_vec();
                    let input = Input { ast, sm, subject_path: &path, inclusions: None };
                    let options = Options {
                        rules: &rules,
                        read_only: crate::ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::None,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        tokens: &[],
                        owned_lists: false,
                        symbols: false,
                    };
                    crate::walk::run_with(&input, &options, |w, _, o| read(w, &o))
                })
                .expect("spawn")
                .join()
                .expect("join")
        })
    })
    .expect("parse")
}

fn read(w: &Walk<'_>, o: &Output) -> Walked {
    let ast = w.ast;
    let refs = &ast.written_refs;
    let written = WRITTEN.with(|v| v.borrow().clone());
    let mut rows = 0;
    let mut unwritten = Vec::new();
    for (id, r) in refs.iter() {
        if ledger::takes_part(ast, r).is_none() {
            continue;
        }
        for &h in refs.holders(id) {
            if ledger::unread_holder(ast, h) == Some(Unread::ExplicitInstantiation) {
                rows += 1;
                if !written.contains(&(id, Some(h))) {
                    let e = r.entity.map(|e| crate::display_name(ast, e));
                    unwritten.push(format!(
                        "{:?} {e:?} of {}",
                        r.role,
                        crate::display_name(ast, h)
                    ));
                }
            }
        }
    }
    let lines = directive_lines(SHAPES);
    let mut in_directives = 0;
    let mut directive_unwritten = Vec::new();
    let mut prototype_rows = 0;
    let mut prototype_unwritten = Vec::new();
    let mut linkage_rows = 0;
    let mut linkage_unwritten = Vec::new();
    for (id, r) in refs.iter() {
        if ledger::takes_part(ast, r).is_none() {
            continue;
        }
        let lo = r.range.lo;
        let floc = if lo.is_macro() { w.sm.expansion_loc(lo) } else { lo };
        let Some((_, off)) = w.sm.offset_of(floc) else { continue };
        if !lines.iter().any(|l| l.contains(&off)) {
            continue;
        }
        in_directives += 1;
        for &h in refs.holders(id) {
            let d = ast.decls.get(h);
            let ns_ctx = d.ctx().is_some_and(|c| {
                ast.decls.get(ast.redecl_context(c)).kind() == DeclKind::Namespace
            });
            let ls_ctx = d.ctx().is_some_and(|c| ast.decls.get(c).kind() == DeclKind::LinkageSpec);
            if d.kind() == DeclKind::ParmVar && ls_ctx && refs.prototype_param_owner(h).is_some() {
                linkage_rows += 1;
                if !written.contains(&(id, Some(h))) {
                    linkage_unwritten.push(format!(
                        "{:?} of {}",
                        r.role,
                        crate::display_name(ast, h)
                    ));
                }
            }
            if d.kind() == DeclKind::ParmVar && ns_ctx {
                prototype_rows += 1;
                if !written.contains(&(id, Some(h))) {
                    prototype_unwritten.push(format!(
                        "{:?} of {}",
                        r.role,
                        crate::display_name(ast, h)
                    ));
                }
            }
        }
        if !written.iter().any(|&(e, _)| e == id) {
            let e = r.entity.map(|e| crate::display_name(ast, e));
            let at = &SHAPES[off as usize..];
            directive_unwritten.push(format!(
                "{:?} {e:?} at {:?}",
                r.role,
                at.lines().next().unwrap_or("")
            ));
        }
    }
    let counter = |n: &str| o.counters.iter().find(|c| c.name == n).map_or(0, |c| c.value);
    let mut operands = BTreeMap::new();
    for (k, n) in &o.names {
        if let Some(parent) = n.strip_suffix("::<operands>") {
            let cause = o.causes.iter().find(|(x, _)| x == k).map(|(_, c)| *c);
            operands.insert(parent.to_owned(), cause);
        }
    }
    Walked {
        rows,
        unwritten,
        in_directives,
        directive_unwritten,
        prototype_rows,
        prototype_unwritten,
        linkage_rows,
        linkage_unwritten,
        t6: counter("digest.operands.names.trigger.t6"),
        unread: counter("digest.operands.names.unread"),
        operands,
    }
}

/// The byte ranges of the lines of `text` that are explicit-instantiation
/// directives (`template` not followed by `<`, or `extern template`),
/// read from the text: the test's own account, not Kiln's or the ledger's.
fn directive_lines(text: &str) -> Vec<std::ops::Range<u32>> {
    let mut out = Vec::new();
    let mut at = 0u32;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("extern template ")
            || (t.starts_with("template ") && !t.starts_with("template <"))
        {
            out.push(at..at + line.len() as u32);
        }
        at += line.len() as u32;
    }
    out
}

/// The specialisations [`SHAPES`] instantiates explicitly, as their
/// units are named.
const SPECIALISATIONS: &[&str] = &[
    "legacy::at<4>()",
    "legacy::al<4>()",
    "legacy::dt<4>()",
    "legacy::ty<dep::W<X>>()",
    "legacy::tt<dep::W>()",
    "legacy::ne<X>(X)",
    "legacy::tr<X>(X)",
    "legacy::keep<X>(X &)",
    "legacy::C<X>",
    "legacy::vt<X>",
    "legacy::Q<X>::f()",
    "legacy::Q<X>::s",
    "legacy::Q<int>::g<X>()",
    "legacy::Q<long>::In",
    "legacy::in::ii<X>()",
    "legacy::sp<X>()",
    "legacy::cb<void (*)(X)>(void (*)(X))",
    "legacy::CS<4>",
    "legacy::pa<4>(int (&)[4])",
    "legacy::QP<4>::f(int (*)[4])",
];

/// T6: every row of an explicit instantiation's holder in Kiln's table
/// is written at site 9 of its unit's operand unit (a row dropped when the
/// ledger is built is missed too), most under T6, one `unmet` (an
/// expression no stream meets); none is refused, and every directive has
/// a determinate operand unit.
#[test]
fn wp383_every_explicit_instantiation_row_reaches_its_operand_unit() {
    let got = walked(false);
    assert!(got.rows >= 2 * SPECIALISATIONS.len() as u64, "{}", got.rows);
    assert!(got.unwritten.is_empty(), "rows no site-9 entry wrote: {:?}", got.unwritten);
    assert!(got.t6 > 0 && got.t6 <= got.rows, "{} of {}", got.t6, got.rows);
    assert_eq!(got.unread, 0);
    for s in SPECIALISATIONS {
        match got.operands.get(*s) {
            Some(None) => {}
            other => panic!("{s}: {other:?}; the operand units: {:?}", got.operands),
        }
    }
}

/// The net (`names.unread`): with T6 off, no row of an explicit
/// instantiation's holder is claimed silently: each is written by another
/// trigger or counted, and its unit's operand unit is indeterminate
/// (`operands/unread-holder`).
#[test]
fn wp383_a_row_no_trigger_writes_is_refused_not_dropped() {
    let got = walked(true);
    assert_eq!(got.t6, 0);
    assert_eq!(
        got.unread,
        got.unwritten.len() as u64,
        "every such row counted: {:?}",
        got.unwritten
    );
    assert!(got.unread > 0);
    for s in SPECIALISATIONS {
        match got.operands.get(*s) {
            Some(Some(c)) if *c == UNREAD => {}
            other => panic!("{s}: {other:?}; the operand units: {:?}", got.operands),
        }
    }
}

/// The no-drop check, independent of the predicate T6 and the net share
/// (review round 1, F2): every taking-part row written on a directive's
/// line, found from the text, is written at site 9. A holder
/// [`ledger::unread_holder`] missed leaves its rows here unwritten, so
/// this fails where the two tests above, which select their rows by that
/// predicate, pass.
#[test]
fn wp383_every_row_on_a_directive_line_is_written() {
    let got = walked(false);
    assert!(got.in_directives >= got.rows, "{} of {}", got.in_directives, got.rows);
    assert!(
        got.directive_unwritten.is_empty(),
        "rows on a directive's line no site-9 entry wrote: {:?}",
        got.directive_unwritten
    );
}

/// The net, judged by the same independent row set: with T6 off, every
/// row on a directive's line no other trigger writes is counted
/// (`names.unread`), one for one, so a holder the predicate misses is
/// caught as a shortfall, never claimed as read.
#[test]
fn wp383_the_net_counts_every_unwritten_row_on_a_directive_line() {
    let got = walked(true);
    assert!(!got.directive_unwritten.is_empty());
    assert_eq!(
        got.unread,
        got.directive_unwritten.len() as u64,
        "every row on a directive's line no trigger writes counted: {:?}",
        got.directive_unwritten
    );
}

/// A directive's nested prototype parameters (redeclaration context: a
/// namespace, possibly through a linkage specification; owner: the
/// directive) have their rows written by T1 (`prototype_name_trigger`, a
/// parameter whose redeclaration context is a namespace or the translation
/// unit), not T6: with T6 off each is still written. Directives are
/// written only at namespace scope, so T1 reaches every one; this is why
/// `unread_holder`'s `prototype_param_owner` branch alone decides no row
/// (review round 3, F4).
#[test]
fn wp383_a_directives_prototype_parameter_rows_are_written_by_t1() {
    let got = walked(true);
    assert!(got.prototype_rows > 0);
    assert!(
        got.prototype_unwritten.is_empty(),
        "prototype-parameter rows of a directive T1 did not write: {:?}",
        got.prototype_unwritten
    );
}

/// A directive inside `extern "C++" { ... }`: its nested prototype
/// parameters have the `LinkageSpec` as context, and T1 still writes their
/// rows with T6 off, because `prototype_name_trigger` tests the
/// redeclaration context, which skips the linkage specification. Fails if
/// T1 tests the raw context instead (review round 4, F5).
#[test]
fn wp383_linkage_spec_prototype_parameters_are_written_by_t1() {
    let got = walked(true);
    assert!(got.linkage_rows > 0, "no LinkageSpec-context prototype parameter row");
    assert!(
        got.linkage_unwritten.is_empty(),
        "LinkageSpec-context prototype-parameter rows T1 did not write: {:?}",
        got.linkage_unwritten
    );
}
