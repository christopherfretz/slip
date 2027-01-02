//! `slip_digest::query::Keys` (`docs/wp/WP-087.md`): the keys a
//! transform's declarations need (`spec/api.md` §7.5 rules 1 to 3,
//! `spec/verify.md` §2.1, §2.3, §9.5, `spec/edits.md` §9.1, §9.2, §9.7).
//!
//! Tests 1, 6 and 8 run over every directory of the pair tests, both
//! sides: what `Keys` gives must be what the full walk gives, for every
//! unit. The others are snippets.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use common::Side;
use slip_digest::query::{Keys, NoKey, WalkUnit, walk_units};
use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};

/// Parses `files` (the first the main file) and gives `f` the input on
/// the walk's stack; `Err` when it does not parse, and the error count.
fn with_input<R: Send>(
    files: &[(&str, &str)],
    std: &str,
    args: &[&str],
    defines: &[&str],
    target: Option<&str>,
    f: impl FnOnce(&Input<'_>) -> R + Send,
) -> Result<(R, u32), String> {
    let snippet = slip_kiln::snippet::Snippet { files, main: files[0].0, include: &[""], std };
    let extra = slip_kiln::snippet::Extra {
        args,
        target,
        defines,
        undefines: &[],
        subst_keys_off: false,
        odr_uses: false,
    };
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm) = (p.ast, p.sm);
        let r = common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            f(&input)
        });
        (r, p.errors)
    })
}

/// [`with_input`] over one C++20 file `main.cpp` that must parse without
/// an error.
fn snippet<R: Send>(source: &str, f: impl FnOnce(&Input<'_>) -> R + Send) -> R {
    let (r, errors) = with_input(&[("main.cpp", source)], "c++20", &[], &[], None, f)
        .unwrap_or_else(|e| panic!("does not parse: {e}\n{source}"));
    assert_eq!(errors, 0, "{source}");
    r
}

fn digest(input: &Input<'_>, rules: &RuleTable) -> Output {
    slip_digest::digest(
        input,
        &Options {
            rules,
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
            symbols: None,
        },
    )
}

/// The identifier `d` is declared with, if it has one.
fn ident(ast: &Ast, d: DeclId) -> Option<&str> {
    match ast.names.view(ast.decls.get(d).name()) {
        DeclNameView::Identifier(s) => Some(ast.symbols().as_str(s)),
        _ => None,
    }
}

/// Every declaration named `name` of kind `kind`, in arena order.
fn decls(ast: &Ast, name: &str, kind: DeclKind) -> Vec<DeclId> {
    ast.decls
        .ids()
        .filter(|&d| ast.decls.get(d).kind() == kind && ident(ast, d) == Some(name))
        .collect()
}

/// Whether `d` was made by instantiation (a member of a specialisation,
/// or a specialisation), not written.
fn instantiated(ast: &Ast, d: DeclId) -> bool {
    ast.member_spec_info(d).is_some()
        || ast.spec_info(d).is_some_and(|(_, s)| s.kind == SpecKind::ImplicitInstantiation)
}

/// The written entities named `name` of kind `kind` (their first
/// declarations), in arena order.
fn written(ast: &Ast, name: &str, kind: DeclKind) -> Vec<DeclId> {
    let mut all: Vec<DeclId> = decls(ast, name, kind)
        .into_iter()
        .filter(|&d| !instantiated(ast, d))
        .map(|d| ast.first(d))
        .collect();
    all.sort();
    all.dedup();
    all
}

/// The one written entity named `name` of kind `kind` (its first
/// declaration).
fn one(ast: &Ast, name: &str, kind: DeclKind) -> DeclId {
    nth(ast, name, kind, 0, 1)
}

/// The `i`th of the `of` written entities named `name` of kind `kind`.
fn nth(ast: &Ast, name: &str, kind: DeclKind, i: usize, of: usize) -> DeclId {
    let all = written(ast, name, kind);
    assert_eq!(all.len(), of, "{name} ({kind:?}): {all:?}");
    all[i]
}

/// Every declaration of kind `kind`.
fn of_kind(ast: &Ast, kind: DeclKind) -> Vec<DeclId> {
    ast.decls.ids().filter(|&d| ast.decls.get(d).kind() == kind).collect()
}

/// The call operator of the `i`th closure type of the arena.
fn call_op(ast: &Ast, i: usize) -> DeclId {
    let closures: Vec<DeclId> = ast
        .decls
        .ids()
        .filter(|&d| ast.decls.record(d).is_some_and(|r| r.lambda.is_some()))
        .filter(|&d| ast.first(d) == d)
        .collect();
    let l = ast.decls.record(closures[i]).and_then(|r| r.lambda).expect("a closure");
    ast.exprs.lambdas.get(l).call_op.expect("a call operator")
}

/// The name the walk gives each key (`Output::names`).
fn names(o: &Output) -> BTreeMap<Digest, String> {
    o.names.iter().cloned().collect()
}

/// The keys of the units of the derived groups of `o`.
fn derived_keys(o: &Output) -> BTreeSet<Digest> {
    o.digests
        .groups
        .iter()
        .filter(|g| g.class == GroupClass::Derived)
        .flat_map(|g| g.units.iter().flatten().map(|u| u.key))
        .collect()
}

#[test]
fn wp434_pattern_friend_templates_share_the_namespace_unit() {
    snippet(
        "namespace legacy {\n\
         template<class T> struct Expected { template<class U> friend struct Expected; };\n\
         template<class T> struct Owner { template<class U> friend struct Later; };\n\
         template<class U> struct Later {};\n\
         }",
        |input| {
            let ast = input.ast;
            let mut keys = Keys::new(input);
            let out = digest(input, &RuleTable::empty());
            let names = names(&out);
            for (name, role) in [("Expected", RefRole::Elaborated), ("Later", RefRole::Redecl)] {
                let ds = decls(ast, name, DeclKind::ClassTemplate);
                assert_eq!(ds.len(), 2, "{name}: {ds:?}");
                assert_eq!(ast.first(ds[0]) == ast.first(ds[1]), name == "Expected", "{name}");
                assert_eq!(ast.entity_key(ds[0]), ast.entity_key(ds[1]), "{name}");
                assert_eq!(keys.unit_id(ds[0]).unwrap(), keys.unit_id(ds[1]).unwrap(), "{name}");
                let unit = keys.key_id(ds[0]).unwrap();
                assert_eq!(names.get(&unit), Some(&format!("legacy::{name}")));
                let written: Vec<_> = ast
                    .written_refs
                    .iter()
                    .filter(|(_, r)| r.role == role)
                    .filter_map(|(_, r)| r.entity)
                    .filter(|&d| ast.described_template(d).is_some_and(|t| ds.contains(&t)))
                    .collect();
                assert!(!written.is_empty(), "{name} has no written target");
                for d in written {
                    assert_eq!(keys.key_id(d).unwrap(), unit, "{name}");
                }
            }
        },
    );
}

#[test]
fn wp434_first_pattern_friend_preserves_the_linkage_of_the_named_chain() {
    snippet(
        "template<class T> struct Owner { friend void c(int); friend void internal(int); };\n\
         extern \"C\" void c(int) {}\n\
         static void internal(int) {}",
        |input| {
            let ast = input.ast;
            let mut keys = Keys::new(input);
            let c = written(ast, "c", DeclKind::Function);
            let internal = written(ast, "internal", DeclKind::Function);
            assert_eq!(c.len(), 2);
            assert_eq!(internal.len(), 2);
            for ds in [&c, &internal] {
                assert_eq!(ast.entity_key(ds[0]), ast.entity_key(ds[1]));
                assert_eq!(keys.key_id(ds[0]).unwrap(), keys.key_id(ds[1]).unwrap());
            }
            assert_eq!(keys.key(c[0]).unwrap().parent, Parent::CLinkage);
            assert!(slip_digest::query::is_tu_local(ast, keys.entity(internal[0])));
        },
    );
}

/// WP-991: which entities of an unnamed namespace are local to the translation
/// unit (`spec/model.md` §3.1). The linkage that Kiln gives decides, and the
/// unnamed namespace decides only for what has none.
#[test]
fn only_external_linkage_makes_an_entity_of_an_unnamed_namespace_shared() {
    use slip_kiln::kiln::ast::linkage::Linkage;
    let source = r#"
        namespace dep { int shown(); }
        extern "C" int first_outside(int);
        namespace {
            extern "C" { int c_declared(); extern int c_variable; static int c_static(); }
            extern "C" int c_defined() { return 0; }
            extern "C" int first_outside(int);
            extern "C" { struct CClass { int member; }; }
            int ordinary();
            int object;
            static int internal();
            struct Class {};
            enum Enum { one };
            typedef int Typedef;
            using Alias = int;
            using dep::shown;
            template <class T> int pattern(T);
            namespace inner { extern "C" int c_inner(); int inner_ordinary(); }
        }
        namespace named { static int named_static(); int named_ordinary(); typedef int NamedType; }
    "#;
    let (function, variable) = (DeclKind::Function, DeclKind::Var);
    let (external, internal, none) = (Linkage::External, Linkage::Internal, Linkage::None);
    // The name, its kind, its linkage, and whether it is local.
    let cases = [
        // [dcl.link]: declarations with C linkage and one name are one entity, whatever
        // namespace each is in. A definition here is found from every other file too.
        ("c_declared", function, external, false),
        ("c_variable", variable, external, false),
        ("c_defined", function, external, false),
        ("c_inner", function, external, false),
        ("first_outside", function, external, false),
        // `static` gives internal linkage inside the block too.
        ("c_static", function, internal, true),
        // A class has no language linkage.
        ("CClass", DeclKind::CXXRecord, internal, true),
        // [basic.link]: all else in an unnamed namespace has internal linkage.
        ("ordinary", function, internal, true),
        ("object", variable, internal, true),
        ("internal", function, internal, true),
        ("inner_ordinary", function, internal, true),
        ("pattern", DeclKind::FunctionTemplate, internal, true),
        ("Class", DeclKind::CXXRecord, internal, true),
        ("Enum", DeclKind::Enum, internal, true),
        // These have no linkage. Where they are written decides, as it did.
        ("Typedef", DeclKind::Typedef, none, true),
        ("Alias", DeclKind::TypeAlias, none, true),
        ("shown", DeclKind::Using, none, true),
        ("NamedType", DeclKind::Typedef, none, false),
        // Outside an unnamed namespace nothing changes.
        ("named_static", function, internal, true),
        ("named_ordinary", function, external, false),
    ];
    snippet(source, |input| {
        let ast = input.ast;
        let mut keys = Keys::new(input);
        for (name, kind, linkage, local) in cases {
            let found = decls(ast, name, kind);
            assert!(!found.is_empty(), "{name}");
            for d in found {
                let entity = keys.entity(d);
                assert_eq!(ast.linkage(entity), linkage, "{name}");
                assert_eq!(slip_digest::query::is_tu_local(ast, entity), local, "{name}");
                // The ownership lists and the verifier's lists of names divide them alike.
                let key_kind = keys.key(entity).unwrap().kind;
                assert_eq!(keys.is_program_wide(entity, key_kind), !local, "{name}");
            }
        }
    });
}

/// WP-993: a guide that Kiln made has no text. That is so for the guide, its function
/// template and each specialisation.
#[test]
fn a_guide_that_no_text_declares_is_a_made_one() {
    let source = "
        template <class T> struct Made { Made(T, int); };
        template <class T> struct Aggregate { T a; };
        template <class T> struct Written { Written(T, ...); };
        template <class T> Written(T, int, int) -> Written<T>;
        Written(char, int, int, int) -> Written<char>;
        template <class T> using Alias = Written<T>;
        template <class T> struct Outer {
            template <class U> struct Inner { Inner(U, ...); };
            template <class U> Inner(U, int, int) -> Inner<U>;
            Inner(char, int, int, int) -> Inner<char>;
        };
        Made made(1, 2);
        Aggregate aggregate{1};
        Written written(1, 2, 3);
        Alias alias(1, 2, 3);
        Outer<int>::Inner inner(1, 2, 3);
    ";
    // The guides by the template they deduce and the number of their parameters. No text
    // declares one of `Alias`, not even the one formed from a written guide.
    let (alias, written) = ("<deduction guide for Alias>", "<deduction guide for Written>");
    let pattern = "Outer::<deduction guide for Inner>";
    let member = "Outer<int>::<deduction guide for Inner>";
    let of_text =
        [(written, 3), (written, 4), (pattern, 3), (pattern, 4), (member, 3), (member, 4)];
    let used = [("<deduction guide for Made>", 2), (alias, 3), (written, 3), (member, 3)];
    snippet(source, |input| {
        let ast = input.ast;
        let mut found = BTreeSet::new();
        let mut specialised = BTreeSet::new();
        for d in ast.decls.ids() {
            let spec = ast.spec_info(d).map(|(_, spec)| spec.template);
            let template = spec.unwrap_or(d);
            let guide = ast.template_info(template).and_then(|t| t.pattern).unwrap_or(template);
            let made = slip_digest::query::is_made_guide(ast, d);
            if ast.decls.get(guide).kind() != DeclKind::CXXDeductionGuide {
                assert!(!made);
                continue;
            }
            let params = ast.decls.function(guide).unwrap().params;
            let count = ast.lists.iter::<DeclId>(params).count();
            let name = slip_digest::display_name(ast, guide);
            assert_eq!(made, !of_text.contains(&(&*name, count)), "{name} {count}");
            if spec.is_some() {
                specialised.insert((name.clone(), count));
            }
            found.insert((name, count));
        }
        let has =
            |of: &BTreeSet<_>, (name, count): (&str, _)| of.contains(&(name.to_owned(), count));
        assert!(of_text.iter().all(|&guide| has(&found, guide)), "{found:?}");
        assert!(used.iter().all(|&guide| has(&specialised, guide)), "{specialised:?}");
    });
}

#[test]
fn wp434_pattern_friend_shares_a_chain_written_after_instantiation() {
    snippet(
        "template<class T> struct A { friend void f(long); template<class U> friend class G; };\n\
         A<int> a;\n\
         void f(long);\n\
         template<class U> struct G {};",
        |input| {
            let ast = input.ast;
            let mut keys = Keys::new(input);
            for (name, kind) in [("f", DeclKind::Function), ("G", DeclKind::ClassTemplate)] {
                let ds = decls(ast, name, kind);
                assert_eq!(ds.len(), 3, "{name}: {ds:?}");
                let [pattern, instance, named] = ds[..] else { unreachable!() };
                assert_eq!(ast.pattern_friend_declared(pattern), Some(instance));
                assert_eq!(ast.first(named), instance);
                assert_eq!(keys.entity(pattern), instance);
                assert_eq!(keys.key_id(pattern).unwrap(), keys.key_id(named).unwrap());
                assert_eq!(keys.key(named).unwrap().parent, Parent::Root);
            }
        },
    );
}

#[test]
fn wp434_allocator_friend_and_namespace_definition_have_one_unit() {
    // Reduced from llvm/Support/Allocator.h: the allocator grants access before
    // SpecificBumpPtrAllocator has a namespace-scope definition.
    snippet(
        r"namespace legacy {
            struct MallocAllocator {};
            template<class AllocatorT = MallocAllocator, unsigned SlabSize = 4096,
                     unsigned SizeThreshold = SlabSize, unsigned GrowthDelay = 128>
            class BumpPtrAllocatorImpl {
                template<class T> friend class SpecificBumpPtrAllocator;
                int hidden = 17;
            };
            using BumpPtrAllocator = BumpPtrAllocatorImpl<>;
            template<class T> class SpecificBumpPtrAllocator {
                BumpPtrAllocator Allocator;
            public:
                int get() { return Allocator.hidden; }
            };
            int use(SpecificBumpPtrAllocator<int>& p) { return p.get(); }
        }",
        |input| {
            let ast = input.ast;
            let ds = decls(ast, "SpecificBumpPtrAllocator", DeclKind::ClassTemplate);
            let [pattern, defined, inst] = ds[..] else { panic!("{ds:?}") };
            assert_eq!(ast.first(pattern), pattern);
            assert_eq!(ast.first(inst), defined);
            assert_eq!(ast.pattern_friend_declared(pattern), Some(defined));

            let mut keys = Keys::new(input);
            let unit = keys.unit_id(defined).unwrap();
            for d in ds {
                assert_eq!(keys.unit_id(d).unwrap(), unit);
            }
            let rules = RuleTable::empty();
            let out = digest(input, &rules);
            assert_eq!(names(&out)[&unit], "legacy::SpecificBumpPtrAllocator");
            let units = out.digests.groups.iter().flat_map(|g| g.units.iter().flatten());
            assert_eq!(units.filter(|u| u.key == unit).count(), 1);
        },
    );
}

