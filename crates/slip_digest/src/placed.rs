//! The classes a statement declares inside its expressions and types
//! (`spec/digest-kinds.md` §6 "Placed classes").
//!
//! `struct Q *p;` in a block declares `Q` where it is written
//! ([basic.scope.pdecl]/7), and no declaration statement lists it. The front
//! end places it: with the `DeclStmt` it stands in
//! (`Ast::stmt_lexical_decls`), with the innermost statement of another kind
//! (`Ast::stmt_declared_classes`), or with the class body it stands in
//! (`Ast::lexical_members`). A class first declared in the body of a local
//! class is a class of the block, not a member, so it is declared by the
//! statement that holds the body. One in the noexcept-specifier of a member
//! function is that function's (its semantic context), so the function's own
//! payload declares it ([`of_signature`]).
//!
//! An empty list says nothing about a class that is in none: the front end
//! lists no class an instantiation makes. Nothing here is read as "this
//! statement declares no such class"; a use of a class that no list names has
//! no number (`local::type_number`) and is indeterminate there.

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::{Ast, DeclId, StmtId};

/// What `st`, no `DeclStmt`, declares inside itself, in the order declared.
/// `None` for nothing, so that nothing is written for it; also where a module
/// image restored `st`.
pub(crate) fn in_statement(ast: &Ast, st: StmtId) -> Option<Vec<DeclId>> {
    #[cfg(test)]
    if tests::OFF.with(std::cell::Cell::get) {
        return None;
    }
    let placed = with_bodies(ast, ast.stmt_declared_classes(st).ok()?);
    (!placed.is_empty()).then_some(placed)
}

/// The declarations of the `DeclStmt` `st`, in the order declared; `own`
/// (`DeclStmt.a`) where a module image restored `st`.
pub(crate) fn declarations(ast: &Ast, st: StmtId, own: Vec<DeclId>) -> Vec<DeclId> {
    #[cfg(test)]
    if tests::OFF.with(std::cell::Cell::get) {
        return own;
    }
    match ast.stmt_lexical_decls(st) {
        Ok(l) => with_bodies(ast, l),
        Err(_) => own,
    }
}

/// Only the placed classes of [`declarations`], for a reader that has the
/// others.
pub(crate) fn in_declaration(ast: &Ast, st: StmtId, own: &[DeclId]) -> Vec<DeclId> {
    let mut all = declarations(ast, st, own.to_vec());
    all.retain(|d| !own.contains(d));
    all
}

/// The member function whose noexcept-specifier first declares the placed
/// class `tag`: the class body lists the two side by side, and the function is
/// the class's context.
fn of_signature(ast: &Ast, tag: DeclId) -> Option<DeclId> {
    let f = ast.decls.get(tag).ctx()?;
    let around = ast.lexical_owner(tag).ok()??;
    let member = ast.decls.get(f).kind().is_function() && ast.lexical_owner(f) == Ok(Some(around));
    member.then_some(f)
}

/// The classes that the noexcept-specifiers of member functions declare, by
/// the function ([`of_signature`]), in the order declared.
pub(crate) fn by_signature(ast: &Ast) -> Vec<(DeclId, DeclId)> {
    #[cfg(test)]
    if tests::OFF.with(std::cell::Cell::get) {
        return Vec::new();
    }
    let placed = ast.decls.ids().filter(|&d| ast.is_lexically_placed_tag(d));
    placed.filter_map(|d| Some((of_signature(ast, d)?, d))).collect()
}

