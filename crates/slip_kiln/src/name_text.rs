//! How a unit uses the text of `__PRETTY_FUNCTION__` (`spec/landed/migrate/WP-933.md`
//! §2): whether a pointer of unknown value can stand for it without the compiler
//! choosing other code.
//!
//! It cannot where the text is used as an array (its length is in its type), and where
//! a compiler can evaluate the use before the program runs: then
//! `std::is_constant_evaluated()` is `true` with the text and `false` with the pointer.
//! A call of a function that is not `constexpr` ends such an evaluation with either, so
//! what only goes to one (`__assert_fail`) is no matter.

use std::collections::{BTreeSet, HashSet};

use crate::kiln::ast::decl::{ConstexprKind, DeclKind, TlsKind, VarStorage, builtin};
use crate::kiln::ast::expr::{CastKind, ExprDeps, ExprKind, PredefinedKind, UnaryOp};
use crate::kiln::ast::ids::RawId;
use crate::kiln::ast::side_effects::callee_decl;
use crate::kiln::ast::{Ast, DeclId, ExprId};

/// How a unit uses the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uses {
    /// No function that is compiled does.
    None,
    /// Each use is a pointer where no compiler evaluates it.
    Pointer,
    /// Any other use.
    Other,
}

/// What an expression has of the text.
const ARRAY: u8 = 1;
/// The text as a pointer, or a value made of it that a compiler can evaluate.
const VALUE: u8 = 2;
/// The use is in a `constexpr` function.
const IN_CONSTEXPR: u8 = 4;
/// An array that an expression turned into a pointer.
const USED: u8 = 8;

/// The uses of the text in the unit, instantiations included.
pub(crate) fn uses(ast: &Ast) -> Uses {
    let exprs = &ast.exprs;
    let last = u32::try_from(exprs.len()).unwrap_or(u32::MAX);
    let ids = || (1..=last).filter_map(ExprId::from_raw);
    let mut marks: Vec<u8> = Vec::new();
    for e in ids() {
        // The text of a template's own body is made when it is instantiated.
        if exprs.get(e).kind() != ExprKind::PredefinedExpr
            || exprs.predefined_kind(e) != PredefinedKind::PrettyFunction
            || exprs.get(e).deps().contains(ExprDeps::TYPE)
        {
            continue;
        }
        let Some(function) = exprs.predefined_function(e) else { return Uses::Other };
        marks.resize(exprs.len() + 1, 0);
        let constant = if evaluable(ast, function) { IN_CONSTEXPR } else { 0 };
        marks[e.raw() as usize] = ARRAY | constant;
    }
    if marks.is_empty() {
        return Uses::None;
    }
    let mut has_parent = vec![false; marks.len()];
    // A parent is made after its children as a rule; where not, one more pass finds it.
    let mut again = true;
    let mut kids = Vec::new();
    while std::mem::take(&mut again) {
        for e in ids() {
            let node = exprs.get(e);
            kids.clear();
            exprs.children_into(e, &ast.lists, &mut kids);
            if node.kind() == ExprKind::OpaqueValueExpr {
                kids.extend(ExprId::from_raw(node.a()));
            }
            let mut of_kids = 0;
            for kid in &kids {
                let mark = &mut marks[kid.raw() as usize];
                if *mark != 0 {
                    of_kids |= *mark;
                    *mark |= USED;
                    has_parent[kid.raw() as usize] = true;
                }
            }
            // The statements in it are not among its children.
            if node.kind() == ExprKind::StmtExpr {
                of_kids |= VALUE;
            }
            if of_kids == 0 {
                continue;
            }
            let Some(now) = parent(ast, e, of_kids) else { return Uses::Other };
            let mark = &mut marks[e.raw() as usize];
            again |= *mark | now != *mark;
            *mark |= now;
        }
    }
    let mark = |e: ExprId| marks[e.raw() as usize];
    let left = |e: ExprId| {
        let mark = mark(e);
        mark & ARRAY != 0 && mark & USED == 0
            || mark & IN_CONSTEXPR != 0 && !has_parent[e.raw() as usize]
    };
    if ids().any(left) {
        return Uses::Other;
    }
    let last = u32::try_from(ast.decls.len()).unwrap_or(u32::MAX);
    let constant = (1..=last).filter_map(DeclId::from_raw).any(|d| {
        let init = ast.decls.var(d).and_then(|v| v.init);
        init.is_some_and(|init| mark(init) != 0 && evaluated(ast, d, init))
    });
    if constant { Uses::Other } else { Uses::Pointer }
}