#[test]
fn wp434_pattern_friend_keeps_its_unit_when_only_the_instantiation_declares_it() {
    let first = "template<class T> struct A { friend void f(long); };";
    let second = "template<class T> struct B { friend void f(long); };";
    let before = snippet(&format!("{first}\n{second}"), |input| {
        let ds = decls(input.ast, "f", DeclKind::Function);
        assert_eq!(ds.len(), 2);
        let mut keys = Keys::new(input);
        let key = keys.key_id(ds[0]).unwrap();
        assert_eq!(keys.key_id(ds[1]).unwrap(), key);
        key
    });
    for with in [format!("{first}\n{second}\nA<int> a;"), format!("{first}\nA<int> a;\n{second}")] {
        snippet(&with, |input| {
            let ast = input.ast;
            let ds = decls(ast, "f", DeclKind::Function);
            assert_eq!(ds.len(), 3, "{ds:?}");
            let pattern = ds[0];
            let instance = ast.pattern_friend_declared(pattern).unwrap();
            let mut keys = Keys::new(input);
            let derived = keys.key_id(instance).unwrap();
            assert_ne!(derived, before);
            assert!(derived_keys(&digest(input, &RuleTable::empty())).contains(&derived));
            for d in ds {
                assert_eq!(ast.entity_key(d), pattern);
                assert_eq!(keys.key_id(d).unwrap(), if d == instance { derived } else { before });
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Tests 1, 6, 8: every pair test.

/// The kinds of declaration keyed by content (digest §3.3,
/// digest-kinds §5.2).
const CONTENT_KINDS: [DeclKind; 7] = [
    DeclKind::FileScopeAsm,
    DeclKind::UsingDirective,
    DeclKind::UsingEnum,
    DeclKind::Friend,
    DeclKind::StaticAssert,
    DeclKind::ConstevalBlock,
    DeclKind::TemplateParamObject,
];

#[derive(Default)]
struct Tally {
    sides: u64,
    unparsed: u64,
    units: u64,
    keyed: u64,
    content: u64,
    indeterminate: u64,
    decls: u64,
    /// Property (a): keys `derived` gave, every one the walk's.
    derived_given: u64,
    /// Property (b): units of the walk's derived groups, and those no
    /// `derived(d)` with `d` in a declared unit lists (with their names).
    derived_units: u64,
    uncovered_compiler: u64,
    uncovered_param_object: u64,
    failures: Vec<String>,
}

/// The representative comes from the chain head of `d` or of its template.
/// A first pattern friend joins a separate chain with a written declaration.
fn entity_oracle(ast: &Ast, d: DeclId) -> DeclId {
    let d = ast.described_template(d).unwrap_or(d);
    let head = ast.first(d);
    let instantiation_chain = |other| {
        let pattern = ast.template_info(other).and_then(|i| i.pattern).unwrap_or(other);
        ast.self_and_prev(ast.latest(pattern)).all(|r| ast.instantiated_from(r).is_some())
    };
    if let Some(other) = ast.pattern_friend_declared(head) {
        if !instantiation_chain(other) {
            return other;
        }
    } else if let Some(pattern) = ast.pattern_friend_first(head) {
        let d_pattern = ast.template_info(d).and_then(|i| i.pattern).unwrap_or(d);
        let head_pattern = ast.template_info(head).and_then(|i| i.pattern).unwrap_or(head);
        let on_chain = ast.self_and_prev(ast.latest(head_pattern)).any(|r| r == d_pattern);
        if !on_chain && instantiation_chain(head) {
            return pattern;
        }
    }
    head
}

/// Whether the compiler declared entity `e`: it is a builtin, or no
/// declaration of it, nor of a class it is a member of, has a location in
/// the source.
fn compiler_declared(input: &Input<'_>, e: DeclId) -> bool {
    let ast = input.ast;
    let located =
        |d: DeclId| input.sm.offset_of(input.sm.expansion_loc(ast.decls.get(d).loc())).is_some();
    let mut x = Some(e);
    while let Some(c) = x {
        if ast.decls.builtin_id(c).is_some() {
            return true;
        }
        if ast.redecls_of(c).any(located) {
            return false;
        }
        x = ast.decls.get(c).ctx().filter(|&p| ast.decls.record(p).is_some());
    }
    true
}

/// Properties (a) and (b) of `derived` over one side, into `t`.
fn derived_properties(
    input: &Input<'_>,
    keys: &mut Keys<'_>,
    all_units: &[WalkUnit],
    out: &Output,
    t: &mut Tally,
) {
    let ast = input.ast;
    // Properties (a) and (b) of `derived` (the fix round of WP-087):
    // (a) every key `derived(d)` gives, for any declaration `d`, is a
    // key of a unit the walk writes; (b) every unit of the walk's
    // derived groups is listed by `derived(d)` for at least one `d`
    // whose unit is a declared unit of the walk.
    let walk_keys: BTreeSet<Digest> = all_units.iter().map(|u| u.key).collect();
    let declared: BTreeSet<DeclId> =
        all_units.iter().filter(|u| !u.part && !u.derived).map(|u| u.entity).collect();
    let mut covered: BTreeSet<Digest> = BTreeSet::new();
    for d in ast.decls.ids() {
        let given = keys.derived(d);
        t.derived_given += given.len() as u64;
        for k in &given {
            if !walk_keys.contains(k) {
                t.failures.push(format!("derived({d:?}) gives {k}, a key of no unit of the walk"));
            }
        }
        if keys.unit_of(d).is_some_and(|u| declared.contains(&u)) {
            covered.extend(given);
        }
    }
    // The exceptions to (b), each with its reason
    // (`spec/landed/digest/WP-087.md`): an entity the compiler
    // declares, which no declaration of the source declares (a
    // builtin, an implicit global allocation function,
    // `std::align_val_t`, `__va_list_tag` and its members); and a
    // template parameter object, which every specialisation whose
    // arguments name it shares and none is the origin of.
    let names_of = names(out);
    for u in all_units.iter().filter(|u| u.derived) {
        t.derived_units += 1;
        if covered.contains(&u.key) {
            continue;
        }
        let name = names_of.get(&u.key).cloned().unwrap_or_else(|| format!("{}", u.key));
        if ast.decls.get(u.entity).kind() == DeclKind::TemplateParamObject {
            t.uncovered_param_object += 1;
        } else if compiler_declared(input, u.entity) {
            t.uncovered_compiler += 1;
        } else {
            t.failures.push(format!("{name}: no derived(d), d in a declared unit, lists it"));
        }
    }
}

/// One side of one pair test: tests 1, 6 and 8.
fn sweep_side(dir: &Path, side: Side) -> Result<Tally, String> {
    let all: BTreeMap<String, String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            (n, std::fs::read_to_string(e.path()).unwrap_or_default())
        })
        .collect();
    let (list, head) = common::side_files(&all, side)?;
    let mut files: Vec<(&str, &str)> = list.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let main = files.iter().position(|(n, _)| *n == "main.cpp").expect("main.cpp");
    files.swap(0, main);
    let args: Vec<&str> = head.args.iter().map(String::as_str).collect();
    let defines: Vec<&str> = head.defines.iter().map(String::as_str).collect();
    let got = with_input(&files, &head.std, &args, &defines, head.target.as_deref(), |input| {
        let mut t = Tally { sides: 1, ..Tally::default() };
        let empty = RuleTable::empty();
        let all_units = walk_units(input, &empty, ReadOnly::NO_FILE, &[], &[], &[]);
        let units: Vec<(DeclId, Digest, Option<Cause>)> =
            all_units.iter().filter(|u| !u.part).map(|u| (u.entity, u.key, u.key_cause)).collect();
        let out = digest(input, &empty);
        let indeterminate: BTreeSet<Digest> = out.causes.iter().map(|(k, _)| *k).collect();
        let ast = input.ast;
        // Test 1: `key_id` of every unit is the walk's key. The rule: when
        // the walk's own `Walk::key` gives the unit's key with a cause,
        // `key_id` is `Indeterminate` with that cause, and `Ok` (equal to
        // the walk's key) is a failure; else it is `Ok` with the walk's
        // key, `ContentKeyed` for a content kind, or `Indeterminate` for
        // a unit the walk's output gives a cause.
        let mut keys = Keys::new(input);
        for &(e, k, cause) in &units {
            t.units += 1;
            let kind = ast.decls.get(e).kind();
            let got = keys.key_id(e);
            match (got, cause) {
                // A content-keyed unit's key is its digest: the cause is
                // its stream's.
                (Err(NoKey::ContentKeyed), _) if CONTENT_KINDS.contains(&kind) => t.content += 1,
                (Err(NoKey::Indeterminate(c)), Some(walk)) if c == walk => t.indeterminate += 1,
                (got, Some(walk)) => t.failures.push(format!(
                    "{e:?} ({kind:?}): key_id {got:?}, the walk's key has cause {walk:?}"
                )),
                (Ok(id), None) if id == k => t.keyed += 1,
                (Ok(id), None) => {
                    t.failures.push(format!("{e:?} ({kind:?}): key_id {id}, walk {k}"));
                }
                (Err(NoKey::Indeterminate(_)), None) if indeterminate.contains(&k) => {
                    t.indeterminate += 1;
                }
                (Err(n), None) => t.failures.push(format!(
                    "{e:?} ({kind:?}, {}): key_id {n:?}, walk {k}",
                    names(&out).get(&k).cloned().unwrap_or_default()
                )),
            }
        }
        derived_properties(input, &mut keys, &all_units, &out, &mut t);
        // Test 8: `key` and `key_id` refuse alike, and `key`'s id is the
        // key id; asked first, on a fresh `Keys`, and after `key_id`.
        let mut fresh = Keys::new(input);
        for &(e, _, _) in &units {
            let first = fresh.key(e);
            let id = fresh.key_id(e);
            let again = keys.key(e);
            for (which, k) in [("first", &first), ("after key_id", &again)] {
                match (k, &id) {
                    (Ok(k), Ok(id)) if k.id() == *id => {}
                    (Err(a), Err(b)) if a == b => {}
                    (k, id) => {
                        t.failures.push(format!("{e:?}: key ({which}) {k:?}, key_id {id:?}"));
                    }
                }
            }
        }
        // Test 6: `entity` agrees with the walk on every declaration: the
        // walk's tables (`entity_oracle`), and every declaration of a
        // unit's entity has that entity.
        let unit_entities: BTreeSet<DeclId> = units.iter().map(|&(e, _, _)| e).collect();
        for d in ast.decls.ids() {
            t.decls += 1;
            let e = keys.entity(d);
            if e != entity_oracle(ast, d) || keys.entity(e) != e {
                t.failures.push(format!("entity({d:?}) is {e:?}"));
            }
            let d = ast.described_template(d).unwrap_or(d);
            if ast.entity_key(d) != ast.entity_key(e) {
                t.failures.push(format!("entity({d:?}) is {e:?} with a different Kiln identity"));
            }
        }
        for &e in &unit_entities {
            for d in ast.redecls_of(e) {
                if keys.entity(d) != e {
                    t.failures.push(format!("entity({d:?}) is not its unit's {e:?}"));
                }
            }
        }
        t
    });
    match got {
        Ok((t, _)) => Ok(t),
        Err(_) => Ok(Tally { sides: 1, unparsed: 1, ..Tally::default() }),
    }
}

// Tests 1, 6, 8 (WP-087; `spec/api.md` §7.5 rule 1, `spec/verify.md`
// §9.5 "one interface, over the functions the walk uses"): over every
// directory of the pair tests, both sides, pending ones included.
#[test]
fn keys_agree_with_the_walk_on_every_pair_test() {
    let mut dirs = Vec::new();
    for root in ["differ", "equal", "demand", "indeterminate", "resolved"] {
        dirs.extend(common::dirs(root));
    }
    let work: Vec<(std::path::PathBuf, Side)> =
        dirs.iter().flat_map(|d| [(d.clone(), Side::A), (d.clone(), Side::B)]).collect();
    let threads = common::pool_size().unwrap_or_else(|e| panic!("{e}"));
    let results = common::pool_map(&work, threads, |(d, s)| sweep_side(d, *s));
    let mut total = Tally::default();
    for ((dir, side), r) in work.iter().zip(results) {
        let name = format!("{} {side:?}", common::rel(dir));
        match r {
            Ok(Ok(t)) => {
                total.sides += t.sides;
                total.unparsed += t.unparsed;
                total.units += t.units;
                total.keyed += t.keyed;
                total.content += t.content;
                total.indeterminate += t.indeterminate;
                total.decls += t.decls;
                total.derived_given += t.derived_given;
                total.derived_units += t.derived_units;
                total.uncovered_compiler += t.uncovered_compiler;
                total.uncovered_param_object += t.uncovered_param_object;
                total.failures.extend(t.failures.into_iter().map(|f| format!("{name}: {f}")));
            }
            Ok(Err(e)) => total.failures.push(format!("{name}: {e}")),
            Err(p) => total.failures.push(format!("{name}: panicked: {p}")),
        }
    }
    eprintln!(
        "api_keys: {} sides ({} did not parse), {} units: {} keyed, {} content, {} indeterminate; {} declarations",
        total.sides,
        total.unparsed,
        total.units,
        total.keyed,
        total.content,
        total.indeterminate,
        total.decls
    );
    eprintln!(
        "api_keys: derived gave {} keys; {} units of derived groups, not listed from a declared unit: {} declared by the compiler, {} template parameter objects",
        total.derived_given,
        total.derived_units,
        total.uncovered_compiler,
        total.uncovered_param_object
    );
    assert!(total.failures.is_empty(), "{} failures:\n{}", total.failures.len(), {
        total.failures.truncate(60);
        total.failures.join("\n")
    });
    assert_eq!(total.unparsed, 0, "every side parses");
    assert!(total.keyed > 1000 && total.content > 10, "the sweep is not vacuous");
}

// ---------------------------------------------------------------------------
// Test 2: `unit_of` (digest §2.1, §4.3).

#[test]
fn unit_of_is_the_innermost_unit() {
    let src = "int f(int p) { int local = p; return local; }\n\
               int v = [] { return 1; }();\n\
               struct S { int m() { int q = 0; return q; } int d = 1 + 2; };\n\
               void g() { auto l = [](int a) { int z = a; return z; }; (void)l; }\n\
               enum E { e1, e2 };\n\
               template <class T> T tf(T t) { return t; }\n\
               struct Out { struct In { int w; }; };\n";
    snippet(src, |input| {
        let ast = input.ast;
        let mut keys = Keys::new(input);
        let fun = one(ast, "f", DeclKind::Function);
        // An expression's holder that is a function: the function.
        assert_eq!(keys.unit_of(fun), Some(fun));
        // A parameter and a local variable: the function.
        assert_eq!(keys.unit_of(one(ast, "p", DeclKind::ParmVar)), Some(fun));
        assert_eq!(keys.unit_of(one(ast, "local", DeclKind::Var)), Some(fun));
        // A variable's initialiser: the closure there is the variable's.
        let var = one(ast, "v", DeclKind::Var);
        assert_eq!(keys.unit_of(call_op(ast, 0)), Some(var));
        // A member function defined in class, and what its body declares.
        let meth = one(ast, "m", DeclKind::CXXMethod);
        assert_eq!(keys.unit_of(meth), Some(meth));
        assert_eq!(keys.unit_of(one(ast, "q", DeclKind::Var)), Some(meth));
        // A default member initialiser: the field's stream holds it
        // (digest-kinds §5.5 `FieldData`), and a field is a unit.
        let field = one(ast, "d", DeclKind::Field);
        assert_eq!(keys.unit_of(field), Some(field));
        // A lambda's call operator inside a function, its parameter and
        // its local: the function.
        let gfun = one(ast, "g", DeclKind::Function);
        assert_eq!(keys.unit_of(call_op(ast, 1)), Some(gfun));
        // The closure's static invoker repeats the parameter: the invoker
        // is implicit and has a body, so it is a derived unit though its
        // class is local (digest §4.3), and holds its own.
        let [param, invoker_a] = written(ast, "a", DeclKind::ParmVar)[..] else {
            panic!("two `a`")
        };
        assert_eq!(keys.unit_of(param), Some(gfun));
        let invoker = nth(ast, "__invoke", DeclKind::CXXMethod, 1, 2);
        assert_eq!(keys.unit_of(invoker), Some(invoker));
        assert_eq!(keys.unit_of(invoker_a), Some(invoker));
        assert_eq!(keys.unit_of(one(ast, "z", DeclKind::Var)), Some(gfun));
        // An enumerator is a unit.
        let e1 = one(ast, "e1", DeclKind::EnumConstant);
        assert_eq!(keys.unit_of(e1), Some(e1));
        // A function template's parameter, and its template parameter:
        // the template.
        let tf = one(ast, "tf", DeclKind::FunctionTemplate);
        assert_eq!(keys.unit_of(one(ast, "t", DeclKind::ParmVar)), Some(tf));
        let tp = decls(ast, "T", DeclKind::TemplateTypeParm);
        assert!(!tp.is_empty());
        for tparam in tp {
            assert_eq!(keys.unit_of(tparam), Some(tf));
        }
        // A member of a nested class is its own unit.
        let inner = one(ast, "w", DeclKind::Field);
        assert_eq!(keys.unit_of(inner), Some(inner));
        // The translation unit is in no unit.
        let tu = of_kind(ast, DeclKind::TranslationUnit)[0];
        assert_eq!(keys.unit_of(tu), None);
    });
}

// ---------------------------------------------------------------------------
// Test 3: `derived` (digest §2.2, `spec/api.md` §7.5 rule 1).

#[test]
fn derived_lists_instantiations_and_resolved_units() {
    let src = "template <class T> T tf(T t) { return t; }\n\
               int a = tf(1);\n\
               long b = tf(2L);\n\
               template <class T> struct C { T m() { return T(); } int n() { return 0; } };\n\
               int c = C<int>().m();\n\
               template <class T> auto ded(T t) { return t; }\n\
               int d = ded(1);\n\
               constexpr int k = 3;\n\
               struct P { template <class U> int pm(U) { return 1; } };\n\
               int e = P().pm('c');\n\
               void plain();\n\
               template <class T> constexpr T vt = T(1);\n\
               int vx = vt<int>;\n\
               struct I { int x = 1; };\n\
               I ii;\n\
               int gl() { auto b = [](auto y) { return y; }; return b(1); }\n\
               template <class T> struct FT { friend void ftf(FT) {} friend void ftd(FT); };\n\
               FT<int> fti;\n\
               void usefr() { ftf(fti); }\n\
               template <class T> struct Sp { T t; };\n\
               template <class T> struct Sp<T *> { T *p; };\n\
               Sp<long *> spl;\n\
               template <class T> struct TD { int m = [] { return 8; }(); void h(int z = [] { return 9; }()) {} };\n\
               void usetd() { TD<int> x; x.h(); }\n";
    snippet(src, |input| {
        let ast = input.ast;
        let out = digest(input, &RuleTable::empty());
        let names = names(&out);
        let derived_units = derived_keys(&out);
        let mut keys = Keys::new(input);
        let mut of = |e: DeclId| -> BTreeSet<String> {
            let ks = keys.derived(e);
            assert!(ks.windows(2).all(|w| w[0] < w[1]), "sorted, no duplicate");
            ks.iter()
                .map(|k| {
                    assert!(derived_units.contains(k), "{k} is no derived unit of the walk");
                    names.get(k).cloned().unwrap_or_else(|| format!("{k}"))
                })
                .collect()
        };
        let set = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<BTreeSet<String>>();
        // A function template with two instantiations, and each
        // instantiation's definition (WP-045: an implicit instantiation's
        // body is written in its resolved unit).
        let tf = of(one(ast, "tf", DeclKind::FunctionTemplate));
        assert_eq!(
            tf,
            set(&[
                "tf<int>(int)",
                "tf<int>(int)::<definition>",
                "tf<long>(long)",
                "tf<long>(long)::<definition>"
            ]),
            "{tf:?}"
        );
        // A class template whose member is instantiated: the class
        // specialisation and its members; of the member, its own.
        let cls = of(one(ast, "C", DeclKind::ClassTemplate));
        assert!(cls.contains("C<int>") && cls.contains("C<int>::m()"), "{cls:?}");
        let meth = of(one(ast, "m", DeclKind::CXXMethod));
        assert!(meth.contains("C<int>::m()"), "{meth:?}");
        assert!(!meth.contains("C<int>") && !meth.iter().any(|n| n.contains("::n()")), "{meth:?}");
        // A function with a deduced return type: its instantiation.
        let ded = of(one(ast, "ded", DeclKind::FunctionTemplate));
        assert!(ded.iter().any(|n| n.starts_with("ded<int>")), "{ded:?}");
        // A resolved property: the value of a constant.
        let konst = of(one(ast, "k", DeclKind::Var));
        assert_eq!(konst, set(&["k::<value>"]), "{konst:?}");
        // A member template of a class that is no template: of the class.
        let pclass = of(one(ast, "P", DeclKind::CXXRecord));
        assert!(
            pclass.iter().any(|n| n.contains("pm<char>")) && pclass.contains("P::P()"),
            "{pclass:?}"
        );
        // A class's implicit members the walk writes are derived from the
        // class (`spec/landed/digest/WP-087.md`).
        let icls = of(one(ast, "I", DeclKind::CXXRecord));
        assert!(icls.iter().any(|n| n.starts_with("I::I(")), "{icls:?}");
        // The call operator a generic lambda instantiates, a derived unit
        // of the walk though on demand: of the function that owns the
        // closure.
        let gl = of(one(ast, "gl", DeclKind::Function));
        assert!(gl.iter().any(|n| n.contains("operator()<int>")), "{gl:?}");
        // The friends a class template's instantiation defines: of the
        // template.
        let ft = of(one(ast, "FT", DeclKind::ClassTemplate));
        // (the functions themselves, not only the content-keyed friend
        // declarations: their semantic context is the namespace, their
        // lexical one the instantiation)
        assert!(ft.contains("ftf(FT<int>)") && ft.contains("ftd(FT<int>)"), "{ft:?}");
        // An instantiation of a partial specialisation: of the partial
        // specialisation (and of the template).
        let partial =
            ast.decls.ids().find(|&d| ast.partial_spec_info(d).is_some()).expect("Sp<T *>");
        let sp = of(partial);
        assert!(sp.contains("Sp<long *>"), "{sp:?}");
        assert!(of(one(ast, "Sp", DeclKind::ClassTemplate)).contains("Sp<long *>"));
        // The default arguments of an instantiated member: of the
        // template, and of the member (a field's default member
        // initialiser is its `<default_argument 0>`).
        let td = of(one(ast, "TD", DeclKind::ClassTemplate));
        for want in ["TD<int>::m::<default_argument 0>", "TD<int>::h(int)::<default_argument 0>"] {
            assert!(td.contains(want), "{want}: {td:?}");
        }
        // (Kiln records no member link for an instantiated field: the
        // pattern's is the first of the two.)
        let field = of(written(ast, "m", DeclKind::Field)[0]);
        assert!(field.contains("TD<int>::m::<default_argument 0>"), "{field:?}");
        // A variable template: its instantiation, and the instantiation's
        // own resolved unit (its value).
        let vt = of(one(ast, "vt", DeclKind::VarTemplate));
        assert!(vt.contains("vt<int>"), "{vt:?}");
        assert!(vt.iter().any(|n| n.starts_with("vt<int>") && n.contains("<value>")), "{vt:?}");
        // Nothing derives from a plain declaration.
        assert!(of(one(ast, "plain", DeclKind::Function)).is_empty());
    });
}

// ---------------------------------------------------------------------------
// An explicit instantiation is derived (WP-095's review, F3): its units
// are in a declared group, since it is written, but they change with the
// template they instantiate. For each form, a change of one token of the
// template's body changes only `e`'s unit and units `derived(e)` lists.

/// Every unit of `o`, key to digest.
fn unit_digests(o: &Output) -> BTreeMap<Digest, Digest> {
    o.digests
        .groups
        .iter()
        .flat_map(|g| g.units.iter().flatten())
        .map(|u| (u.key, u.digest))
        .collect()
}

/// Per case: the keys declared, the names and the units before.
type Before = (BTreeSet<Digest>, BTreeMap<Digest, String>, BTreeMap<Digest, Digest>);

#[test]
fn derived_lists_explicit_instantiations() {
    const SRC: &str = "\
constexpr int g(int x) { return x; }
template <class T> int t(T) { return g(1); }
template int t<long>(long);
template <class T> int u(T) { return g(1); }
extern template int u<short>(short);
int useu = u<short>(1);
template <class T> struct C { int m() { return g(1); } };
template int C<int>::m();
template <class T> struct D { int m() { return g(1); } };
extern template int D<long>::m();
int used = D<long>().m();
";
    // (occurrence of `g(1)` changed, the entity, the explicit
    // instantiation's unit, whether it or its `<definition>` changes: `u<short>`'s
    // explicit instantiation declaration leaves its body uninstantiated;
    // `D<long>::m`'s is instantiated by its use, an inline function)
    let cases: [(usize, &str, DeclKind, usize, &str, bool); 4] = [
        (0, "t", DeclKind::FunctionTemplate, 0, "t<long>(long)", true),
        (1, "u", DeclKind::FunctionTemplate, 0, "u<short>(short)", false),
        (2, "m", DeclKind::CXXMethod, 0, "C<int>::m()", true),
        (3, "m", DeclKind::CXXMethod, 1, "D<long>::m()", true),
    ];
    let before: Vec<Before> = snippet(SRC, |input| {
        let ast = input.ast;
        let out = digest(input, &RuleTable::empty());
        let mut keys = Keys::new(input);
        cases
            .iter()
            .map(|&(_, name, kind, i, _, _)| {
                let e = nth(ast, name, kind, i, if name == "m" { 2 } else { 1 });
                let mut declared: BTreeSet<Digest> = keys.derived(e).into_iter().collect();
                declared.insert(keys.key_id(e).expect("a key"));
                (declared, names(&out), unit_digests(&out))
            })
            .collect()
    });
    for (&(at, name, _, _, inst, must), (declared, names, units)) in cases.iter().zip(&before) {
        // Occurrence `at` of `g(1)` (one per template body) becomes `g(7)`.
        let (offset, _) = SRC.match_indices("g(1)").nth(at).expect("the occurrence");
        let changed = format!("{}g(7){}", &SRC[..offset], &SRC[offset + 4..]);
        let after = snippet(&changed, |input| unit_digests(&digest(input, &RuleTable::empty())));
        let differ: BTreeSet<Digest> = units
            .iter()
            .filter(|(k, v)| after.get(k) != Some(v))
            .map(|(k, _)| *k)
            .chain(after.keys().filter(|k| !units.contains_key(k)).copied())
            .collect();
        let name_of = |k: &Digest| names.get(k).cloned().unwrap_or_else(|| format!("{k}"));
        let undeclared: Vec<String> = differ.difference(declared).map(name_of).collect();
        assert!(undeclared.is_empty(), "{name} ({inst}): changed, not derived: {undeclared:?}");
        let changed_names: BTreeSet<String> = differ.iter().map(name_of).collect();
        // The instantiation's own unit, or its `<definition>`.
        let inst_changed = changed_names.iter().any(|n| n.starts_with(inst));
        assert_eq!(inst_changed, must, "{inst}: {changed_names:?}");
        let declared_names: BTreeSet<String> = declared.iter().map(name_of).collect();
        assert!(declared_names.contains(inst), "{inst} is derived: {declared_names:?}");
    }
}

// ---------------------------------------------------------------------------
// Test 5: each `NoKey` (`spec/api.md` §7.5 rule 2).

#[test]
fn each_refusal() {
    let mut deep = String::new();
    for _ in 0..250 {
        deep.push_str("namespace n { ");
    }
    deep.push_str("int deepest; ");
    for _ in 0..250 {
        deep.push('}');
    }
    let src = format!(
        "static_assert(true);\n\
         int f(int p) {{ int local = p; return local; }}\n\
         extern \"C\" {{ }}\n\
         {deep}\n"
    );
    snippet(&src, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        // A content-keyed unit (digest §3.3).
        let sa = of_kind(ast, DeclKind::StaticAssert)[0];
        assert_eq!(k.unit_of(sa), Some(sa));
        assert_eq!(k.key_id(sa), Err(NoKey::ContentKeyed));
        assert_eq!(k.key(sa), Err(NoKey::ContentKeyed));
        assert_eq!(k.rename_rule(sa, b"x"), Err(NoKey::ContentKeyed));
        // A new name that is no identifier is `invalid_argument` whatever
        // the entity (`spec/api.md` §7.5 rule 3 lists it first).
        assert_eq!(k.rename_rule(sa, b"1x"), Err(NoKey::BadName));
        assert_eq!(k.rename_rule(one(ast, "p", DeclKind::ParmVar), b"a b"), Err(NoKey::BadName));
        // A parameter, a local variable, a linkage specification.
        for d in [
            one(ast, "p", DeclKind::ParmVar),
            one(ast, "local", DeclKind::Var),
            of_kind(ast, DeclKind::LinkageSpec)[0],
        ] {
            assert_eq!(k.key_id(d), Err(NoKey::NotAUnit), "{d:?}");
            assert_eq!(k.key(d), Err(NoKey::NotAUnit), "{d:?}");
        }
        // An entity whose key is indeterminate: past the walk's depth.
        let deepest = one(ast, "deepest", DeclKind::Var);
        assert_eq!(k.key_id(deepest), Err(NoKey::Indeterminate(Cause::Unaccounted("walk/depth"))));
        assert_eq!(k.key(deepest), Err(NoKey::Indeterminate(Cause::Unaccounted("walk/depth"))));
        // A namespace near the top still has its key.
        assert!(k.key_id(ast.first(decls(ast, "n", DeclKind::Namespace)[0])).is_ok());
    });
}

// Test 5: a key the walk computes with a cause (a closure in the
// signature, which the walk cannot number: digest §4.3) is
// indeterminate, not given: it may not tell the entity from another.
#[test]
fn a_key_with_a_cause_is_indeterminate() {
    let src = "void f(decltype([] {}) x);\n\
               template <class T> struct S {};\n\
               template <> struct S<decltype([] {})> {};\n";
    snippet(src, |input| {
        let ast = input.ast;
        let causes = digest(input, &RuleTable::empty()).causes.len();
        assert!(causes >= 2, "the walk makes both indeterminate: {causes}");
        let f = one(ast, "f", DeclKind::Function);
        let spec = ast
            .decls
            .ids()
            .find(|&d| {
                ast.spec_info(d).is_some_and(|(_, s)| s.kind == SpecKind::ExplicitSpecialization)
            })
            .expect("S<closure>");
        for e in [f, spec] {
            // Asked first, and after the closures.
            let mut k = Keys::new(input);
            assert!(
                matches!(k.key_id(e), Err(NoKey::Indeterminate(_))),
                "{e:?}: {:?}",
                k.key_id(e)
            );
            assert_eq!(k.key(e), k.key_id(e).map(|_| unreachable!()));
            let mut k = Keys::new(input);
            for d in ast.decls.ids() {
                let _ = k.key_id(d);
            }
            assert!(
                matches!(k.key_id(e), Err(NoKey::Indeterminate(_))),
                "{e:?}: {:?}",
                k.key_id(e)
            );
        }
    });
}

// ---------------------------------------------------------------------------
// Tests 4, 7, 8 under rules: renames done by hand.

/// One rename: `pre` with entity `name` of kind `kind` (the first of that
/// name, for an overload) renamed to `new` by hand in `post`.
struct Rename {
    what: &'static str,
    pre: &'static str,
    post: &'static str,
    name: &'static str,
    kind: DeclKind,
    new: &'static str,
}

/// What the pre-image gives: the rule, the wrong rule (for another
/// name), the entity's key and key id, the digests.
struct Pre {
    rule: Rule,
    wrong: Rule,
    key: Key,
    id: Digest,
    derived: Vec<Digest>,
    digests: slip_model::digests::Digests,
}

/// Test 4: the post-image under the rule has the pre-image's digests, and
/// under the wrong rule it has not; test 7: `with_rules` gives the
/// renamed entity its old key id; test 8: and its old key. `Err` names
/// what fails.
fn check_rename(r: &Rename) -> Result<(), String> {
    let pre = snippet(r.pre, |input| {
        let ast = input.ast;
        let e = *written(ast, r.name, r.kind).first().expect("the entity");
        let mut k = Keys::new(input);
        Pre {
            rule: k.rename_rule(e, r.new.as_bytes()).expect("a rule"),
            wrong: k.rename_rule(e, b"other_name").expect("a rule"),
            key: k.key(e).expect("a key"),
            id: k.key_id(e).expect("a key id"),
            derived: k.derived(e),
            digests: digest(input, &RuleTable::empty()).digests,
        }
    });
    let table = RuleTable::new(vec![pre.rule.clone()]).expect("a rule table");
    let wrong = RuleTable::new(vec![pre.wrong.clone()]).expect("a rule table");
    let (same, differs, id, key) = snippet(r.post, |input| {
        let e = one(input.ast, r.new, r.kind);
        let same = digest(input, &table).digests == pre.digests;
        let differs = digest(input, &wrong).digests != pre.digests;
        let mut k = Keys::with_rules(input, &table, ReadOnly::NO_FILE, &[], &[], &[]);
        // WP-110 (verify §2.1, rule 1): with every file read-only the rule
        // matches nothing, and the entity keeps its post-image key.
        let unmapped =
            Keys::with_rules(input, &table, ReadOnly::EVERY_FILE, &[], &[], &[]).key_id(e);
        let plain = Keys::new(input).key_id(e);
        assert!(
            unmapped == plain && unmapped != Ok(pre.id),
            "{}: test 7 (WP-110): with_rules under EVERY_FILE maps the renamed entity",
            r.what
        );
        (same, differs, k.key_id(e), (k.key(e), k.derived(e)))
    });
    let (key, derived) = key;
    let mut errs = Vec::new();
    if !same {
        errs.push("test 4: the digests differ under the rule");
    }
    if !differs {
        errs.push("test 4: the digests are equal under a rule for another name");
    }
    if id != Ok(pre.id) {
        errs.push("test 7: with_rules gives the renamed entity another key id");
    }
    if key.as_ref().ok() != Some(&pre.key) {
        errs.push("test 8: with_rules gives the renamed entity another key");
    }
    if derived != pre.derived {
        errs.push("test 7: with_rules gives the renamed entity other derived units");
    }
    if r.what == "a class" && pre.derived.is_empty() {
        errs.push("test 7: the class's implicit copy constructor is not derived from it");
    }
    if errs.is_empty() { Ok(()) } else { Err(format!("{}: {}", r.what, errs.join("; "))) }
}

const RENAMES: [Rename; 9] = [
    Rename {
        what: "a function",
        pre: "int old_f(int x) { return x; }\nint use() { return old_f(1); }\n",
        post: "int new_f(int x) { return x; }\nint use() { return new_f(1); }\n",
        name: "old_f",
        kind: DeclKind::Function,
        new: "new_f",
    },
    Rename {
        what: "one overload",
        pre: "void o(int);\nvoid o(long);\nvoid use() { o(1); o(1L); }\n",
        post: "void p(int);\nvoid o(long);\nvoid use() { p(1); o(1L); }\n",
        name: "o",
        kind: DeclKind::Function,
        new: "p",
    },
    Rename {
        what: "a member function",
        pre: "struct S { int m(); };\nint S::m() { return 1; }\nint use(S s) { return s.m(); }\n",
        post: "struct S { int n(); };\nint S::n() { return 1; }\nint use(S s) { return s.n(); }\n",
        name: "m",
        kind: DeclKind::CXXMethod,
        new: "n",
    },
    Rename {
        what: "a class",
        pre: "struct S { S(); int x; };\nS::S() : x(1) {}\nS s;\nint use(S *p) { return p->x; }\nS copy(S c) { return c; }\n",
        post: "struct T { T(); int x; };\nT::T() : x(1) {}\nT s;\nint use(T *p) { return p->x; }\nT copy(T c) { return c; }\n",
        name: "S",
        kind: DeclKind::CXXRecord,
        new: "T",
    },
    Rename {
        what: "a variable in a namespace",
        pre: "namespace n { int v = 1; }\nint use() { return n::v; }\n",
        post: "namespace n { int w = 1; }\nint use() { return n::w; }\n",
        name: "v",
        kind: DeclKind::Var,
        new: "w",
    },
    Rename {
        what: "a namespace",
        pre: "namespace a { int v; struct Q {}; }\nint use(a::Q) { return a::v; }\n",
        post: "namespace b { int v; struct Q {}; }\nint use(b::Q) { return b::v; }\n",
        name: "a",
        kind: DeclKind::Namespace,
        new: "b",
    },
    Rename {
        what: "a function with C language linkage (verify §2.3)",
        pre: "namespace ns { extern \"C\" int cf(int); }\nint use() { return ns::cf(1); }\n",
        post: "namespace ns { extern \"C\" int cg(int); }\nint use() { return ns::cg(1); }\n",
        name: "cf",
        kind: DeclKind::Function,
        new: "cg",
    },
    Rename {
        what: "a field",
        pre: "struct S { int a; };\nint use(S s) { return s.a; }\n",
        post: "struct S { int b; };\nint use(S s) { return s.b; }\n",
        name: "a",
        kind: DeclKind::Field,
        new: "b",
    },
    Rename {
        what: "a member function with an overload left",
        pre: "struct S { int m(int); int m(long); };\nint use(S s) { return s.m(1) + s.m(1L); }\n",
        post: "struct S { int k(int); int m(long); };\nint use(S s) { return s.k(1) + s.m(1L); }\n",
        name: "m",
        kind: DeclKind::CXXMethod,
        new: "k",
    },
];

// Tests 4, 7 and 8 (verify §2.1, §2.3): every rename of `RENAMES`.
#[test]
fn rename_rule_undoes_a_rename() {
    let mut errs = Vec::new();
    for r in &RENAMES {
        if let Err(e) = check_rename(r) {
            errs.push(e);
        }
    }
    assert!(errs.is_empty(), "{}", errs.join("\n"));
}

// The renames that waited for WP-103 (a specialisation's key takes its
// template's mapped name, a member of an implicit instantiation is
// reached by its template member's rule, a decomposition takes its first
// binding's mapped name), which pass since it landed.

const AFTER_WP103: [Rename; 8] = [
    Rename {
        what: "a class template with an instantiation",
        pre: "template <class T> struct S { T t; };\nS<int> s;\nint use() { return s.t; }\n",
        post: "template <class T> struct R { T t; };\nR<int> s;\nint use() { return s.t; }\n",
        name: "S",
        kind: DeclKind::ClassTemplate,
        new: "R",
    },
    Rename {
        what: "a member function of a class template with an instantiation",
        pre: "template <class T> struct S { int m() { return 1; } };\nint use() { return S<int>().m(); }\n",
        post: "template <class T> struct S { int n() { return 1; } };\nint use() { return S<int>().n(); }\n",
        name: "m",
        kind: DeclKind::CXXMethod,
        new: "n",
    },
    Rename {
        what: "a structured binding",
        pre: "struct P { int a, b; };\nauto [x, y] = P{1, 2};\nint use() { return x + y; }\n",
        post: "struct P { int a, b; };\nauto [z, y] = P{1, 2};\nint use() { return z + y; }\n",
        name: "x",
        kind: DeclKind::Binding,
        new: "z",
    },
    Rename {
        what: "a function template with an instantiation",
        pre: "template <class T> T tf(T t) { return t; }\nint use() { return tf(1); }\n",
        post: "template <class T> T tg(T t) { return t; }\nint use() { return tg(1); }\n",
        name: "tf",
        kind: DeclKind::FunctionTemplate,
        new: "tg",
    },
    Rename {
        what: "a variable template with an instantiation",
        pre: "template <class T> constexpr T vt = T(1);\nint use() { return vt<int>; }\n",
        post: "template <class T> constexpr T vu = T(1);\nint use() { return vu<int>; }\n",
        name: "vt",
        kind: DeclKind::VarTemplate,
        new: "vu",
    },
    Rename {
        what: "a function template with an explicit specialisation",
        pre: "template <class T> int ft(T) { return 1; }\ntemplate <> int ft(char) { return 2; }\n",
        post: "template <class T> int fu(T) { return 1; }\ntemplate <> int fu(char) { return 2; }\n",
        name: "ft",
        kind: DeclKind::FunctionTemplate,
        new: "fu",
    },
    Rename {
        what: "a member function template of a class that is no template",
        pre: "struct P { template <class U> int pm(U) { return 1; } };\nint use() { return P().pm(1); }\n",
        post: "struct P { template <class U> int pn(U) { return 1; } };\nint use() { return P().pn(1); }\n",
        name: "pm",
        kind: DeclKind::FunctionTemplate,
        new: "pn",
    },
    Rename {
        what: "a class template used through class template argument deduction",
        pre: "template <class T> struct S { S(T) {} };\nS s(1);\n",
        post: "template <class T> struct R { R(T) {} };\nR s(1);\n",
        name: "S",
        kind: DeclKind::ClassTemplate,
        new: "R",
    },
];

// Tests 4, 7 and 8 for a renamed class template with an
// instantiation.
#[test]
fn rename_after_wp103_class_template_with_instantiation() {
    check_rename(&AFTER_WP103[0]).unwrap_or_else(|e| panic!("{e}"));
}

// The same for a member function of a class template
// with an instantiation.
#[test]
fn rename_after_wp103_member_of_class_template_with_instantiation() {
    check_rename(&AFTER_WP103[1]).unwrap_or_else(|e| panic!("{e}"));
}

// The same for a structured binding.
#[test]
fn rename_after_wp103_structured_binding() {
    check_rename(&AFTER_WP103[2]).unwrap_or_else(|e| panic!("{e}"));
}

// The same for a function template with an
// instantiation.
#[test]
fn rename_after_wp103_function_template_with_instantiation() {
    check_rename(&AFTER_WP103[3]).unwrap_or_else(|e| panic!("{e}"));
}

// The same for a variable template with an
// instantiation.
#[test]
fn rename_after_wp103_variable_template_with_instantiation() {
    check_rename(&AFTER_WP103[4]).unwrap_or_else(|e| panic!("{e}"));
}

// The same for a function template with an explicit
// specialisation.
#[test]
fn rename_after_wp103_function_template_with_explicit_specialisation() {
    check_rename(&AFTER_WP103[5]).unwrap_or_else(|e| panic!("{e}"));
}

// The same for a member function template of a class
// that is no template.
#[test]
fn rename_after_wp103_member_function_template() {
    check_rename(&AFTER_WP103[6]).unwrap_or_else(|e| panic!("{e}"));
}

// The same for a class template used through class
// template argument deduction (its implicit deduction guides).
#[test]
fn rename_after_wp103_class_template_with_deduction() {
    check_rename(&AFTER_WP103[7]).unwrap_or_else(|e| panic!("{e}"));
}

// A table that holds a rule `spec/verify.md` §2.1 refuses (WP-103,
// `RuleTable::refused`): the walk keys nothing under it, and `Keys`
// mirrors it, with the walk's cause, content-keyed units included.
#[test]
fn a_refused_table_keys_nothing() {
    let src = "template <class T> struct S {};\n\
               S<int> si;\n\
               int f(int p) { return p; }\n\
               static_assert(true);\n";
    snippet(src, |input| {
        let ast = input.ast;
        let mut plain = Keys::new(input);
        let spec = ast
            .decls
            .ids()
            .find(|&d| {
                ast.spec_info(d).is_some_and(|(_, s)| s.kind == SpecKind::ImplicitInstantiation)
            })
            .expect("S<int>");
        let sk = plain.key(spec).expect("S<int>'s key");
        let refused_rule = Rule {
            parent: sk.parent,
            kind: sk.kind,
            name: Name::Identifier(b"R".to_vec()),
            disc: sk.disc,
            to_parent: sk.parent,
            to_name: sk.name.clone(),
        };
        let table = RuleTable::new(vec![refused_rule]).expect("a table may hold it");
        assert!(table.refused().is_some());
        let cause = NoKey::Indeterminate(Cause::Unaccounted("key/refused-rule"));
        let mut k = Keys::with_rules(input, &table, ReadOnly::NO_FILE, &[], &[], &[]);
        let f = one(ast, "f", DeclKind::Function);
        let s = one(ast, "S", DeclKind::ClassTemplate);
        let sa = of_kind(ast, DeclKind::StaticAssert)[0];
        for e in [f, s, spec, sa] {
            assert_eq!(k.key_id(e), Err(cause), "{e:?}");
            assert_eq!(k.key(e), Err(cause), "{e:?}");
            assert!(k.derived(e).is_empty(), "{e:?}");
        }
        assert_eq!(k.rename_rule(f, b"g"), Err(cause));
        assert!(!plain.derived(s).is_empty(), "S<int> is derived from S without the table");
        // What has no key has none under it either.
        assert_eq!(k.key_id(one(ast, "p", DeclKind::ParmVar)), Err(NoKey::NotAUnit));
        // The walk agrees: every unit it writes under the table is
        // indeterminate.
        let out = digest(input, &table);
        let units = walk_units(input, &table, ReadOnly::NO_FILE, &[], &[], &[]);
        let causes: BTreeSet<Digest> = out.causes.iter().map(|(k, _)| *k).collect();
        assert!(!units.is_empty() && units.iter().all(|u| causes.contains(&u.key)));
    });
}

// verify §2.3 "An entity with C language linkage": the rule of a function
// with C language linkage keeps the parent `c_linkage` on both sides,
// whatever namespace declares it.
#[test]
fn c_linkage_rule_keeps_its_parent() {
    let src = "namespace ns { extern \"C\" int cf(int); }\n";
    snippet(src, |input| {
        let mut k = Keys::new(input);
        let cf = one(input.ast, "cf", DeclKind::Function);
        let rule = k.rename_rule(cf, b"cg").expect("a rule");
        assert_eq!(rule.parent, Parent::CLinkage);
        assert_eq!(rule.to_parent, Parent::CLinkage);
        assert_eq!(rule.name, Name::Identifier(b"cg".to_vec()));
        assert_eq!(rule.to_name, Name::Identifier(b"cf".to_vec()));
        assert_eq!(rule.disc, None, "a function with C language linkage has none");
    });
}

// The parts of a rule (verify §2.1): the new name to match, the old one
// to give, the discriminator and kind kept, the parent on both sides.
#[test]
fn rule_fields() {
    let src = "namespace a { struct S { int m(int); }; }\n";
    snippet(src, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        let m = one(ast, "m", DeclKind::CXXMethod);
        let key = k.key(m).expect("a key");
        let s = k.key_id(one(ast, "S", DeclKind::CXXRecord)).expect("S's key id");
        let rule = k.rename_rule(m, b"n").expect("a rule");
        assert_eq!(
            rule,
            Rule {
                parent: Parent::Unit(s),
                kind: KeyKind::Function,
                name: Name::Identifier(b"n".to_vec()),
                disc: key.disc,
                to_parent: Parent::Unit(s),
                to_name: Name::Identifier(b"m".to_vec()),
            }
        );
        assert!(key.disc.is_some());
    });
}

// `rename_rule`'s refusals (`spec/api.md` §7.5 rule 3; WP-103's rules a
// table may not contain): a specialisation and a partial specialisation
// only follow their template, a decomposition its first binding; a name
// that is no identifier; a new name that is no identifier or is the old
// one. The first are `NotRenamable` (`unsupported`), the last `BadName`
// (`invalid_argument`) (`spec/landed/digest/WP-087.md`).
#[test]
fn rename_rule_refusals() {
    let src = "template <class T> struct S {};\n\
               template <> struct S<int> {};\n\
               template <class T> struct S<T *> {};\n\
               struct P { int a, b; };\n\
               auto [x, y] = P{1, 2};\n\
               struct Q { Q(); bool operator==(const Q &) const; };\n\
               namespace { int hidden; }\n\
               int f();\n";
    snippet(src, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        let spec = ast
            .decls
            .ids()
            .find(|&d| {
                ast.spec_info(d).is_some_and(|(_, s)| s.kind == SpecKind::ExplicitSpecialization)
            })
            .expect("S<int>");
        let partial =
            ast.decls.ids().find(|&d| ast.partial_spec_info(d).is_some()).expect("S<T *>");
        assert_eq!(k.key(spec).map(|k| k.kind), Ok(KeyKind::Specialisation));
        assert_eq!(k.rename_rule(spec, b"R"), Err(NoKey::NotRenamable));
        assert_eq!(k.key(partial).map(|k| k.kind), Ok(KeyKind::PartialSpecialisation));
        assert_eq!(k.rename_rule(partial, b"R"), Err(NoKey::NotRenamable));
        let decomposition = of_kind(ast, DeclKind::Var)
            .into_iter()
            .find(|&d| ast.decls.is_decomposition(d))
            .expect("the decomposition");
        assert_eq!(k.key(decomposition).map(|k| k.kind), Ok(KeyKind::Decomposition));
        assert_eq!(k.rename_rule(decomposition, b"r"), Err(NoKey::NotRenamable));
        // The binding itself is renamable.
        assert!(k.rename_rule(one(ast, "x", DeclKind::Binding), b"z").is_ok());
        // Names that are no identifier.
        let ctor = of_kind(ast, DeclKind::CXXConstructor)
            .into_iter()
            .find(|&d| ast.decls.get(d).ctx().is_some_and(|c| ident(ast, c) == Some("Q")))
            .expect("Q()");
        assert_eq!(k.rename_rule(ctor, b"r"), Err(NoKey::NotRenamable));
        let op = of_kind(ast, DeclKind::CXXMethod)
            .into_iter()
            .find(|&d| matches!(ast.names.view(ast.decls.get(d).name()), DeclNameView::Operator(_)))
            .expect("operator==");
        assert_eq!(k.rename_rule(op, b"r"), Err(NoKey::NotRenamable));
        let anonymous = of_kind(ast, DeclKind::Namespace)
            .into_iter()
            .find(|&d| ident(ast, d).is_none_or(str::is_empty))
            .expect("the unnamed namespace");
        assert_eq!(k.rename_rule(anonymous, b"r"), Err(NoKey::NotRenamable));
        // New names that are no identifier, or the old one: `BadName`
        // (`invalid_argument`), judged before the entity (§7.5 rule 3).
        let f = one(ast, "f", DeclKind::Function);
        for bad in [&b""[..], b"1f", b"a-b", b"a b", b"f"] {
            assert_eq!(k.rename_rule(f, bad), Err(NoKey::BadName), "{bad:?}");
        }
        assert_eq!(k.rename_rule(ctor, b"1r"), Err(NoKey::BadName));
        assert!(k.rename_rule(f, b"_g9").is_ok());
        // The limits of the identifier check, as seen today, both failing
        // closed (`spec/landed/digest/WP-087.md`): a keyword is taken (the
        // post-image does not parse, so nothing verifies), and an
        // identifier with a universal character name or a code point
        // outside ASCII is refused.
        assert!(k.rename_rule(f, b"class").is_ok());
        assert!(k.rename_rule(f, b"and").is_ok());
        for refused in ["é", "aé", r"a\u00e9", r"\U000000e9"] {
            assert_eq!(k.rename_rule(f, refused.as_bytes()), Err(NoKey::BadName), "{refused}");
        }
    });
}

