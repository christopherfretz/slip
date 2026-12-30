//! Which namespaces and classes a move touches, and so which argument-dependent
//! lookups that left some place unsearched are whole for it (`spec/migrate.md` §2.2,
//! kind 7, item (8)).
//!
//! Compilers do not search the same namespaces and classes for every call. Where
//! another one searches a place that Kiln did not, Kiln names the place. What that
//! compiler finds is then what Kiln recorded and the declarations of the name in the
//! places named. A move changes the second only in a place it touches: one that loses
//! or gets a declaration, or whose declarations it renames. And also there only if the
//! place holds a function of the name, before the move or after it (WP-1006). Another
//! build can declare one that this unit does not show, so that is asked in a closed
//! world alone.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::names::{DeclName, OverloadedOperator};
use slip_kiln::kiln::ast::written_refs::{AdlSet, AdlSetId, WrittenRefs};
use slip_kiln::whole_sets::{Incomplete, Whole, WholeSets as _};
use slip_model::migrate::MigrateRule;

use super::NsCache;

/// The places of one translation unit that a move by one rule touches. They are looked
/// for at the first question: few units have a lookup that asks.
pub(super) struct MovedPlaces<'u, 'c> {
    ast: &'u Ast,
    rule: &'c MigrateRule,
    /// The compile database holds every build that exists.
    closed_world: bool,
    touched: OnceCell<Touched>,
    functions: OnceCell<Functions>,
}

#[derive(Default)]
struct Touched {
    /// The namespaces at or under `from` or `to`, as primary contexts.
    under: HashSet<DeclId>,
    /// The namespaces a lookup names when it means one of `under` (an inline namespace
    /// is searched with the one around it), and those with a using-declaration for a
    /// function of `under`.
    namespaces: HashSet<DeclId>,
}

