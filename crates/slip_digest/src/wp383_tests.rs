//! WP-383 (`spec/landed/digest/WP-383.md`): every row Kiln holds on an
//! explicit instantiation's written declaration (Kiln `spec/ast.md`
//! §18.3, WP-5011) reaches its unit's operand unit, and a row of a holder
//! no stream reads that no trigger writes is refused, never dropped.

use std::collections::BTreeMap;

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
/// explicit specialisation (no effect, which Clang warns of), and a parameter whose type
/// holds a function prototype.
const SHAPES: &str = r"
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
}
";

/// The parts of the walk of [`SHAPES`] the tests read.
struct Walked {
    /// The rows of Kiln's table that take part (L1) and whose holder is
    /// an explicit instantiation's written declaration or a parameter of
    /// it, read from Kiln's table, not the ledger.
    rows: u64,
    /// Those of `rows` no site-9 entry wrote (by any trigger, or unmet).
    unwritten: Vec<String>,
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
                        owned_lists: false,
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
        t6: counter("digest.operands.names.trigger.t6"),
        unread: counter("digest.operands.names.unread"),
        operands,
    }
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