// Test 8 (`spec/edits.md` §9.1, §9.2): the key's fields as the native
// rename reads them: a parent chain through namespaces, an unnamed class
// named by a variable, a function in a linkage specification.
#[test]
fn key_fields() {
    let src = "namespace a { namespace b { void f(); } }\n\
               struct { int x; } var;\n\
               extern \"C\" void cf();\n";
    snippet(src, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        let a = ast.first(decls(ast, "a", DeclKind::Namespace)[0]);
        let b = ast.first(decls(ast, "b", DeclKind::Namespace)[0]);
        let f = one(ast, "f", DeclKind::Function);
        let fk = k.key(f).expect("f's key");
        assert_eq!(fk.parent, Parent::Unit(k.key_id(b).expect("b")));
        assert_eq!(fk.name, Name::Identifier(b"f".to_vec()));
        assert_eq!(fk.kind, KeyKind::Function);
        let bk = k.key(b).expect("b's key");
        assert_eq!(bk.parent, Parent::Unit(k.key_id(a).expect("a")));
        assert_eq!(k.key(a).expect("a's key").parent, Parent::Root);
        let class = of_kind(ast, DeclKind::CXXRecord)
            .into_iter()
            .find(|&d| ident(ast, d).is_none_or(str::is_empty))
            .expect("the unnamed class");
        let ck = k.key(class).expect("the class's key");
        assert_eq!(ck.name, Name::UnnamedBy(Box::new(Name::Identifier(b"var".to_vec()))));
        let cf = one(ast, "cf", DeclKind::Function);
        assert_eq!(k.key(cf).expect("cf's key").parent, Parent::CLinkage);
    });
}