impl Touched {
    fn of(ast: &Ast, rule: &MigrateRule) -> Touched {
        let mut cache = NsCache::new(rule);
        let mut moves = |d| cache.under_from(ast, d) || cache.under_to(ast, d);
        let mut out = Touched::default();
        for d in ast.decls.ids() {
            match ast.decls.get(d).kind() {
                DeclKind::Namespace if moves(d) => {
                    let ns = ast.primary_context(d);
                    out.under.insert(ns);
                    out.namespaces.insert(ast.outermost_of_inline(ns));
                }
                // `using legacy::f;` becomes `using acme::f;`, and that also brings what
                // `acme` holds already.
                DeclKind::UsingShadow => {
                    let target = ast.strip_shadow(d);
                    if is_function(ast, target)
                        && moves(target)
                        && let Some(ns) = namespace_of_member(ast, d)
                    {
                        out.namespaces.insert(ast.outermost_of_inline(ns));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// The names of the functions of each namespace, before the move and after it together: a
/// namespace, its inline ones, and those of the same path under the other root are one
/// group. What a mover is called and what the destination has already are both in it.
#[derive(Default)]
struct Functions {
    /// The next namespace of the same group; a group's last one is not in it.
    group: HashMap<DeclId, DeclId>,
    /// By the last namespace of the group.
    names: HashMap<DeclId, HashSet<DeclName>>,
}

impl Functions {
    fn of(ast: &Ast, rule: &MigrateRule) -> Functions {
        let mut cache = NsCache::new(rule);
        let mut out = Functions::default();
        let mut by_path: HashMap<Vec<Vec<u8>>, DeclId> = HashMap::new();
        let mut movers = Vec::new();
        for d in ast.decls.ids() {
            if ast.decls.get(d).kind() != DeclKind::Namespace || ast.primary_context(d) != d {
                continue;
            }
            out.join(d, ast.outermost_of_inline(d));
            let info = cache.info_of_ns(ast, d);
            if info.under_from {
                let rest = &info.path_with_anon[rule.from.len()..];
                movers.push((d, [&rule.to, rest].concat()));
            }
            // Unnamed namespaces of one parent have one path: they are one here too.
            let path = info.path_with_anon.clone();
            let same = *by_path.entry(path).or_insert(d);
            out.join(d, same);
        }
        for (d, path) in movers {
            if let Some(&image) = by_path.get(&path) {
                out.join(d, image);
            }
        }
        for d in ast.decls.ids() {
            let target = ast.strip_shadow(d);
            if is_function(ast, target)
                && let Some(ns) = namespace_of_member(ast, d)
            {
                let group = out.group_of(ns);
                out.names.entry(group).or_default().insert(ast.decls.get(target).name());
            }
        }
        out
    }

    fn group_of(&self, mut ns: DeclId) -> DeclId {
        while let Some(&next) = self.group.get(&ns) {
            ns = next;
        }
        ns
    }

    fn join(&mut self, a: DeclId, b: DeclId) {
        let (a, b) = (self.group_of(a), self.group_of(b));
        if a != b {
            self.group.insert(a, b);
        }
    }

    fn holds(&self, ns: DeclId, names: &[DeclName]) -> bool {
        let held = self.names.get(&self.group_of(ns));
        held.is_some_and(|held| names.iter().any(|name| held.contains(name)))
    }
}

fn is_function(ast: &Ast, d: DeclId) -> bool {
    matches!(ast.decls.get(d).kind(), DeclKind::Function | DeclKind::FunctionTemplate)
}

/// Whether `class` befriends a function of one of `names`. A friend goes with its class
/// and keeps its name.
fn befriends(ast: &Ast, class: DeclId, names: &[DeclName]) -> bool {
    let definition = ast.definition(class).unwrap_or(class);
    let friends = ast.decls.cold.friends.get(definition);
    friends.is_some_and(|&list| {
        ast.lists
            .iter::<DeclId>(list)
            .any(|friend| is_function(ast, friend) && names.contains(&ast.decls.get(friend).name()))
    })
}

/// The names that the lookup which selected `entity` looked for. A comparison can be
/// written with another operator than the selected one (C++20 rewrites `a != b` to
/// `!(a == b)`), and then each of them was looked up.
fn looked_up(ast: &Ast, entity: DeclId) -> Vec<DeclName> {
    use OverloadedOperator as O;
    let name = ast.decls.get(entity).name();
    let comparisons = [
        O::EqualEqual,
        O::ExclaimEqual,
        O::Less,
        O::LessEqual,
        O::Greater,
        O::GreaterEqual,
        O::Spaceship,
    ]
    .map(DeclName::operator);
    if comparisons.contains(&name) { comparisons.to_vec() } else { vec![name] }
}

/// The namespace (or translation unit) `d` is a member of; `None` for a member of a
/// class and for what a function declares.
fn namespace_of_member(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut cur = ast.decls.get(d).ctx()?;
    while matches!(ast.decls.get(cur).kind(), DeclKind::LinkageSpec | DeclKind::Export) {
        cur = ast.decls.get(cur).ctx()?;
    }
    matches!(ast.decls.get(cur).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
        .then(|| ast.primary_context(cur))
}

impl<'u, 'c> MovedPlaces<'u, 'c> {
    pub(super) fn new(
        ast: &'u Ast,
        rule: &'c MigrateRule,
        closed_world: bool,
    ) -> MovedPlaces<'u, 'c> {
        MovedPlaces {
            ast,
            rule,
            closed_world,
            touched: OnceCell::new(),
            functions: OnceCell::new(),
        }
    }

    /// Whether the move can change what `place`, a namespace or a class that a lookup
    /// left unsearched, holds for that lookup. True for any other declaration.
    fn touches(&self, place: DeclId) -> bool {
        let touched = self.touched.get_or_init(|| Touched::of(self.ast, self.rule));
        match self.ast.decls.get(place).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => touched.namespaces.contains(&place),
            DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization => {
                self.ast.innermost_namespace(place).is_none_or(|ns| touched.under.contains(&ns))
            }
            _ => true,
        }
    }

    /// Whether `place`, before the move or after it, can hold a function that the lookup
    /// which selected `entity` looked for. True if nothing says which name that was.
    fn holds_the_name(&self, place: DeclId, entity: Option<DeclId>) -> bool {
        let Some(entity) = entity else { return true };
        if !self.closed_world || self.ast.decls.get(entity).name().is_empty() {
            return true;
        }
        let names = looked_up(self.ast, entity);
        match self.ast.decls.get(place).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => {
                let functions = self.functions.get_or_init(|| Functions::of(self.ast, self.rule));
                functions.holds(self.ast.primary_context(place), &names)
            }
            DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization => befriends(self.ast, place, &names),
            _ => true,
        }
    }

    /// The associated set `id` of a lookup that selected `entity`, if it is whole or lacks
    /// only what is in places that the move does not touch or that hold no function of the
    /// name; else why not.
    pub(super) fn whole_for_move<'r>(
        &self,
        refs: &'r WrittenRefs,
        id: AdlSetId,
        entity: Option<DeclId>,
    ) -> Whole<&'r AdlSet> {
        let whole = refs.whole_adl(id);
        if whole != Err(Incomplete::Unsearched) {
            return whole;
        }
        let changes = |&place: &DeclId| self.touches(place) && self.holds_the_name(place, entity);
        match refs.adl_with_places(id) {
            Some((set, places)) if !places.iter().any(changes) => Ok(set),
            _ => whole,
        }
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::snippet::{Extra, Snippet, parse_amended};

    use super::*;

    /// The namespaces and classes of `src`, by name, that a move from `from` to `to`
    /// touches, in the order of their first declarations. A namespace stands as a lookup
    /// lists it: never an inline one.
    fn touched(src: &str, from: &str, to: &str) -> Vec<String> {
        let files = [("m.cpp", src)];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++20" };
        parse_amended(
            &snippet,
            &Extra::default(),
            |_| {},
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let (ast, rule) = (p.ast, MigrateRule::parse(from, to).unwrap());
                let moved = MovedPlaces::new(ast, &rule, true);
                let mut out = Vec::new();
                for d in ast.decls.ids() {
                    let place = match ast.decls.get(d).kind() {
                        DeclKind::Namespace => ast.primary_context(d),
                        DeclKind::TranslationUnit
                        | DeclKind::CXXRecord
                        | DeclKind::ClassTemplateSpecialization
                        | DeclKind::ClassTemplatePartialSpecialization => d,
                        _ => continue,
                    };
                    let listed = ast.outermost_of_inline(place) == place;
                    let global = ast.decls.get(place).kind() == DeclKind::TranslationUnit;
                    let name =
                        if global { "::".into() } else { slip_digest::display_name(ast, place) };
                    if listed && moved.touches(place) && !out.contains(&name) {
                        out.push(name);
                    }
                }
                out
            },
        )
        .unwrap()
    }

    #[test]
    fn a_namespace_at_or_under_a_root_is_touched() {
        let src = "namespace legacy { namespace in {} } namespace acme { namespace sub {} }
                   namespace o { namespace legacy {} } namespace legacy2 {}";
        let want = ["legacy", "legacy::in", "acme", "acme::sub"];
        assert_eq!(touched(src, "legacy", "acme"), want);
        assert!(touched(src, "none", "neither").is_empty());
    }

    /// The lookup lists the namespace around an inline one.
    #[test]
    fn a_namespace_is_touched_through_its_inline_ones() {
        let src = |inline: &str| {
            format!("namespace x {{ namespace y {{}} {inline} namespace legacy {{}} }}")
        };
        assert_eq!(touched(&src("inline"), "x::legacy", "x::acme"), ["x"]);
        assert_eq!(touched(&src(""), "x::legacy", "x::acme"), ["x::legacy"]);
        let global = "inline namespace legacy {}";
        assert_eq!(touched(global, "legacy", "acme"), ["::"]);
    }

    /// A using-declaration of a function of either root touches the namespace that has it,
    /// also in an inline namespace, a linkage block and through another using-declaration.
    #[test]
    fn a_using_declaration_of_a_function_touches_its_namespace() {
        let src = |uses: &str| {
            format!(
                "namespace legacy {{ int f(int); template <class T> int g(T); struct C {{}}; }}
                 namespace acme {{ int h(int); }} namespace o {{ int k(int); }} {uses}"
            )
        };
        for uses in [
            "namespace lib { using legacy::f; }",
            "namespace lib { using legacy::g; }",
            "namespace lib { using acme::h; }",
            "namespace lib { inline namespace v { using legacy::f; } }",
            "namespace lib { extern \"C++\" { using legacy::f; } }",
            "namespace a { using legacy::f; } namespace lib { using a::f; }",
        ] {
            let got = touched(&src(uses), "legacy", "acme");
            assert!(got.contains(&"lib".to_owned()), "{uses}: {got:?}");
        }
        assert!(touched(&src("using legacy::f;"), "legacy", "acme").contains(&"::".to_owned()));
        for uses in [
            "namespace lib { using legacy::C; }",
            "namespace lib { using o::k; }",
            "namespace lib { inline int u() { using legacy::f; return 1; } }",
            "namespace lib { using namespace legacy; }",
        ] {
            let got = touched(&src(uses), "legacy", "acme");
            assert_eq!(got, ["legacy", "legacy::C", "acme"], "{uses}");
        }
    }

    #[test]
    fn a_class_is_touched_if_its_namespace_is_under_a_root() {
        let src =
            "namespace legacy { struct A { struct N {}; }; inline namespace v { struct I {}; }
                   template <class T> struct S {}; template <class T> struct S<T*> {}; }
                   namespace acme { struct B {}; } namespace o { struct C {}; }
                   template struct legacy::S<int>;";
        let got = touched(src, "legacy", "acme");
        for want in ["legacy::A", "legacy::A::N", "acme::B"] {
            assert!(got.contains(&want.to_owned()), "{want}: {got:?}");
        }
        assert!(got.iter().any(|name| name.contains('I')), "{got:?}");
        assert!(got.iter().any(|name| name.contains("S<int>")), "{got:?}");
        assert!(!got.iter().any(|name| name.starts_with('o')), "{got:?}");
    }

    /// Any other declaration counts as touched.
    #[test]
    fn a_place_of_another_kind_is_touched() {
        let files = [("m.cpp", "namespace o { int f(int); enum E {}; }")];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++20" };
        parse_amended(
            &snippet,
            &Extra::default(),
            |_| {},
            |p| {
                let rule = MigrateRule::parse("legacy", "acme").unwrap();
                let moved = MovedPlaces::new(p.ast, &rule, true);
                let of = |kind| p.ast.decls.ids().find(|&d| p.ast.decls.get(d).kind() == kind);
                for kind in [DeclKind::Function, DeclKind::Enum] {
                    assert!(moved.touches(of(kind).unwrap()), "{kind:?}");
                }
                assert!(!moved.touches(of(DeclKind::Namespace).unwrap()));
            },
        )
        .unwrap();
    }
}