/// The values of the string literals that the unit writes, those of its macros and
/// stringized arguments among them, and not the texts of `__PRETTY_FUNCTION__`.
pub(crate) fn written(ast: &Ast) -> BTreeSet<Vec<u8>> {
    let exprs = &ast.exprs;
    let last = u32::try_from(exprs.len()).unwrap_or(u32::MAX);
    let ids = || (1..=last).filter_map(ExprId::from_raw);
    let made = |e: ExprId| {
        let of = exprs.get(e).kind() == ExprKind::PredefinedExpr
            && exprs.predefined_kind(e) == PredefinedKind::PrettyFunction;
        of.then(|| exprs.predefined_name(e)).flatten()
    };
    let made: HashSet<ExprId> = ids().filter_map(made).collect();
    let literals =
        ids().filter(|e| exprs.get(*e).kind() == ExprKind::StringLiteral && !made.contains(e));
    literals.map(|e| ast.strings.bytes(exprs.string_lit(e)).to_vec()).collect()
}

/// The mark of `e`, which has children of `marks`; `None` if the text cannot be used so.
fn parent(ast: &Ast, e: ExprId, marks: u8) -> Option<u8> {
    let exprs = &ast.exprs;
    let kind = exprs.get(e).kind();
    let constant = marks & IN_CONSTEXPR;
    if marks & ARRAY != 0 {
        return match kind {
            ExprKind::ParenExpr => Some(ARRAY | constant),
            ExprKind::UnaryOperator if exprs.unary_op(e) == UnaryOp::Extension => {
                Some(ARRAY | constant)
            }
            ExprKind::ImplicitCastExpr if exprs.cast_kind(e) == CastKind::ArrayToPointerDecay => {
                Some(VALUE | constant)
            }
            _ => None,
        };
    }
    let called = match kind {
        ExprKind::ConstantExpr => return None,
        ExprKind::CallExpr | ExprKind::CXXMemberCallExpr | ExprKind::CXXOperatorCallExpr => {
            callee_decl(ast, e)
        }
        ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => Some(exprs.constructor(e)),
        _ => None,
    };
    let asks = [builtin::CONSTANT_P, builtin::OBJECT_SIZE, builtin::DYNAMIC_OBJECT_SIZE];
    if called.and_then(|f| ast.decls.builtin_id(f)).is_some_and(|b| asks.contains(&b)) {
        return None;
    }
    Some(if called.is_some_and(|f| !evaluable(ast, f)) { 0 } else { VALUE | constant })
}

/// Whether a compiler can evaluate a call of `f` before the program runs.
fn evaluable(ast: &Ast, f: DeclId) -> bool {
    let decls = &ast.decls;
    let known = decls.builtin_id(f).or(decls.lib_builtin(f)).or(decls.gnu_lib_twin(f));
    known.is_some()
        || decls.function(f).is_none_or(|d| d.spec.constexpr_kind() != ConstexprKind::None)
}