// `spec/edits.md` §9.2: the rule of a follower whose key does not hold
// the identifier as its name (an unnamed class named by a renamed
// variable) is made from its `Key`: under that rule and the variable's,
// the post-image has the pre-image's digests.
#[test]
fn rule_of_an_unnamed_class_from_its_key() {
    let pre = "struct { int x; } var;\nint use() { return var.x; }\n";
    let post = "struct { int x; } val;\nint use() { return val.x; }\n";
    let (rules, digests) = snippet(pre, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        let var = one(ast, "var", DeclKind::Var);
        let class = of_kind(ast, DeclKind::CXXRecord)
            .into_iter()
            .find(|&d| ident(ast, d).is_none_or(str::is_empty))
            .expect("the unnamed class");
        assert_eq!(k.rename_rule(class, b"val"), Err(NoKey::NotRenamable));
        let ck = k.key(class).expect("the class's key");
        let follower = Rule {
            parent: ck.parent,
            kind: ck.kind,
            name: Name::UnnamedBy(Box::new(Name::Identifier(b"val".to_vec()))),
            disc: ck.disc,
            to_parent: ck.parent,
            to_name: ck.name.clone(),
        };
        let rules = vec![k.rename_rule(var, b"val").expect("a rule"), follower];
        (rules, digest(input, &RuleTable::empty()).digests)
    });
    let table = RuleTable::new(rules).expect("a rule table");
    let same = snippet(post, |input| digest(input, &table).digests == digests);
    assert!(same, "the digests differ under the two rules");
}