/// `list` with, in front of each class whose body stands there, the classes
/// of the block that body places, and the bodies of the classes in it.
///
/// Without a class that a friend declaration in a local class declared before
/// (`struct L { friend struct Q; }; struct Q *p;`). That declaration is in no
/// list, so an image whose friend names another class has no such place. A
/// number on one side alone would hide the change from verify, which compares
/// what two indeterminate units recorded.
fn with_bodies(ast: &Ast, list: impl Iterator<Item = DeclId>) -> Vec<DeclId> {
    let class = |d: DeclId| ast.decls.get(d).kind() == DeclKind::CXXRecord;
    let befriended = |d: DeclId| ast.is_lexically_placed_tag(d) && ast.first(d) != d;
    let mut out = Vec::new();
    // The classes whose bodies are still to read, the next one last.
    let mut bodies = Vec::new();
    for d in list.filter(|&d| !befriended(d)) {
        if class(d) {
            bodies.push(d);
        }
        while let Some(c) = bodies.pop() {
            let Ok(members) = ast.lexical_members(c) else { continue };
            let at = bodies.len();
            for m in members {
                if ast.is_lexically_placed_tag(m) {
                    if of_signature(ast, m).is_none() && !befriended(m) {
                        out.push(m);
                    }
                } else if class(m) {
                    bodies.push(m);
                }
            }
            bodies[at..].reverse();
        }
        out.push(d);
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use slip_kiln::kiln::ast::builder::{AstBuilder, DeclHead};
    use slip_kiln::kiln::ast::decl::{DeclKind, FnSpec, TagKind};
    use slip_kiln::kiln::ast::names::DeclName;
    use slip_kiln::kiln::ast::types::{ExcSpec, FuncInfo, TargetTypes, TypeContext};
    use slip_kiln::kiln::ast::{Ast, QualType};
    use slip_kiln::kiln::source::Loc;
    use slip_kiln::kiln::source::symbol::Interner;

    thread_local! {
        /// Set: the lists are read as if the front end placed no class, for a
        /// test that compares the two encodings.
        pub(crate) static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The digests of `src` as they are written, and as they would be if no
    /// placed class were read; and the locating trees of its functions.
    fn with_and_without(
        src: &str,
        std: &str,
    ) -> [(slip_model::digests::Digests, Vec<slip_model::Digest>); 2] {
        let files = [("main.cpp", src)];
        let snippet =
            slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{std}: {src}\n{}", p.diagnostics);
            let input = crate::Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &|_| Vec::new(),
                inclusions: Some(p.inclusions()),
            };
            let rules = slip_model::keys::RuleTable::empty();
            [false, true].map(|off| {
                OFF.with(|c| c.set(off));
                let options = crate::Options {
                    rules: &rules,
                    read_only: crate::ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: crate::Detail::All,
                    names: false,
                    rule_use: false,
                    reach_net: false,
                    tokens: &[],
                    owned_lists: false,
                    symbols: None,
                };
                let digests = crate::digest(&input, &options).digests;
                let mut trees = crate::tree::TreeContext::new(&input, p.unit().tokens(), &rules);
                let functions = p.ast.decls.ids().filter(|&d| {
                    p.ast.decls.function(d).is_some_and(|f| f.body.is_some())
                        && !p.ast.decls.get(d).has(slip_kiln::kiln::ast::decl::DeclFlags::IMPLICIT)
                });
                let roots = functions.map(|d| trees.entity_tree(d).t_root).collect();
                OFF.with(|c| c.set(false));
                (digests, roots)
            })
        })
        .expect("the snippet parses")
    }

    /// No byte changes for a program that places no class, or places it only
    /// where the front end lists nothing, in an instantiated body; and one
    /// that places a class has other digests (the switch does switch).
    #[test]
    fn a_program_that_places_no_class_has_the_digests_it_had() {
        let none = [
            "struct Q; int f() { Q *p = nullptr; return p ? 1 : 0; }",
            "struct Q; int f() { struct Q *p = nullptr; return sizeof(struct Q *) + (p != nullptr); }",
            "int f() { struct A { int m; } a{1}, *b = &a; enum { E = 2 }; return b->m + E; }",
            "int f() { struct Q; Q *p = nullptr; { struct Q { int m; } q{1}; return q.m; } }",
            "int f() { struct L { friend struct Q; int m; }; struct Q *p = nullptr; return !p; }",
            "int f() { struct L { friend struct Q; int m; }; return sizeof(struct Q *); }",
            "int f() { struct L { friend struct Q; struct Q *q; }; return sizeof(L); }",
            "struct Q; int f() { struct L { void m() noexcept(sizeof(struct Q *) == 8) {} }; return noexcept(L().m()); }",
            "int f() { struct L { struct M { int m; } m; int g() { return m.m; } }; L l{}; return l.g(); }",
            "int f(int i) { auto l = [&](auto x) { return x + i; }; switch (i) { case 1: return l(1); } return 0; }",
            "namespace n { struct S { struct Q *p; }; struct Q { int m; }; int f(struct R *) { return 1; } }",
            "template <class T> int o(T t) { struct R { T m; }; R r{t}; if (T u = r.m) return u; return 0; }\n\
             int main() { return o(1); }",
            "template <class T> struct C { int m() { struct R { T m; }; return R{1}.m; } };\n\
             int main() { return C<int>().m(); }",
        ];
        let some = [
            "int f() { struct Q *p = nullptr; return p ? 1 : 0; }",
            "int f() { return sizeof(struct Q *); }",
            "int f() { struct L { struct Q *q; int m; }; L l{}; return l.m; }",
            "int f() { struct L { void m() noexcept(sizeof(struct Q *) == 8) {} }; return noexcept(L().m()); }",
            "template <class T> int o(T) { return sizeof(struct Q *); }",
        ];
        for std in ["c++17", "c++20", "c++23"] {
            for src in none {
                let [with, without] = with_and_without(src, std);
                assert_eq!(with, without, "{std}: {src}");
            }
            for src in some {
                let [with, without] = with_and_without(src, std);
                assert_ne!(with.0, without.0, "{std}: {src}");
                assert_ne!(with.1, without.1, "{std}: {src}");
            }
        }
    }

    /// The row is absent where there is no class, and no count of zero.
    #[test]
    fn the_tree_has_no_row_for_no_class() {
        let files = [("main.cpp", "int f() { return 1; }")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse(&snippet, |p| {
            let input = crate::Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &|_| Vec::new(),
                inclusions: None,
            };
            let rules = slip_model::keys::RuleTable::empty();
            let mut w = crate::walk::Walk::new(&input, &rules);
            let mut s = crate::stream::Stream::new();
            crate::local::write_placed(&mut w, &mut s, &[]);
            assert!(s.as_bytes().is_empty());
        })
        .expect("the snippet parses");
    }

    /// A module image records no lists. Its declaration statement is read
    /// from the compiler's list, which lacks a placed class, and a statement
    /// of another kind has none; what the unit's own text has is read.
    #[test]
    fn a_restored_statement_has_the_compiler_s_list() {
        let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::new(TargetTypes::default()));
        let tu = ast.tu;
        let ty = ast.types.function(QualType::VOID, &[], FuncInfo::default(), ExcSpec::None);
        let mut b = AstBuilder::new(&mut ast);
        let head = |b: &mut AstBuilder<'_>, ctx, name: &str| {
            DeclHead::new(ctx, DeclName::ident(b.ast().symbols().intern(name)), Loc::INVALID)
        };
        let h = head(&mut b, tu, "f");
        let f = b.function(h, DeclKind::Function, ty, FnSpec::default(), None);
        let mark = ast.image_mark();
        let mut lists = Vec::new();
        for restored in [true, false] {
            let mut b = AstBuilder::new(&mut ast);
            let [own, in_decl, in_other] = ["A", "B", "C"].map(|n| {
                let h = head(&mut b, f, n);
                b.record(h, TagKind::Struct, None)
            });
            let decl = b.decl_stmt(&[own], Loc::INVALID);
            let other = b.compound(&[], Loc::INVALID, Loc::INVALID);
            ast.place_tag_in_stmt(decl, in_decl);
            ast.place_tag_in_stmt(other, in_other);
            if restored {
                ast.note_restored_from_image(mark);
            }
            lists.push((decl, other, own, in_decl, in_other));
        }
        let (decl, other, own, _, _) = lists[0];
        assert!(ast.stmt_lexical_decls(decl).is_err() && ast.stmt_declared_classes(other).is_err());
        assert_eq!(super::declarations(&ast, decl, vec![own]), [own]);
        assert_eq!(super::in_declaration(&ast, decl, &[own]), []);
        assert_eq!(super::in_statement(&ast, other), None);
        let (decl, other, own, in_decl, in_other) = lists[1];
        assert_eq!(super::declarations(&ast, decl, vec![own]), [own, in_decl]);
        assert_eq!(super::in_declaration(&ast, decl, &[own]), [in_decl]);
        assert_eq!(super::in_statement(&ast, other), Some(vec![in_other]));
    }
}