/// Whether a compiler can evaluate `init`, the initialiser of `d` that has the text,
/// before the program runs, and calls or asks something there.
fn evaluated(ast: &Ast, d: DeclId, init: ExprId) -> bool {
    let Some(var) = ast.decls.var(d) else { return true };
    if var.spec.is_constexpr() || var.spec.is_constinit() {
        return true;
    }
    let automatic = ast.is_function_local(d)
        && var.spec.storage() == VarStorage::None
        && var.spec.tls() == TlsKind::None
        && ast.decls.get(d).kind() == DeclKind::Var;
    let fixed = ast.decls.get(d).ty().is_none_or(|t| {
        let t = ast.types.canonical(t);
        t.quals().is_const() || ast.types.is_reference(t)
    });
    if automatic && !fixed {
        return false;
    }
    let mut work = vec![init];
    while let Some(e) = work.pop() {
        if !matches!(
            ast.exprs.get(e).kind(),
            ExprKind::PredefinedExpr
                | ExprKind::StringLiteral
                | ExprKind::IntegerLiteral
                | ExprKind::CXXBoolLiteralExpr
                | ExprKind::CXXNullPtrLiteralExpr
                | ExprKind::DeclRefExpr
                | ExprKind::ParenExpr
                | ExprKind::UnaryOperator
                | ExprKind::ImplicitCastExpr
                | ExprKind::CStyleCastExpr
                | ExprKind::CXXStaticCastExpr
                | ExprKind::InitListExpr
                | ExprKind::MaterializeTemporaryExpr
                | ExprKind::ExprWithCleanups
        ) {
            return true;
        }
        ast.exprs.children_into(e, &ast.lists, &mut work);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{Uses, uses, written};
    use crate::snippet::{Extra, Snippet, parse_with_tables};

    const HEAD: &str = "\
extern \"C\" void fail(const char *);
void say(const char *, int = 0);
int number(const char *);
constexpr int len(const char *p) { int n = 0; while (p[n]) ++n; return n; }
constexpr int asks(const char *) { return __builtin_is_constant_evaluated(); }
extern \"C\" unsigned long strlen(const char *);
#define TEXT __PRETTY_FUNCTION__
";

    #[track_caller]
    fn check(body: &str, expected: Uses) {
        let text = format!("{HEAD}{body}\n");
        let files = [("m.cpp", &*text)];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{body}: {}", p.diagnostics);
            assert_eq!(uses(p.ast), expected, "{body}");
        });
    }

    /// WP-933 §2: a pointer that no compiler evaluates.
    #[test]
    fn wp933_a_text_that_is_passed_as_a_pointer_is_one() {
        for body in [
            "void f() { say(TEXT); }",
            "void f(int i) { (i ? void(0) : fail(__extension__ TEXT)); }",
            "constexpr int f(int i) { return (i ? void(0) : fail((TEXT))), i; }",
            "template <class T> void f() { say(TEXT); } void g() { f<int>(); }",
            "void f() { [] { say(TEXT); }(); }",
            "int f() { return len(TEXT); }",
            "int f() { const char *p = TEXT; return strlen(p); }",
            "void f() { static const char *p = TEXT; say(p); }",
            "struct P { const char *a; int b; }; void f() { static const P p = {TEXT, 3}; say(p.a); }",
            "void f() { static int n = number(TEXT); say(0, n); }",
        ] {
            check(body, Uses::Pointer);
        }
    }

    /// WP-933 §2: a body that no compiler makes code of has no text.
    #[test]
    fn wp933_a_template_that_is_not_instantiated_has_no_text() {
        check("void f() { say(__func__); }", Uses::None);
        check("template <class T> int f() { return sizeof(TEXT); }", Uses::None);
    }

    /// WP-933 §2: what is written, and not what the compiler makes.
    #[test]
    fn wp933_the_literals_of_a_unit_are_those_that_it_writes() {
        let text = format!(
            "{HEAD}#define SAY(x) say(#x), say(\"m\" \"n\")
void legacy() {{ say(TEXT); SAY(a + b); }}
template <class T> const char *t() {{ return \"in \\\\ t\"; }}
const wchar_t *w = L\"w\";\n"
        );
        let files = [("m.cpp", &*text)];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            let all = written(p.ast);
            let expected: [&[u8]; 4] = [b"a + b", b"in \\ t", b"mn", b"w\0\0\0"];
            assert_eq!(all.iter().map(Vec::as_slice).collect::<Vec<_>>(), expected);
        });
    }

    /// WP-933 §2: the text as an array.
    #[test]
    fn wp933_a_text_that_is_used_as_an_array_is_none() {
        for body in [
            "int f() { return sizeof(TEXT); }",
            "int f() { return sizeof TEXT; }",
            "template <class T> int f() { return sizeof(TEXT); } int g() { return f<int>(); }",
            "void f() { decltype(TEXT) p = TEXT; say(p); }",
            "void f() { auto &p = TEXT; say(p); }",
            "void f() { const char p[] = \"\"; auto &&q = (TEXT); say(q); say(p); }",
            "template <unsigned long N> void h(const char (&)[N]) {} void f() { h(TEXT); }",
            "void f() { for (char c : TEXT) say(0, c); }",
            "template <class T> void h(const T &) {} void f() { h(TEXT); }",
        ] {
            check(body, Uses::Other);
        }
    }

    /// WP-933 §2: a use that a compiler evaluates, or may.
    #[test]
    fn wp933_a_text_that_a_compiler_evaluates_is_none() {
        for body in [
            "void f() { constexpr const char *p = TEXT; say(p); }",
            "void f() { static constinit const char *p = TEXT; say(p); }",
            "int f() { constexpr int n = len(TEXT); return n; }",
            "int f() { if constexpr (len(TEXT) < 9) return 1; return 2; }",
            "int f() { static_assert(len(TEXT) < 99); return 2; }",
            "template <int> struct S {}; void f() { S<len(TEXT)> s; (void)s; }",
            "int f(int i) { switch (i) { case len(TEXT): return 1; } return 2; }",
            "int f() { static int n = asks(TEXT); return n; }",
            "int f() { const int n = asks(TEXT); return n; }",
            "int f() { const int &n = asks(TEXT); return n; }",
            "int f() { thread_local int n = asks(TEXT); return n; }",
            "struct P { const char *a; int b; }; int f() { static P p = {TEXT, asks(\"\")}; return p.b; }",
            "constexpr const char *f() { return TEXT; }",
            "void f() { static const char *p = [] { return TEXT; }(); say(p); }",
            "int f() { static int n = ({ asks(TEXT); }); return n; }",
            "int f() { return __builtin_constant_p(TEXT); }",
            "int f() { return __builtin_object_size(TEXT, 0); }",
        ] {
            check(body, Uses::Other);
        }
    }
}