// `Keys::new` runs nothing, and a `Keys` asked in another order gives the
// same answers (the memo is the walk's).
#[test]
fn answers_do_not_depend_on_order() {
    let src = "namespace a { struct S { int m(int); void g(); }; template <class T> T t(T); }\n\
               int u = a::t(1);\n";
    snippet(src, |input| {
        let all: Vec<DeclId> = input.ast.decls.ids().collect();
        let mut fwd = Keys::new(input);
        let mut back = Keys::new(input);
        let one: Vec<_> = all.iter().map(|&d| (fwd.key_id(d), fwd.unit_of(d))).collect();
        let mut two: Vec<_> =
            all.iter().rev().map(|&d| (back.key_id(d), back.unit_of(d))).collect();
        two.reverse();
        assert_eq!(one, two);
    });
}

// WP-230: `Walk::in_c_linkage` asks Kiln's `Ast::language_linkage(e) == C`
// (and `Walk::keyed_c_linkage` excludes structured-binding holders via
// `DeclArena::is_decomposition`). Pins every C++20 disagreement survey shape
// (each proven with `clang++-19 -std=c++20 -c` + `nm`) and kills the
// unnamed-namespace-dropped mutant and the `is_extern_c`-without-kind-filter
// mutant.
#[test]
fn wp230_c_linkage_survey_shapes() {
    let src = "namespace {\n\
                 extern \"C\" void anon_fn_braceless() {}\n\
                 extern \"C\" { void anon_fn_braced() {} int anon_var_braced = 1; }\n\
                 extern \"C\" { static int anon_static = 2; const int anon_const = 3; }\n\
                 extern \"C\" const int anon_const_braceless = 4;\n\
                 extern \"C\" { void anon_blk_host() { extern int anon_blk_var; anon_blk_var = 1; } }\n\
               }\n\
               extern \"C\" {\n\
                 namespace {\n\
                   void c_block_anon_fn() {}\n\
                   int c_block_anon_var = 5;\n\
                   struct CAnonS { friend void c_block_anon_friend(CAnonS) {} };\n\
                 }\n\
                 namespace A {\n\
                   static int st_v = 1; static void st_f() {}\n\
                   const int arr[2] = {1, 2}; using CA = const int[2]; CA tarr = {1, 2};\n\
                   const int cte = 1; extern const int cte;\n\
                   __attribute__((internal_linkage)) void ai_f_a() {}\n\
                   __attribute__((internal_linkage)) int ai_v_a = 1;\n\
                   struct NonFnS {}; enum NonFnE { e0 }; using NonFnAlias = int;\n\
                 }\n\
                 namespace B {\n\
                   static int st_v = 2; static void st_f() {}\n\
                   const int arr[2] = {3, 4}; using CA = const int[2]; CA tarr = {3, 4};\n\
                   const int cte = 2; extern const int cte;\n\
                   __attribute__((internal_linkage)) void ai_f_b() {}\n\
                   __attribute__((internal_linkage)) int ai_v_b = 2;\n\
                   struct NonFnS {}; enum NonFnE { e0 }; using NonFnAlias = int;\n\
                 }\n\
                 const volatile int cv = 1; const volatile int cv_arr[2] = {1, 2};\n\
                 inline const int ic = 2; inline constexpr int icx = 3;\n\
                 extern const int etc; const int etc = 4;\n\
                 struct FH { friend void fh_plain() {} friend void fh_decl();\n\
                             static void fh_static_m() {} static int fh_static_v; };\n\
                 int FH::fh_static_v = 1; void fh_decl() {}\n\
                 void b_fn() { extern int b_v; extern const int b_cv; void b_f(); b_v = b_cv; b_f(); }\n\
                 struct BH { void m() { extern int bh_v; bh_v = 1; } };\n\
                 inline void use_bh() { BH().m(); auto l = []() { extern int bl_v; bl_v = 2; }; l(); }\n\
               }\n\
               extern \"C\" const int braceless_c = 1;\n\
               extern \"C\" const int braceless_ca[2] = {1, 2};\n\
               struct Pair { int p, q; };\n\
               extern \"C\" {\n\
                 namespace SbA { auto [p, q] = Pair{1, 2}; }\n\
                 namespace SbB { auto [p, q] = Pair{3, 4}; }\n\
               }\n";
    let errs = snippet(src, check_wp230_survey_keys);
    assert!(errs.is_empty(), "{errs:#?}");
}

fn check_wp230_survey_keys(input: &Input<'_>) -> Vec<String> {
    let ast = input.ast;
    let mut keys = Keys::new(input);
    let mut errs: Vec<String> = Vec::new();
    for (name, kind) in [
        ("anon_fn_braceless", DeclKind::Function),
        ("anon_fn_braced", DeclKind::Function),
        ("anon_var_braced", DeclKind::Var),
        ("anon_const_braceless", DeclKind::Var),
        ("anon_blk_var", DeclKind::Var),
        ("c_block_anon_fn", DeclKind::Function),
        ("c_block_anon_var", DeclKind::Var),
        ("c_block_anon_friend", DeclKind::Function),
        ("cv", DeclKind::Var),
        ("cv_arr", DeclKind::Var),
        ("ic", DeclKind::Var),
        ("icx", DeclKind::Var),
        ("etc", DeclKind::Var),
        ("fh_plain", DeclKind::Function),
        ("fh_decl", DeclKind::Function),
        ("b_v", DeclKind::Var),
        ("b_cv", DeclKind::Var),
        ("b_f", DeclKind::Function),
        ("bh_v", DeclKind::Var),
        ("bl_v", DeclKind::Var),
        ("braceless_c", DeclKind::Var),
        ("braceless_ca", DeclKind::Var),
    ] {
        let ds = decls(ast, name, kind);
        assert!(!ds.is_empty(), "{name}");
        for decl in ds {
            let parent = keys.key(decl).expect(name).parent;
            if parent != Parent::CLinkage {
                errs.push(format!("{name} {decl:?}: {parent:?}, want Parent::CLinkage"));
            }
        }
    }
    for name in ["anon_static", "anon_const"] {
        let parent = keys.key(one(ast, name, DeclKind::Var)).expect(name).parent;
        if parent == Parent::CLinkage {
            errs.push(format!("{name}: wrongly Parent::CLinkage"));
        }
    }
    let fh = keys.key_id(one(ast, "FH", DeclKind::CXXRecord)).expect("FH");
    let ns_a = keys.key_id(ast.first(decls(ast, "A", DeclKind::Namespace)[0])).expect("A");
    let ns_b = keys.key_id(ast.first(decls(ast, "B", DeclKind::Namespace)[0])).expect("B");
    for (name, kind, want) in [
        ("fh_static_m", DeclKind::CXXMethod, Parent::Unit(fh)),
        ("fh_static_v", DeclKind::Var, Parent::Unit(fh)),
        ("ai_f_a", DeclKind::Function, Parent::Unit(ns_a)),
        ("ai_v_a", DeclKind::Var, Parent::Unit(ns_a)),
        ("ai_f_b", DeclKind::Function, Parent::Unit(ns_b)),
        ("ai_v_b", DeclKind::Var, Parent::Unit(ns_b)),
        ("A", DeclKind::Namespace, Parent::Root),
        ("B", DeclKind::Namespace, Parent::Root),
    ] {
        let decl = ast.first(decls(ast, name, kind)[0]);
        let parent = keys.key(decl).expect(name).parent;
        if parent != want {
            errs.push(format!("{name}: {parent:?}, want {want:?}"));
        }
    }
    for (name, kind) in [
        ("st_v", DeclKind::Var),
        ("st_f", DeclKind::Function),
        ("arr", DeclKind::Var),
        ("tarr", DeclKind::Var),
        ("cte", DeclKind::Var),
        ("NonFnS", DeclKind::CXXRecord),
        ("NonFnE", DeclKind::Enum),
        ("NonFnAlias", DeclKind::TypeAlias),
    ] {
        let mut seen = BTreeSet::new();
        let mut parents = Vec::new();
        for decl in decls(ast, name, kind) {
            let id = keys.key_id(decl).expect(name);
            if seen.insert(id) {
                parents.push((keys.key(decl).expect(name).parent, id));
            }
        }
        if parents.len() != 2
            || parents[0].0 != Parent::Unit(ns_a)
            || parents[1].0 != Parent::Unit(ns_b)
        {
            errs.push(format!("{name}: got {parents:?}, want distinct under A and B"));
        }
    }
    let sba = keys.key_id(ast.first(decls(ast, "SbA", DeclKind::Namespace)[0])).expect("SbA");
    let sbb = keys.key_id(ast.first(decls(ast, "SbB", DeclKind::Namespace)[0])).expect("SbB");
    let holders: Vec<DeclId> = of_kind(ast, DeclKind::Var)
        .into_iter()
        .filter(|&decl| ast.decls.is_decomposition(decl))
        .collect();
    assert_eq!(holders.len(), 2, "{holders:?}");
    if keys.key(holders[0]).expect("h0").parent != Parent::Unit(sba)
        || keys.key(holders[1]).expect("h1").parent != Parent::Unit(sbb)
        || keys.key_id(holders[0]) == keys.key_id(holders[1])
    {
        errs.push(format!("holders: {:?} {:?}", keys.key(holders[0]), keys.key(holders[1])));
    }
    errs
}

// WP-230: in a C translation unit, every external-linkage function and
// variable (file-scope `const` included) has C language linkage (`c_linkage`),
// while `static` declarations keep `Parent::Root` (clang 19 `nm`: `T c_fn`,
// `D c_var`, `R c_const`, `d c_static`, `t c_static_fn`).
#[test]
fn wp230_c_linkage_in_c_tu() {
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::hash::content_digest;
    use slip_model::{Command, FileRef, Language, Observer, Phase};

    let dir = case_scratch::Scratch::from_root(common::work_root, "wp230-c-tu").unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let src = "void c_fn(void) {}\n\
               int c_var = 1;\n\
               const int c_const = 2;\n\
               static int c_static = 3;\n\
               static void c_static_fn(void) {}\n";
    let main_path = dir.join("main.c");
    std::fs::write(&main_path, src).expect("write main.c");
    let real_dir = std::fs::canonicalize(&dir).expect("canon dir");
    let real_main = std::fs::canonicalize(&main_path).expect("canon main");
    let dir_bytes = real_dir.as_os_str().as_encoded_bytes().to_vec();
    let main_bytes = real_main.as_os_str().as_encoded_bytes().to_vec();
    let command = Command {
        directory: dir_bytes,
        argv: vec![b"clang".to_vec(), b"-std=c11".to_vec(), b"-c".to_vec(), main_bytes.clone()],
        env: Vec::new(),
    };
    let obs = Observer {
        id: command.observer_id(),
        command,
        language: Language::C,
        main: FileRef {
            path: main_bytes,
            size: src.len() as u64,
            content: content_digest(src.as_bytes()),
        },
        cost_hint: src.len() as u64,
        origins: Vec::new(),
    };
    let (_shard, errs) =
        parse_observer_with(&obs, Phase::Verify, 1, ParseOptions::default(), |u| {
            let ast = u.ast();
            let sm = u.sm();
            let paths: Vec<Vec<u8>> = sm
                .file_ids()
                .map(|f| u.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec))
                .collect();
            common::on_walk_stack(|| {
                let subj = |f: slip_kiln::kiln::source::FileId| {
                    paths.get(f.index()).cloned().unwrap_or_default()
                };
                let input = Input { ast, sm, subject_path: &subj, inclusions: None };
                let mut k = Keys::new(&input);
                let mut errs = Vec::new();
                for (name, kind, want) in [
                    ("c_fn", DeclKind::Function, Parent::CLinkage),
                    ("c_var", DeclKind::Var, Parent::CLinkage),
                    ("c_const", DeclKind::Var, Parent::CLinkage),
                    ("c_static", DeclKind::Var, Parent::Root),
                    ("c_static_fn", DeclKind::Function, Parent::Root),
                ] {
                    let d = one(ast, name, kind);
                    let p = k.key(d).expect(name).parent;
                    if p != want {
                        errs.push(format!("{name}: {p:?}, want {want:?}"));
                    }
                }
                errs
            })
        })
        .expect("parse_observer_with");
    let _ = std::fs::remove_dir_all(&dir);
    let errs = errs.expect("c tu parses");
    assert!(errs.is_empty(), "{errs:#?}");
}

// WP-219 T1: C language linkage, which puts a key under `c_linkage`, is
// Kiln's `Ast::language_linkage`, not a rule of the walk's. Each case is
// what clang 19 emits (`nm`): the two `const` arrays are internal
// (`_ZN1AL1tE`, `_ZN1BL1tE`), so two entities each under its namespace;
// the friend declared in a class inside `extern "C"`, the function first
// declared in an `extern "C"` context in an unnamed namespace, the
// `const volatile` and the `inline const` variable have C symbols (`f`,
// `g`, `cv`, `ic`). The walk's old rule keyed both arrays `c_linkage/t`
// (one key for two entities) and the four others under their namespaces.
//
// Fix round 1 (MF-1 of the review): Kiln follows a block-scope `extern`
// through classes and lambdas, not only functions, as clang does. clang
// 19 `nm` (and GCC 12) give `U bv`, `U lv3` and `U lcv`, unmangled, for
// the declaration in a member function of a class inside `extern "C"`,
// in a lambda there and in a local class's member function there; and
// for the variants `U nv` (a nested class's member), `U sv` (a `static`
// member function), `U cv2` (a constructor) and `U gv` (a generic
// lambda, instantiated). Inside `extern "C++"` within `extern "C"` (a
// class template's member, instantiated) it is `U _ZN2V63ctvE`, and
// without `extern "C"` `U _ZN2V73cxvE`: each under its namespace. The
// walk's old rule (through functions only) keyed the first seven under
// their namespaces (mutant M5).
#[test]
#[allow(clippy::many_single_char_names, reason = "the namespaces and entities of the source")]
fn wp219_t1_c_language_linkage_is_kilns() {
    let src = "namespace A { extern \"C\" { const int t[1] = {1}; } }\n\
               namespace B { extern \"C\" { const int t[1] = {2}; } }\n\
               extern \"C\" { namespace N { struct S { friend void f(S); }; } }\n\
               namespace N { void f(S) {} }\n\
               namespace { extern \"C\" void g() {} }\n\
               extern \"C\" { const volatile int cv = 1; inline const int ic = 2; }\n\
               extern \"C\" { namespace L { void h() { extern int le; } } }\n\
               namespace P { void h2() { extern int le2; void lf(); } }\n\
               extern \"C\" { namespace M { struct S { void m() { extern int bv; bv = 1; } }; } }\n\
               extern \"C\" { namespace LL { inline auto l = [] { extern int lv3; return lv3; }; } }\n\
               extern \"C\" { namespace CO { void outer() {\n\
                 struct L { void lm() { extern int lcv; lcv = 2; } }; L().lm(); } } }\n\
               extern \"C\" { namespace V1 { struct O { int i;\n\
                 struct I { int j; void m() { extern int nv; nv = 1; } }; }; } }\n\
               extern \"C\" { namespace V2 { struct S { static void sm() { extern int sv; sv = 1; } }; } }\n\
               extern \"C\" { namespace V4 { struct S { S() { extern int cv2; cv2 = 1; } }; inline S s4; } }\n\
               extern \"C\" { namespace V5 {\n\
                 inline auto g5 = [](auto x) { extern int gv; return gv + x; }; inline int u5 = g5(1); } }\n\
               extern \"C\" { namespace V6 { extern \"C++\" {\n\
                 template <class T> struct C { void m() { extern int ctv; ctv = 1; } }; }\n\
                 inline void u6() { C<int>().m(); } } }\n\
               namespace V7 { struct S { void m() { extern int cxv; cxv = 1; } }; }\n";
    let errs = snippet(src, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        let mut errs: Vec<String> = Vec::new();
        let a = ast.first(decls(ast, "A", DeclKind::Namespace)[0]);
        let b = ast.first(decls(ast, "B", DeclKind::Namespace)[0]);
        let t = written(ast, "t", DeclKind::Var);
        assert_eq!(t.len(), 2, "two arrays: {t:?}");
        let (ka, kb) = (k.key(t[0]).expect("A::t"), k.key(t[1]).expect("B::t"));
        if ka.parent != Parent::Unit(k.key_id(a).expect("A"))
            || kb.parent != Parent::Unit(k.key_id(b).expect("B"))
            || k.key_id(t[0]) == k.key_id(t[1])
        {
            errs.push(format!(
                "t: two internal arrays, one key each: {:?} {:?}",
                ka.parent, kb.parent
            ));
        }
        for (name, kind) in [
            ("f", DeclKind::Function),
            ("g", DeclKind::Function),
            ("cv", DeclKind::Var),
            ("ic", DeclKind::Var),
            ("le", DeclKind::Var),
            ("bv", DeclKind::Var),
            ("lv3", DeclKind::Var),
            ("lcv", DeclKind::Var),
            ("nv", DeclKind::Var),
            ("sv", DeclKind::Var),
            ("cv2", DeclKind::Var),
            ("gv", DeclKind::Var),
        ] {
            // Every declaration, an instantiation's copy (`gv`) included.
            let all = decls(ast, name, kind);
            assert!(!all.is_empty(), "{name}");
            for d in all {
                let parent = k.key(d).expect(name).parent;
                if parent != Parent::CLinkage {
                    errs.push(format!("{name} {d:?}: {parent:?}, not c_linkage"));
                }
            }
        }
        // An instantiation's copy of a block-scope `extern` is the same
        // entity as the pattern's: one key.
        for name in ["gv", "ctv"] {
            let all = decls(ast, name, DeclKind::Var);
            let ids: BTreeSet<_> = all.iter().map(|&d| k.key_id(d).ok()).collect();
            if all.len() < 2 || ids.len() != 1 {
                errs.push(format!("{name}: {} declarations, keys {ids:?}", all.len()));
            }
        }
        for (name, ns) in [("ctv", "V6"), ("cxv", "V7")] {
            let n = k.key_id(ast.first(decls(ast, ns, DeclKind::Namespace)[0])).expect(ns);
            for d in decls(ast, name, DeclKind::Var) {
                let parent = k.key(d).expect(name).parent;
                if parent != Parent::Unit(n) {
                    errs.push(format!("{name} {d:?}: {parent:?}, not {ns}"));
                }
            }
        }
        // T9: a block-scope `extern` variable or function declaration
        // (Kiln's `Ast::is_block_scope_extern`) is a member of its
        // namespace.
        let p = k.key_id(ast.first(decls(ast, "P", DeclKind::Namespace)[0])).expect("P");
        for (name, kind) in [("le2", DeclKind::Var), ("lf", DeclKind::Function)] {
            let parent = k.key(one(ast, name, kind)).expect(name).parent;
            if parent != Parent::Unit(p) {
                errs.push(format!("{name}: {parent:?}, not P"));
            }
        }
        // The whole walk keys them so as well, and finds no clash.
        let out = digest(input, &RuleTable::empty());
        let names: BTreeSet<String> = names(&out).into_values().collect();
        if !(names.contains("A::t") && names.contains("B::t")) {
            errs.push(format!("the walk's names: {names:?}"));
        }
        errs
    });
    assert!(errs.is_empty(), "{errs:#?}");
}

// WP-219 fix round 1 (N1 of the review, the coordinator's ruling): a
// structured-binding holder in an `extern "C"` context has C language
// linkage by Kiln's `Ast::language_linkage` ([dcl.link]/5), but its name
// is unique ([dcl.struct.bind]/1), and declarations with C language
// linkage are one entity only when they have the same name
// ([dcl.link]/7). So the holders in `A` and `B` are two entities, each
// keyed under its namespace by its binding list, never under
// `c_linkage`. GCC 12 emits `_ZN1ADC1p1qEE` and `_ZN1BDC1p1qEE`, and
// Kiln agrees. clang 19 emits one `_ZDC1p1qE` for both, a clang
// wrong-code bug (the program returns 6 where GCC and Kiln return 4).
// Before this round the walk (on `main` too, before A3) keyed both holders
// `c_linkage/[p, q]`: one key for two entities. The bindings `p` and `q`
// are not variables and have no linkage of their own; each is keyed
// under its own namespace, so `A::p` and `B::p` differ as well.
#[test]
fn wp219_c_linkage_binding_holders_are_two_entities() {
    let src = "struct Pair { int p, q; };\n\
               extern \"C\" { namespace A { auto [p, q] = Pair{1, 2}; }\n\
                 namespace B { auto [p, q] = Pair{3, 4}; } }\n\
               int use() { return A::p + B::q; }\n";
    let errs = snippet(src, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        let mut errs: Vec<String> = Vec::new();
        let holders: Vec<DeclId> = of_kind(ast, DeclKind::Var)
            .into_iter()
            .filter(|&d| ast.decls.is_decomposition(d))
            .collect();
        assert_eq!(holders.len(), 2, "two holders: {holders:?}");
        let ns = |k: &mut Keys<'_>, n: &str| {
            Parent::Unit(k.key_id(ast.first(decls(ast, n, DeclKind::Namespace)[0])).expect(n))
        };
        let (a, b) = (ns(&mut k, "A"), ns(&mut k, "B"));
        for (&h, want) in holders.iter().zip([a, b]) {
            let parent = k.key(h).expect("a holder's key").parent;
            if parent != want {
                errs.push(format!("holder {h:?}: {parent:?}, not {want:?}"));
            }
        }
        if k.key_id(holders[0]) == k.key_id(holders[1]) {
            errs.push("the two holders share one key".into());
        }
        for name in ["p", "q"] {
            let bs = written(ast, name, DeclKind::Binding);
            assert_eq!(bs.len(), 2, "{name}: {bs:?}");
            for (&d, want) in bs.iter().zip([a, b]) {
                let parent = k.key(d).expect(name).parent;
                if parent != want {
                    errs.push(format!("binding {name}: {parent:?}, not {want:?}"));
                }
            }
            if k.key_id(bs[0]) == k.key_id(bs[1]) {
                errs.push(format!("A::{name} and B::{name} share one key"));
            }
        }
        // The whole walk names them so, and finds no clash.
        let out = digest(input, &RuleTable::empty());
        let names: BTreeSet<String> = names(&out).into_values().collect();
        for n in ["A::[p, q]", "B::[p, q]", "A::p", "B::p", "A::q", "B::q"] {
            if !names.contains(n) {
                errs.push(format!("the walk does not name {n}: {names:?}"));
            }
        }
        errs
    });
    assert!(errs.is_empty(), "{errs:#?}");
}

// WP-219 T6: which explicit instantiation governs a member is Kiln's
// `Ast::governing_explicit_inst_kind`, which leaves out a member declared
// `exclude_from_explicit_instantiation` (libc++'s `_LIBCPP_HIDE_FROM_ABI`):
// `template struct X<int>;` neither instantiates nor suppresses it, so it
// stays an implicit instantiation and its unit is derived, as are the
// members of a member class so declared. The walk's old rule (the greater
// of the member's kind and its class's) made them declared.
#[test]
fn wp219_t6_excluded_member_stays_implicit() {
    let src = "#define HIDE __attribute__((exclude_from_explicit_instantiation))\n\
               template <class T> struct X {\n\
                 HIDE int hidden() { return 1; }\n\
                 int shown() { return 2; }\n\
                 struct HIDE M { int inner() { return 3; } };\n\
               };\n\
               template struct X<int>;\n\
               int use = X<int>().hidden() + X<int>::M().inner();\n";
    snippet(src, |input| {
        let ast = input.ast;
        let units = walk_units(input, &RuleTable::empty(), ReadOnly::NO_FILE, &[], &[], &[]);
        let derived = |name: &str| -> bool {
            let inst: Vec<DeclId> = decls(ast, name, DeclKind::CXXMethod)
                .into_iter()
                .filter(|&d| ast.member_spec_info(d).is_some())
                .map(|d| ast.first(d))
                .collect();
            assert_eq!(inst.len(), 1, "{name}: {inst:?}");
            let own: Vec<&WalkUnit> =
                units.iter().filter(|u| u.entity == inst[0] && !u.part).collect();
            assert_eq!(own.len(), 1, "{name}: {own:?}");
            own[0].derived
        };
        // (member, whether its unit is derived)
        let got: Vec<(&str, bool)> =
            ["shown", "hidden", "inner"].into_iter().map(|n| (n, derived(n))).collect();
        assert_eq!(got, [("shown", false), ("hidden", true), ("inner", true)]);
    });
}

// WP-219, former ledger row 55 (fixed at Kiln ad39b2f43 by WP-3954,
// `34d2bc029`): a member declared by an explicit instantiation declaration
// (`extern template`) and then by an explicit instantiation definition of its
// class is defined there (clang 19 emits both `_ZN1XIiE1fEv` and
// `_ZN1XIiE1gEv`), and Kiln's `governing_explicit_inst_kind` now reports
// `ExplicitInstantiationDefinition` for both `g` and `f`.
#[test]
fn wp219_row55_extern_member_then_class_definition_is_definition() {
    let src = "template <class T> struct X { int f() { return 1; } int g() { return 2; } };\n\
               extern template int X<int>::f();\n\
               template struct X<int>;\n";
    snippet(src, |input| {
        let ast = input.ast;
        let kind = |name: &str| {
            let inst: Vec<DeclId> = decls(ast, name, DeclKind::CXXMethod)
                .into_iter()
                .filter(|&d| ast.member_spec_info(d).is_some())
                .collect();
            assert!(!inst.is_empty(), "{name}");
            let mut kinds: Vec<_> =
                inst.iter().map(|&d| ast.governing_explicit_inst_kind(d)).collect();
            kinds.dedup();
            kinds
        };
        assert_eq!(kind("g"), [Some(SpecKind::ExplicitInstantiationDefinition)]);
        assert_eq!(kind("f"), [Some(SpecKind::ExplicitInstantiationDefinition)]);
    });
}

// WP-219 T2 (ledger row 51): the digest's visibility row reads only the
// namespaces around a declaration (`enclosing.rs` `namespace_visibility`),
// not the visibility clang merges from template arguments. Moving `T` out
// of a hidden namespace changes the symbol of `S<T>::f` (clang 19,
// `readelf -s`: `WEAK HIDDEN _ZN1SIN1h1TEE1fEv`, then `WEAK DEFAULT
// _ZN1SIN1p1TEE1fEv`). The move must not compare equal: `T`'s own unit,
// whose row holds the hidden namespace's visibility, differs, so the
// verification fails closed though no unit of `S<T>` holds the merge.
#[test]
fn wp219_t2_moving_out_of_a_hidden_namespace_differs() {
    let pre = "namespace __attribute__((visibility(\"hidden\"))) h { struct T {}; }\n\
               namespace p {}\n\
               template <class X> struct S { static int f() { return 1; } };\n\
               int use() { return S<h::T>::f(); }\n";
    let post = "namespace __attribute__((visibility(\"hidden\"))) h {}\n\
                namespace p { struct T {}; }\n\
                template <class X> struct S { static int f() { return 1; } };\n\
                int use() { return S<p::T>::f(); }\n";
    let (h, t_id, units, names) = snippet(pre, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        let h = k.key_id(ast.first(decls(ast, "h", DeclKind::Namespace)[0])).expect("h");
        let t = k.key_id(one(ast, "T", DeclKind::CXXRecord)).expect("T");
        let out = digest(input, &RuleTable::empty());
        (h, t, unit_digests(&out), names(&out))
    });
    let after = snippet(post, |input| {
        let ast = input.ast;
        let mut k = Keys::new(input);
        let p = k.key_id(ast.first(decls(ast, "p", DeclKind::Namespace)[0])).expect("p");
        let rule = Rule {
            parent: Parent::Unit(p),
            kind: KeyKind::Class,
            name: Name::Identifier(b"T".to_vec()),
            disc: None,
            to_parent: Parent::Unit(h),
            to_name: Name::Identifier(b"T".to_vec()),
        };
        let table = RuleTable::new(vec![rule]).expect("a rule table");
        unit_digests(&digest(input, &table))
    });
    let differ: BTreeSet<String> = units
        .iter()
        .filter(|(k, v)| after.get(k) != Some(v))
        .map(|(k, _)| names.get(k).cloned().unwrap_or_else(|| format!("{k}")))
        .collect();
    assert!(after.contains_key(&t_id), "the rule maps T back to its key");
    assert!(differ.contains("h::T"), "T's unit must differ: {differ:?}");
}

// WP-230 closing MF (bug class (b): test the fail-closed claim for Kiln's
// `record_extern_c` bugs reported during the survey).
// Flips when Kiln fixes record_extern_c (sent 12-01).
const WP230_EXTERN_C_ERROR_CASES: &[(&str, &str)] = &[
    (
        "k1",
        "extern \"C\" {\n\
           namespace A { __attribute__((internal_linkage)) void f() {} }\n\
           namespace B { __attribute__((internal_linkage)) void f() {} }\n\
         }\n\
         void k1_use() { A::f(); B::f(); }\n",
    ),
    (
        "k1_var",
        "extern \"C\" {\n\
           namespace A { __attribute__((internal_linkage)) int v = 1; }\n\
           namespace B { __attribute__((internal_linkage)) int v = 2; }\n\
         }\n\
         int k1v_use() { return A::v + B::v; }\n",
    ),
];

const WP230_EXTERN_C_COLLISION_CASES: &[(&str, &str, &str)] = &[
    (
        "k2",
        "namespace a { extern \"C\" { struct S { friend void cf(int); }; } }\n\
         namespace b { extern \"C\" void cf(int) {} }\n",
        "cf",
    ),
    (
        "k2_def_in_class",
        "namespace a { extern \"C\" { struct S { friend int cf2(int) { return 1; } }; } }\n\
         namespace b { extern \"C\" int cf2(int); }\n\
         int k2d_use() { return b::cf2(0); }\n",
        "cf2",
    ),
    (
        "k3",
        "namespace a { extern \"C\" { struct S { int m() { extern int cv; return cv; } }; } }\n\
         namespace b { extern \"C\" int cv = 1; }\n\
         int k3_use() { return a::S().m(); }\n",
        "cv",
    ),
    (
        "k3_fn",
        "namespace a { extern \"C\" { struct S { int m() { extern int cf3(); return cf3(); } }; } }\n\
         namespace b { extern \"C\" int cf3() { return 1; } }\n\
         int k3f_use() { return a::S().m(); }\n",
        "cf3",
    ),
    (
        "k3_plain_fn",
        "namespace a { extern \"C\" { inline int host() { extern int cv4; return cv4; } } }\n\
         namespace b { extern \"C\" int cv4 = 1; }\n\
         int k3p_use() { return a::host(); }\n",
        "cv4",
    ),
    (
        "p5_lv2",
        "extern \"C\" {\n\
           inline int p5_host() { auto l = [] { extern int p5_lv; return p5_lv; }; return l(); }\n\
           namespace n5 {\n\
             inline int p5_host2() { auto l = [] { extern int p5_lv2; return p5_lv2; }; return l(); }\n\
           }\n\
         }\n\
         int p5_lv = 1;\n\
         extern \"C\" int p5_lv2 = 2;\n\
         int p5_use() { return p5_host() + n5::p5_host2(); }\n",
        "p5_lv2",
    ),
    (
        "p9_anonblk",
        "namespace o9 { inline namespace v { extern \"C\" int p9_x; extern \"C\" int p9_f(); } }\n\
         extern \"C\" int p9_x = 1;\n\
         namespace q9 { extern \"C\" int p9_f() { return 2; } }\n\
         extern \"C\" { namespace { struct L9 { void m() { extern int p9_anonblk; p9_anonblk = 1; } }; } }\n\
         extern \"C\" int p9_anonblk = 3;\n\
         int p9_use() { L9().m(); return o9::p9_x + o9::p9_f(); }\n",
        "p9_anonblk",
    ),
];

#[test]
fn wp230_record_extern_c_fail_closed() {
    // Kiln WP-3921 (pin 7445c40de): internal-linkage functions and variables
    // inside `extern "C"` blocks no longer populate or match `Sema::extern_c`,
    // so both k1 and k1_var parse cleanly with zero errors and stay distinct
    // internal entities (no `Cause::Error` or `Cause::Collision`).
    for &(tag, src) in WP230_EXTERN_C_ERROR_CASES {
        let (causes, errors) = with_input(&[("main.cpp", src)], "c++20", &[], &[], None, |input| {
            let out = digest(input, &RuleTable::empty());
            out.causes.into_iter().map(|(_, c)| c).collect::<Vec<_>>()
        })
        .unwrap_or_else(|e| panic!("{tag}: parse harness failed: {e}"));
        assert_eq!(errors, 0, "{tag}: expected 0 errors after Kiln WP-3921");
        assert!(
            !causes.contains(&Cause::Error) && !causes.contains(&Cause::Collision),
            "{tag}: expected neither Cause::Error nor Cause::Collision, got {causes:?}"
        );
    }

    // Kiln WP-3922 (friends inside `extern "C"` blocks: k2, k2_def_in_class)
    // and WP-3923 (block-scope `extern` inside `extern "C"` blocks: k3, k3_fn,
    // k3_plain_fn, p5_lv2, p9_anonblk): all cross-namespace `extern "C"`
    // declarations now chain into a single entity with zero `Cause::Collision`.
    for &(tag, src, needle) in WP230_EXTERN_C_COLLISION_CASES {
        let collisions: Vec<String> = snippet(src, |input| {
            let out = digest(input, &RuleTable::empty());
            let map = names(&out);
            out.causes
                .iter()
                .filter(|(_, c)| *c == Cause::Collision)
                .map(|(k, _)| map.get(k).cloned().unwrap_or_else(|| format!("{k}")))
                .collect()
        });
        assert!(
            collisions.is_empty(),
            "{tag}: expected 0 Cause::Collision on `{needle}` after Kiln WP-3922/WP-3923, \
             got {collisions:?}"
        );
    }
}

/// WP-232 FR1 (R4(d) — kills mutant K1): `Keys::content_key_id` returns `Ok(id)` matching
/// `walk_units` for content-keyed (`Role::Content`) units (`UsingDirective`, `StaticAssert`,
/// `FileScopeAsm`), and returns `Err(NoKey::NotAUnit)` for every non-content declaration
/// (both named units like `Function`/`Record`/`Var` and non-units like `ParmVar`/`Namespace`).
#[test]
fn content_key_id_returns_key_for_content_and_not_a_unit_for_non_content() {
    let src = "namespace ext { struct E { int e; }; }\n\
               namespace legacy {\n\
               using namespace ext;\n\
               static_assert(sizeof(int) >= 2);\n\
               asm(\"\");\n\
               struct S { int x; };\n\
               int v = 1;\n\
               int f(int p) { return p + v; }\n\
               }\n";
    snippet(src, |input| {
        let ast = input.ast;
        let units = walk_units(input, &RuleTable::empty(), ReadOnly::NO_FILE, &[], &[], &[]);
        let unit_keys: BTreeSet<Digest> = units.iter().map(|u| u.key).collect();
        let mut k = Keys::new(input);
        for kind in [DeclKind::UsingDirective, DeclKind::StaticAssert, DeclKind::FileScopeAsm] {
            let ds = of_kind(ast, kind);
            assert_eq!(ds.len(), 1, "expected 1 {kind:?}");
            let d = ds[0];
            assert_eq!(k.key_id(d), Err(NoKey::ContentKeyed), "{kind:?}");
            let cid = k.content_key_id(d).unwrap_or_else(|e| panic!("{kind:?}: {e:?}"));
            assert!(unit_keys.contains(&cid), "{kind:?} content key {cid} missing from walk_units");
        }
        // Named units and non-units MUST return `NoKey::NotAUnit` from `content_key_id`.
        for d in [
            one(ast, "S", DeclKind::CXXRecord),
            one(ast, "v", DeclKind::Var),
            one(ast, "f", DeclKind::Function),
            one(ast, "p", DeclKind::ParmVar),
            one(ast, "legacy", DeclKind::Namespace),
        ] {
            assert_eq!(
                k.content_key_id(d),
                Err(NoKey::NotAUnit),
                "non-content decl {d:?} ({:?}) must return NotAUnit from content_key_id",
                ast.decls.get(d).kind()
            );
        }
    });
}

/// The keys that `Keys::directive_key` gives the using-directives of `src`, in their order.
fn directive_keys(src: &str) -> Vec<Digest> {
    snippet(src, |input| {
        let mut keyer = Keys::new(input);
        let directives = of_kind(input.ast, DeclKind::UsingDirective);
        directives
            .into_iter()
            .map(|d| keyer.directive_key(d).unwrap_or_else(|e| panic!("{e:?}")))
            .collect()
    })
}

/// WP-1076 (`spec/landed/migrate/WP-1076.md` §1): a using-directive in a block has no key of
/// its own. `Keys::directive_key` gives it one, of what it finds and of the unit that holds
/// it. At namespace scope the key is the unit's.
#[test]
fn wp1076_a_directive_in_a_block_has_a_key_of_its_holder_and_what_it_finds() {
    let src = "namespace a { namespace n {} } namespace b { namespace n {} }\n\
               using namespace a;\n\
               void f() { using namespace a; }\n\
               void g() { using namespace a; { using namespace b; } using namespace a; }\n\
               struct S { void m() { using namespace a; } };\n\
               void l() { auto c = [] { using namespace a; }; }\n\
               template <class T> void t() { using namespace a; }\n";
    let keys = directive_keys(src);
    let [file, plain, twice, other, again, method, lambda, template] = keys[..] else {
        panic!("{keys:?}")
    };
    assert_eq!(twice, again, "two equal directives of one function");
    let apart = BTreeSet::from([file, plain, twice, other, method, lambda, template]);
    assert_eq!(apart.len(), 7, "{keys:?}");
    snippet(src, |input| {
        let mut keyer = Keys::new(input);
        let directives = of_kind(input.ast, DeclKind::UsingDirective);
        assert_eq!(keyer.content_key_id(directives[0]), Ok(file));
        for &d in &directives[1..] {
            assert_eq!(keyer.content_key_id(d), Err(NoKey::NotAUnit));
        }
        assert_eq!(
            keyer.directive_key(one(input.ast, "f", DeclKind::Function)),
            Err(NoKey::NotAUnit)
        );
    });
}

/// WP-1076: the same text in a header. Two readers that find one namespace by it have one
/// key, whatever else they declare, and two that find two namespaces have two.
#[test]
fn wp1076_readers_that_find_two_namespaces_have_two_keys() {
    let header = "namespace a { inline void f() { using namespace n; } }\n";
    let key = |before: &str| {
        let keys = directive_keys(&format!("{before}\n{header}"));
        let [key] = keys[..] else { panic!("{keys:?}") };
        key
    };
    let far = key("namespace n {}");
    assert_eq!(far, key("int x; namespace n { int y; }"));
    assert_ne!(far, key("namespace n {} namespace a { namespace n {} }"));
}

/// WP-237 FR1 (F2; promoted from review-237 probe `zz_review237_class_explicit_inst_member_looks_own`):
/// Since Kiln WP-3954 (`34d2bc029`), a class-level explicit instantiation propagates
/// `ExplicitInstantiationDefinition` / `ExplicitInstantiationDeclaration` onto defined
/// non-template members' `member_spec_info`, so `Ast::governing_explicit_inst(m)` returns
/// `Some((first(m), _))` even when no member-level explicit instantiation was written.
/// Slip must therefore check `Ast::explicit_inst_qualifiers(d)` (WP-3721) to distinguish
/// a declaration's own written explicit instantiation from one propagated from its
/// enclosing class.
#[test]
fn wp237_fr1_class_explicit_inst_vs_own_explicit_inst_qualifiers() {
    use SpecKind::{
        ExplicitInstantiationDeclaration as Decl, ExplicitInstantiationDefinition as Def,
    };
    type Fact = (bool, Option<SpecKind>, usize);
    let facts = |src: &str, kind: DeclKind, name: &str| {
        let files = [("main.cpp", src)];
        let s = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra {
            args: &[],
            target: None,
            defines: &[],
            undefines: &[],
            subst_keys_off: false,
            odr_uses: false,
        };
        let (r, errors) = slip_kiln::snippet::parse_with_tables(&s, &extra, |p| {
            let ast = p.ast;
            let mut out: Vec<Fact> = decls(ast, name, kind)
                .into_iter()
                .filter(|&d| ast.member_spec_info(d).is_some())
                .map(|d| {
                    let g = ast.governing_explicit_inst(d);
                    (
                        g.is_some_and(|(x, _)| x == ast.first(d)),
                        g.map(|(_, k)| k),
                        ast.explicit_inst_qualifiers(d).count(),
                    )
                })
                .collect();
            out.sort_by_key(|x| format!("{x:?}"));
            out.dedup();
            (out, p.errors)
        })
        .unwrap();
        assert_eq!(errors, 0, "{src}");
        r
    };

    let base = "namespace n { template <class T> struct S { void f() {} };";
    let cases: [(&str, Vec<Fact>); 5] = [
        // Only the class is explicitly instantiated: no written member
        // instantiation, yet governing_explicit_inst says "its own".
        (" template struct S<short>; }", vec![(true, Some(Def), 0)]),
        (" extern template struct S<short>; }", vec![(true, Some(Decl), 0)]),
        // A written member explicit instantiation: one qualifier entry.
        (" template void S<short>::f(); }", vec![(true, Some(Def), 1)]),
        (
            " extern template struct S<short>; template void S<short>::f(); }",
            vec![(true, Some(Def), 1)],
        ),
        (
            " extern template void S<short>::f(); template struct S<short>; }",
            vec![(true, Some(Def), 1)],
        ),
    ];
    for (tail, want) in &cases {
        let src = format!("{base}{tail}");
        assert_eq!(&facts(&src, DeclKind::CXXMethod, "f"), want, "{tail}");
    }

    // Variant 1: nested class member under class-only vs own explicit instantiation.
    let nested_class_only = "namespace n { template <class T> struct S { struct In { void f() {} }; }; template struct S<short>; }";
    let nested_member_own = "namespace n { template <class T> struct S { struct In { void f() {} }; }; extern template struct S<short>; template void S<short>::In::f(); }";
    assert_eq!(facts(nested_class_only, DeclKind::CXXMethod, "f"), vec![(true, Some(Def), 0)]);
    assert_eq!(facts(nested_member_own, DeclKind::CXXMethod, "f"), vec![(true, Some(Def), 1)]);

    // Variant 2: static data member under class-only vs own explicit instantiation.
    let sdm_class_only = "namespace n { template <class T> struct S { static int v; }; template <class T> int S<T>::v = 0; template struct S<short>; }";
    let sdm_member_own = "namespace n { template <class T> struct S { static int v; }; template <class T> int S<T>::v = 0; extern template struct S<short>; template int S<short>::v; }";
    assert_eq!(facts(sdm_class_only, DeclKind::Var, "v"), vec![(true, Some(Def), 0)]);
    assert_eq!(facts(sdm_member_own, DeclKind::Var, "v"), vec![(true, Some(Def), 1)]);

    // Variant 3: member template is never covered by class-level explicit instantiation;
    // its own explicit instantiation records a qualifier entry.
    let mt_src = "namespace n { template <class T> struct S { template <class U> void mt(U) {} }; template struct S<short>; template void S<short>::mt(int); }";
    let files = [("main.cpp", mt_src)];
    let s = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra {
        args: &[],
        target: None,
        defines: &[],
        undefines: &[],
        subst_keys_off: false,
        odr_uses: false,
    };
    let mt_quals: Vec<usize> = slip_kiln::snippet::parse_with_tables(&s, &extra, |p| {
        assert_eq!(p.errors, 0);
        decls(p.ast, "mt", DeclKind::CXXMethod)
            .into_iter()
            .filter(|&d| p.ast.spec_info(d).is_some())
            .map(|d| p.ast.explicit_inst_qualifiers(d).count())
            .collect()
    })
    .unwrap();
    assert_eq!(mt_quals, vec![1]);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// `spec/verify.md` §7.4 `consequence` (WP-288): `derived_from_keys`
/// gives the derived keys Kiln's instantiation links reach from the
/// entities whose own unit is one of the keys: `derived(e)` of each. A key
/// of a derived unit names no entity, so it reaches nothing (a transform
/// cannot name derived keys into the label), and neither does a key of no
/// unit. Closures inside an instantiated function template are reached.
#[test]
fn wp288_derived_from_keys_reaches_only_from_declared_entities() {
    let src = "template <class T> T tf(T t) { return t; }\n\
               int a = tf(1);\n\
               long b = tf(2L);\n\
               template <class T> int each(T x) { auto l = [](int y) { return y; }; return l(1) + int(x); }\n\
               int c = each(2);\n\
               int plain() { return 1; }\n";
    snippet(src, |input| {
        let ast = input.ast;
        let out = digest(input, &RuleTable::empty());
        let names = names(&out);
        let mut keys = Keys::new(input);
        let tf = one(ast, "tf", DeclKind::FunctionTemplate);
        let each = one(ast, "each", DeclKind::FunctionTemplate);
        let tf_key = keys.unit_id(tf).unwrap();
        let each_key = keys.unit_id(each).unwrap();
        let plain_key = keys.unit_id(one(ast, "plain", DeclKind::Function)).unwrap();
        let from_tf = keys.derived(tf);
        assert!(!from_tf.is_empty());
        assert_eq!(keys.derived_from_keys(&[tf_key]), from_tf);
        let mut both = vec![tf_key, each_key, plain_key];
        both.sort();
        let reached = keys.derived_from_keys(&both);
        let mut union: Vec<Digest> = from_tf.iter().copied().chain(keys.derived(each)).collect();
        union.sort();
        union.dedup();
        assert_eq!(reached, union);
        let reached_names: Vec<&str> =
            reached.iter().filter_map(|k| names.get(k).map(String::as_str)).collect();
        assert!(reached_names.contains(&"each<int>(int)::<definition>"), "{reached_names:?}");
        // A derived key, or one of no unit, names no entity: nothing.
        let mut derived = from_tf.clone();
        derived.sort();
        assert_eq!(keys.derived_from_keys(&derived), Vec::<Digest>::new());
        assert_eq!(keys.derived_from_keys(&[plain_key]), Vec::<Digest>::new());
        assert_eq!(keys.derived_from_keys(&[]), Vec::<Digest>::new());
    });
}

/// `Keys::derived_from_keys` names a declared entity by a unit that is
/// neither derived nor a part. Every part unit the walk writes (resolved,
/// `default_argument`, operand, substitution) is in a derived group, so
/// `!u.part` adds nothing to `!u.derived` there: this holds that premise
/// on a snippet with each kind of part, and that a part's key, like any
/// derived key, reaches nothing.
#[test]
fn wp288_every_part_unit_is_derived() {
    let src = "template <class T> T tf(T t) { return t; }\n\
               int a = tf(1);\n\
               int da(int x = 3);\n\
               int b = da();\n\
               template <class T> struct box { T v; int f(int y = 2) { return y; } };\n\
               int c = box<int>().f();\n\
               template <class T> int each(T x) { auto l = [](int y) { return y; }; return l(1) + int(x); }\n\
               int e = each(2);\n";
    snippet(src, |input| {
        let empty = RuleTable::empty();
        let units = walk_units(input, &empty, ReadOnly::NO_FILE, &[], &[], &[]);
        let parts: Vec<&WalkUnit> = units.iter().filter(|u| u.part).collect();
        assert!(!parts.is_empty(), "{units:?}");
        assert!(parts.iter().all(|u| u.derived), "{parts:?}");
        let mut keys = Keys::new(input);
        for u in parts {
            assert_eq!(keys.derived_from_keys(&[u.key]), Vec::<Digest>::new(), "{u:?}");
        }
    });
}
