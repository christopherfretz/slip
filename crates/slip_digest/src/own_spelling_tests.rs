//! Tests of `own_spelling.rs` (WP-041): what a unit's own spellings hold
//! beyond their profiles.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use slip_kiln::kiln::ast::decl::{DeclKind, FriendTarget};
use slip_kiln::kiln::ast::friend_form::{FriendEntity, FriendFormFlags};
use slip_kiln::kiln::ast::types::TypeView;
use slip_kiln::kiln::ast::{DeclId, ExprId};
use slip_model::Digest;
use slip_model::keys::RuleTable;

use super::{CONTENT_LIST_NAMES, DIRECT, Fact, LISTS, NO_LIST};
use crate::expr_profile::RAISED;
use crate::expr_profile::tests::{each_input, test_dirs};
use crate::stream::Stream;
use crate::walk::Walk;
use crate::{Cause, Input};

/// One unit of a digest: its key, digest and causes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct U {
    key: Digest,
    digest: Digest,
    causes: Vec<Cause>,
}

/// Every unit of `input`'s digest by name.
fn units_of(input: &Input<'_>) -> BTreeMap<String, U> {
    let rules = RuleTable::empty();
    let o = crate::digest(
        input,
        &crate::Options {
            rules: &rules,
            read_only: crate::ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: crate::Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
            symbols: false,
        },
    );
    let mut digests = BTreeMap::new();
    for g in &o.digests.groups {
        for u in g.units.iter().flatten() {
            digests.insert(u.key, u.digest);
        }
    }
    o.names
        .iter()
        .map(|(k, n)| {
            let causes = o.causes.iter().filter(|(c, _)| c == k).map(|(_, c)| *c).collect();
            (n.clone(), U { key: *k, digest: digests[k], causes })
        })
        .collect()
}

/// Every unit of the digest of `src` (C++26) by name.
fn units(src: &str) -> BTreeMap<String, U> {
    let files = [("main.cpp", src)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++26",
    };
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{src}\n{}", p.diagnostics);
        let path = |_| Vec::new();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        units_of(&input)
    })
    .expect("the snippet parses")
}

/// What every shape may use: two `f`, so each spelling finds both.
const PRELUDE: &str = "int f(int);\nlong f(long);\nstruct X {};\n\
    X operator+(X, X);\n\
    template<unsigned long N> struct Z {};\n\
    template<class T, unsigned long N> struct Y1;\n\
    template<class T, unsigned long N> struct Y2;\n";

/// The shapes of rule 2 and the three sites, each a declaration named
/// `@` (`g` or `h`, two entities with one profile and one found set).
const SHAPES: &[(&str, &str)] = &[
    ("trailing-decltype", "template<class T> auto @(T t) -> decltype(f(t));\n"),
    ("array-bound", "template<class T> void @(T t, char (*p)[sizeof(f(T()))]);\n"),
    ("noexcept", "template<class T> void @(T t, void (*p)() noexcept(noexcept(f(T()))));\n"),
    ("nttp-argument", "template<class T> void @(T t, Z<sizeof(f(T()))> z);\n"),
    ("default-argument", "template<class T, class U = decltype(f(T()))> struct @;\n"),
    ("base", "template<class T> struct @ : Z<sizeof(f(T()))> {};\n"),
    ("variable-template", "template<class T> extern decltype(f(T())) @;\n"),
    ("requires", "template<class T> requires (sizeof(f(T())) > 1) void @(T t);\n"),
    ("operator", "template<class T> auto @(T t) -> decltype(t + t);\n"),
    ("fold", "template<class... T> auto @(T... t) -> decltype((t + ...));\n"),
    (
        "member-initialiser",
        "template<class T> struct @ { static constexpr int v = sizeof(Z<sizeof(f(T()))>); };\n",
    ),
    ("alias-template", "template<class T> using @ = decltype(f(T()));\n"),
];

/// Order independence (the reason the mark exists): the same two
/// declarations in the other order give the same digests.
#[test]
fn the_order_of_two_spellings_changes_no_digest() {
    for (label, shape) in SHAPES {
        let g = shape.replace('@', "g");
        let h = shape.replace('@', "h");
        let one = units(&format!("{PRELUDE}{g}{h}"));
        let other = units(&format!("{PRELUDE}{h}{g}"));
        assert_eq!(one, other, "{label}");
        for (n, u) in &one {
            assert!(
                !u.causes
                    .iter()
                    .any(|c| matches!(c, Cause::Unaccounted(w) if w.starts_with("spelling/"))),
                "{label}: {n} {:?}",
                u.causes
            );
        }
    }
}

/// The partial specialisation's site: two partial specialisations of two
/// templates in both orders.
#[test]
fn the_order_of_two_partial_specialisations_changes_no_digest() {
    let a = "template<class T> struct Y1<T, sizeof(f(T()))> {};\n";
    let b = "template<class T> struct Y2<T, sizeof(f(T()))> {};\n";
    assert_eq!(units(&format!("{PRELUDE}{a}{b}")), units(&format!("{PRELUDE}{b}{a}")));
}

/// Decision 1: the set is a set: lookup order and duplicates are not in
/// the bytes.
#[test]
fn the_set_is_written_sorted_and_without_duplicates() {
    crate::decl_func::tests::with_walk("int f(int);\nlong f(long);\n", |w| {
        let fs = crate::decl_func::tests::named(w, "f", DeclKind::Function);
        assert_eq!(fs.len(), 2);
        let bytes = |w: &mut Walk<'_>, f: Fact| {
            let mut s = Stream::new();
            w.unit.facts = vec![f];
            w.unit.facts_due = true;
            super::write_unit_list(w, &mut s);
            s.as_bytes().to_vec()
        };
        let dummy = ExprId::new(1);
        let one = bytes(w, Fact::Found(dummy, vec![fs[0], fs[1]], false));
        let other = bytes(w, Fact::Found(dummy, vec![fs[1], fs[0], fs[1]], false));
        assert_eq!(one, other);
        let fewer = bytes(w, Fact::Found(dummy, vec![fs[1]], false));
        assert_ne!(one, fewer);
        // The kind tag is in the bytes: a found set and an operator set
        // of the same declarations differ.
        assert_ne!(one, bytes(w, Fact::Oper(dummy, vec![fs[0], fs[1]], false)));
        // A list that is not due writes nothing.
        let mut s = Stream::new();
        w.unit.facts = vec![Fact::Found(dummy, Vec::new(), false)];
        w.unit.facts_due = false;
        super::write_unit_list(w, &mut s);
        assert!(s.as_bytes().is_empty());
    });
}

/// Whether `name` is the display name of a content-keyed unit
/// (`spec/digest.md` §3.3; `names::content_word`).
fn is_content_keyed_name(name: &str) -> bool {
    const TAGS: &[&str] = &[
        "<static_assert>",
        "<friend ",
        "<asm>",
        "<using_directive ",
        "<using_enum ",
        "<consteval_block>",
        "<template_param_object>",
    ];
    TAGS.iter().any(|tag| name.contains(tag))
}

/// Every pair-test side that parses.
fn each_pair_input(mut f: impl FnMut(&Path, &Input<'_>)) {
    let mut dirs = Vec::new();
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for root in ["differ", "equal", "demand", "indeterminate"] {
        test_dirs(&tests.join(root), &mut dirs);
    }
    for dir in &dirs {
        each_input(dir, |input| f(dir, input));
    }
}

/// Whether `expect` marks the pair `# pending` and has a `# needs:` line
/// naming `cause` as a whole token (bounded by characters outside
/// `[A-Za-z0-9/_-]`, so `spelling/foo` does not match `spelling/foo-bar`).
fn pending_names_cause(expect: &str, cause: &str) -> bool {
    if !expect.lines().any(|l| l.trim() == "# pending") {
        return false;
    }
    let is_token = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-');
    expect.lines().any(|line| {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("# needs:") {
            return false;
        }
        let bytes = trimmed.as_bytes();
        let mut start = 0;
        while let Some(rel) = trimmed[start..].find(cause) {
            let at = start + rel;
            let end = at + cause.len();
            let left_ok = at == 0 || !is_token(bytes[at - 1]);
            let right_ok = end == bytes.len() || !is_token(bytes[end]);
            if left_ok && right_ok {
                return true;
            }
            start = at + 1;
        }
        false
    })
}

/// Decision 2: a list changes only the units that write one, and a unit
/// writes one only when its own spellings hold a non-empty set: over the
/// whole pair-test corpus, the units whose digest a list changes are as
/// many as the lists written. No unit is `Unaccounted("spelling/...")`
/// beyond the ones counted here (rule 5).
#[test]
fn a_list_changes_only_the_units_that_write_one() {
    let mut lists = 0;
    let mut changed = 0;
    let mut sites: BTreeMap<String, Vec<String>> = BTreeMap::new();
    each_pair_input(|dir, input| {
        NO_LIST.with(|c| c.set(true));
        let without = units_of(input);
        NO_LIST.with(|c| c.set(false));
        LISTS.with(|c| c.set(0));
        CONTENT_LIST_NAMES.with(|s| s.borrow_mut().clear());
        let with = units_of(input);
        let written = LISTS.with(std::cell::Cell::get);
        let content_listed = CONTENT_LIST_NAMES.with(|s| std::mem::take(&mut *s.borrow_mut()));
        let n = with
            .iter()
            .filter(|(name, u)| without.get(*name).is_some_and(|v| v.digest != u.digest))
            .count();
        // A content-keyed unit's key is its digest (`spec/digest.md`
        // §3.3): its list moves it, and the units that hold the key
        // change with it. No other key moves.
        // An operand unit's key holds its parent's (WP-156), so it moves
        // with a content-keyed parent.
        let moved: BTreeSet<String> = with
            .iter()
            .filter(|(name, u)| without.get(*name).is_none_or(|v| v.key != u.key))
            .map(|(name, _)| name.clone())
            .filter(|name| {
                !name.strip_suffix("::<operands>").is_some_and(|p| content_listed.contains(p))
            })
            .collect();
        assert_eq!(with.len(), without.len(), "{}", dir.display());
        assert_eq!(
            moved,
            content_listed,
            "{}: moved keys must be exactly the content units that wrote a list",
            dir.display()
        );
        assert!(
            moved.iter().all(|m| is_content_keyed_name(m)),
            "{}: a key moved: {moved:?}",
            dir.display()
        );
        if moved.is_empty() {
            assert_eq!(n, written, "{}: {n} units changed, {written} lists", dir.display());
        } else {
            assert!(n >= written, "{}: {n} units changed, {written} lists", dir.display());
        }
        lists += written;
        changed += n;
        // A pair `# pending` on Kiln is one whose expectation waits for
        // it: only the exact `spelling/*` cause its `# needs:` line names
        // is skipped, never an unrelated `spelling/*` cause (WP-126 item 3).
        let expect = std::fs::read_to_string(dir.join("expect.txt")).unwrap_or_default();
        for (name, u) in &with {
            for c in &u.causes {
                if let Cause::Unaccounted(w) = c
                    && w.starts_with("spelling/")
                    && !pending_names_cause(&expect, w)
                {
                    sites.entry((*w).to_owned()).or_default().push(format!(
                        "{} {name}",
                        dir.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap_or(dir).display()
                    ));
                }
            }
        }
    });
    eprintln!("{lists} lists, {changed} units changed; rule 5: {sites:#?}");
    assert!(lists > 10, "{lists} lists over the corpus");
    // Rule 5 and its kin end only in `indeterminate/` tests, one at least
    // per site a source reaches (the landed file's table).
    let stray: Vec<&String> =
        sites.values().flatten().filter(|u| !u.starts_with("tests/indeterminate/")).collect();
    assert!(
        stray.is_empty(),
        "units Unaccounted(\"spelling/...\") outside indeterminate/: {stray:#?}"
    );
    for site in REACHED {
        assert!(sites.contains_key(*site), "no pair test reaches {site}");
    }
}

/// Rule 6: `Walk::left_out` is raised at exactly the expressions where the
/// reading yields a non-empty set, on every pair-test snippet: for each
/// expression, walked in profile mode (outside a type) and read
/// (`own_spelling::expr`, outside a type), the same expressions.
#[test]
fn left_out_is_raised_where_the_list_has_an_entry() {
    let mut met = 0usize;
    let mut raised_total = 0usize;
    let mut bad = Vec::new();
    each_pair_input(|dir, input| {
        let rules = RuleTable::empty();
        let mut w = Walk::new(input, &rules);
        for i in 1..=w.ast.exprs.len() {
            let Some(e) = u32::try_from(i).ok().and_then(ExprId::try_new) else { continue };
            RAISED.with(|r| r.borrow_mut().clear());
            // Raised outside a type and outside a key the walk computes
            // on the way (a specialisation's): `type_nesting + in_key == 1`.
            w.in_key += 1;
            crate::expr_dep::profile_expr(&mut w, &mut Stream::new(), e);
            w.in_key -= 1;
            let mut raised: Vec<ExprId> = RAISED
                .with(|r| r.borrow().iter().filter(|(_, n)| *n == 1).map(|(e, _)| *e).collect());
            DIRECT.with(|d| d.borrow_mut().clear());
            let saved = w.take_unit();
            super::expr(&mut w, &mut Stream::new(), e, super::Ctx::Known(false));
            w.unit = saved;
            let mut read: Vec<ExprId> = DIRECT.with(|d| d.borrow().clone());
            raised.sort_unstable();
            read.sort_unstable();
            met += 1;
            raised_total += raised.len();
            if raised != read {
                bad.push(format!("{} {e:?}: raised {raised:?}, read {read:?}", dir.display()));
            }
        }
    });
    eprintln!("{met} expressions, {raised_total} raises");
    assert!(raised_total > 10, "{raised_total} raises");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Decision 4: a member template of an instantiation (`A<int>`) has a
/// written type Kiln made by substitution. Its expressions are its own: a
/// dependent expression is rebuilt (`Substituter::needs_rebuild`,
/// `kiln_sema/src/templ/subst/exprs.rs:30`, is true for every
/// instantiation-dependent one, whatever the depth of the parameter it
/// names), a fresh `ExprId` per substitution, and the rebuilt unresolved
/// name keeps the pattern's found set (`Substituter::callee`,
/// `exprs.rs:2341`, `unresolved_decls`), the set lookup found at the
/// definition, which is the member's meaning. So rule 2 applies as it
/// stands: `f(long)`, declared after the definition, is in neither set.
#[test]
fn an_instantiated_member_reads_the_patterns_found_set() {
    let src = "int f(int);\n\
               template<class T> struct A { template<class U> auto m(U u) -> decltype(f(u)); \
               template<class U> auto n(U u) -> decltype(f(u, T())); };\n\
               long f(long);\n\
               template struct A<int>;\n";
    crate::decl_func::tests::with_walk(src, |w| {
        let ret_expr = |w: &Walk<'_>, d: DeclId| -> ExprId {
            let q = w.ast.decls.get(d).ty().expect("a type");
            let TypeView::Function(p) = w.ast.types.view(q.ty()) else { panic!("a function") };
            let mut r = p.ret();
            loop {
                match w.ast.types.view(r.ty()) {
                    TypeView::Decltype { expr, underlying: _ } => return expr,
                    TypeView::Paren(x) => r = x,
                    v => panic!("{v:?}"),
                }
            }
        };
        let found = |w: &Walk<'_>, e: ExprId| -> usize {
            let n = w.ast.exprs.get(e);
            let callee = ExprId::try_new(n.a()).expect("a callee");
            let mut c = callee;
            while w.ast.exprs.get(c).kind()
                != slip_kiln::kiln::ast::expr::ExprKind::UnresolvedLookupExpr
            {
                c = ExprId::try_new(w.ast.exprs.get(c).a()).expect("a child");
            }
            slip_kiln::kiln::ast::ListId::try_new(w.ast.exprs.get(c).b())
                .map_or(0, |l| w.ast.lists.iter::<DeclId>(l).count())
        };
        for name in ["m", "n"] {
            let ds = crate::decl_func::tests::named(w, name, DeclKind::CXXMethod);
            assert_eq!(ds.len(), 2, "{name}: the pattern and the member of A<int>");
            let (a, b) = (ret_expr(w, ds[0]), ret_expr(w, ds[1]));
            assert_ne!(a, b, "{name}: a fresh expression per substitution");
            assert_eq!(found(w, a), 1, "{name}: f(int) alone, at the definition");
            assert_eq!(found(w, b), 1, "{name}: the instantiation keeps the set");
        }
    });
}

/// Rule 4 with a cause (N3): an alias whose own aliased type as written
/// is indeterminate (a dependent `_BitInt` width inside an
/// instantiation-dependent argument: rule 7's profile) is an `Alias`
/// entry of its user, whose own type holds only the argument's value.
#[test]
fn an_alias_whose_spelling_is_indeterminate_is_listed() {
    let src = format!(
        "{PRELUDE}template<class T> using R = Z<sizeof(sizeof(_BitInt(sizeof(f(T())) * 8)))>;\n\
         template<class T> void u(R<T> r);\n"
    );
    crate::decl_func::tests::with_walk(&src, |w| {
        let alias_r = crate::decl_func::tests::named(w, "R", DeclKind::TypeAliasTemplate)[0];
        let pattern = w.ast.template_info(alias_r).and_then(|i| i.pattern).expect("R's pattern");
        let under = w.ast.decls.typedef(pattern).expect("R").underlying;
        w.unit = crate::walk::UnitState::default();
        let mut s = Stream::new();
        super::left_out_of_type(w, &mut s, under, None);
        assert_eq!(s.cause(), Some(Cause::Unaccounted("spelling/bit-int")));
        let d = crate::decl_func::tests::named(w, "u", DeclKind::Function)[0];
        let q = w.ast.decls.get(d).ty().expect("a type");
        w.unit = crate::walk::UnitState::default();
        w.alias_due.clear();
        super::left_out_of_type(w, &mut Stream::new(), q, None);
        assert_eq!(w.unit.facts, vec![Fact::Alias(w.ast.first(pattern))]);
        assert!(w.unit.facts_due);
    });
}

/// WP-138: a fold over `+` inside an alias template's own spelling
/// (rule 7's profile) is determinate and records its `oper_lookups` set
/// as `Fact::Oper`, so its user lists `Fact::Alias`.
#[test]
fn a_fold_in_an_alias_holds_its_oper_set_and_is_determinate() {
    let src = format!(
        "{PRELUDE}template<class... T> using R = Z<sizeof(sizeof((T() + ...)))>;\n\
         template<class... T> void u(R<T...> r);\n"
    );
    crate::decl_func::tests::with_walk(&src, |w| {
        let alias_r = crate::decl_func::tests::named(w, "R", DeclKind::TypeAliasTemplate)[0];
        let pattern = w.ast.template_info(alias_r).and_then(|i| i.pattern).expect("R's pattern");
        let under = w.ast.decls.typedef(pattern).expect("R").underlying;
        w.unit = crate::walk::UnitState::default();
        let mut s = Stream::new();
        super::left_out_of_type(w, &mut s, under, None);
        assert_eq!(s.cause(), None);
        assert!(
            w.unit.facts.iter().any(|f| matches!(f, Fact::Oper(_, ds, _) if !ds.is_empty())),
            "{:?}",
            w.unit.facts
        );
        let d = crate::decl_func::tests::named(w, "u", DeclKind::Function)[0];
        let q = w.ast.decls.get(d).ty().expect("a type");
        w.unit = crate::walk::UnitState::default();
        w.alias_due.clear();
        super::left_out_of_type(w, &mut Stream::new(), q, None);
        assert_eq!(w.unit.facts, vec![Fact::Alias(w.ast.first(pattern))]);
        assert!(w.unit.facts_due);
    });
}

/// Rule 4: an alias whose own spelling makes no list due but carries a
/// cause (a canonical operand, rule 5) is an `Alias` entry too: its
/// user is determinate, and the alias's unit is the indeterminate one.
#[test]
fn an_alias_whose_only_spelling_is_a_cause_is_listed() {
    let src = format!(
        "{PRELUDE}template<class T> using R = _BitInt(sizeof(f(T())) * 8);\n\
         template<class T> void u(T, R<T> r);\n"
    );
    crate::decl_func::tests::with_walk(&src, |w| {
        let alias_r = crate::decl_func::tests::named(w, "R", DeclKind::TypeAliasTemplate)[0];
        let pattern = w.ast.template_info(alias_r).and_then(|i| i.pattern).expect("R's pattern");
        let under = w.ast.decls.typedef(pattern).expect("R").underlying;
        w.unit = crate::walk::UnitState::default();
        let mut s = Stream::new();
        super::left_out_of_type(w, &mut s, under, None);
        // A dependent `_BitInt` is held canonical (rule 5). Until WP-163 the
        // alias was `void (*)(decltype(f(T())) [2])`, whose adjusted array
        // parameter Kiln keeps as declared since WP-2720.
        assert_eq!(s.cause(), Some(Cause::Unaccounted("spelling/bit-int")));
        assert!(!w.unit.facts_due, "{:?}", w.unit.facts);
        let d = crate::decl_func::tests::named(w, "u", DeclKind::Function)[0];
        let q = w.ast.decls.get(d).ty().expect("a type");
        w.unit = crate::walk::UnitState::default();
        w.alias_due.clear();
        let mut s = Stream::new();
        super::left_out_of_type(w, &mut s, q, None);
        assert_eq!(w.unit.facts, vec![Fact::Alias(w.ast.first(pattern))]);
        assert_eq!(s.cause(), None);
    });
}

/// Rule 12 (WP-163 fix round 1): a dependent template-id written with an
/// expression argument that Kiln's canonical type holds converted (Kiln
/// WP-3321, `It<T, n::k>` is `It<T, 0>`). The written type reads the
/// expression (no cause); the canonical type, which holds no written
/// argument, makes the unit indeterminate under `CONVERTED_ARGUMENT`
/// rather than equal to one naming another entity of the same value.
#[test]
fn a_converted_argument_with_no_written_form_is_a_cause() {
    let src = "namespace n { constexpr int k = 0; }\n\
               template<class, int> struct It {};\n\
               template<class T> struct M { It<T, n::k>* p; };\n";
    crate::decl_func::tests::with_walk(src, |w| {
        let p = crate::decl_func::tests::named(w, "p", DeclKind::Field)[0];
        let q = w.ast.decls.get(p).ty().expect("a type");
        w.unit = crate::walk::UnitState::default();
        let mut s = Stream::new();
        super::left_out_of_type(w, &mut s, q, None);
        assert_eq!(s.cause(), None);
        assert!(w.unit.facts.iter().any(|f| matches!(f, Fact::Profile(_))), "{:?}", w.unit.facts);
        let canonical = w.ast.types.canonical(q);
        w.unit = crate::walk::UnitState::default();
        let mut s = Stream::new();
        super::left_out_of_type(w, &mut s, canonical, None);
        assert_eq!(s.cause(), Some(super::CONVERTED_ARGUMENT));
    });
}

/// Rule 12's check for a converted value looks inside a pack (WP-163 fix
/// round 2): Kiln converts no dependent pack's arguments today, but a
/// specialisation's own list holds its pack converted (`V<int, 1, 2>`:
/// a pack of two values), which `holds_value` must see.
#[test]
fn a_converted_value_inside_a_pack_is_seen() {
    use slip_kiln::kiln::ast::types::ArgView;
    let src = "template<class, int...> struct V {};\n\
               V<int, 1, 2> v;\n";
    crate::decl_func::tests::with_walk(src, |w| {
        let v = crate::decl_func::tests::named(w, "v", DeclKind::Var)[0];
        let q = w.ast.decls.get(v).ty().expect("a type");
        let TypeView::Record(r) = w.ast.types.view(w.ast.types.canonical(q).ty()) else {
            panic!("a record");
        };
        let (_, info) = w.ast.spec_info(r).expect("a specialisation");
        let l = info.args;
        assert!(w.ast.types.args(l).iter().any(|a| matches!(a.view(), ArgView::Pack(_))));
        assert!(!w.ast.types.args(l).iter().any(|a| matches!(a.view(), ArgView::Value { .. })));
        assert!(super::holds_value(w, l));
    });
}

/// Rule 4: a use through an alias writes the alias's `Ref`, not its set:
/// adding a declaration the alias finds changes the alias's unit and not
/// its user's.
#[test]
fn an_alias_holds_its_set_and_its_user_the_ref() {
    let head = "int f(int);\n";
    let alias = "template<class T> using R = decltype(f(T()));\n";
    let user = "template<class T> void u(T t, R<T> r);\n";
    let more = "long f(long);\n";
    let a = units(&format!("{head}{alias}{more}{user}"));
    let b = units(&format!("{head}{more}{alias}{user}"));
    let changed: Vec<&String> = a
        .iter()
        .filter(|(n, u)| b.get(*n).is_some_and(|v| v.digest != u.digest))
        .map(|(n, _)| n)
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert!(changed[0].starts_with('R'), "{changed:?}");
}

/// The sites of rule 5 (and its kin) a pair test in `indeterminate/_/`
/// ends at (`a_list_changes_only_the_units_that_write_one`); the landed
/// file names the test of each.
const REACHED: &[&str] = &[
    "spelling/decltype",
    // Not `spelling/array-bound`, `noexcept`, `arg`, `vector-size`,
    // `addr-space` or `pack-index`: their pair tests (`spelling-site-*`)
    // are `differ` pairs since WP-163. Kiln WP-2720 keeps a parameter's
    // declared array type (`TypeView::Decayed`), whose written operand
    // rule 2 reads, so these sites are no longer reached through the
    // adjusted pointer. They are unreachable through the digest at this
    // pin: `a_marked_canonical_operand_is_unaccounted` meets all six
    // through a canonical type.
    "spelling/bit-int",
    "spelling/profile",
    "spelling/conversion-name",
    // Not `spelling/fold-operator`: removed by WP-138 (Kiln WP-2625 records
    // the fold's definition-context operator set in `oper_lookups`).
    "spelling/full",
    "spelling/using-enum",
    "spelling/pseudo-destructor-qualifier",
    // WP-4668 and WP-4715 retain the written type in the source pairs.
    // `wp325_missing_written_destructor_type_refuses_its_operand_unit`
    // exercises the fallback by withholding that single record.
    // Not `spelling/friend-name`: WP-126 reads `Ast::friend_form` (Kiln
    // WP-3164), so `spelling/friend-name` is reached only for
    // `FriendFormAnswer::NotCarried` from a module image, which the snippet
    // front end cannot import yet (tested directly in `friend_form_not_carried_is_indeterminate`).
    "spelling/specialisation-arguments",
];

/// The sources tried for rule 5 through the digest, aimed at a caller
/// that holds only a canonical type, and the `spelling/` causes each
/// reaches; the first thirteen are those of the first round, the rest aim
/// at the sites no pair test reaches (`typeof`, `deduced`, `subst-pack`,
/// `full`). The landed file counts them.
const RULE_5_TRIED: &[(&str, &[&str])] = &[
    ("template<class T> struct S { S(T, char(*)[sizeof(f(T()))]); };\nS s(1, nullptr);\n", &[]),
    ("template<class T> struct S { operator decltype(f(T()))(); };\n", &[]),
    ("template<class T> void k(T t) { using V = decltype(f(t)); V* p; }\n", &[]),
    ("template<class T> void k(T t) { auto p = (char(*)[sizeof(f(T()))])nullptr; }\n", &[]),
    (
        "template<class T> struct B { B(decltype(f(T()))); };\n\
         template<class T> struct D : B<T> { using B<T>::B; };\n",
        &[],
    ),
    (
        "template<class T> struct S { template<class U> auto m(U u) -> decltype(f(u)); };\n\
         template struct S<int>;\n",
        &[],
    ),
    (
        "template<class T> auto g(T t) -> decltype(f(t));\n\
         template<class T> void k(T t) { g(t); decltype(g(t)) *p; }\n",
        &[],
    ),
    ("template<class T> struct S { static constexpr auto v = sizeof(f(T())); char a[v]; };\n", &[]),
    (
        "template<class T> auto g(T t) -> decltype(f(t));\n\
         template<class T> struct S { decltype(g(T())) m; };\n",
        &[],
    ),
    (
        "template<class T> constexpr auto v = sizeof(f(T()));\n\
         template<class T> struct S { char a[v<T>]; };\n",
        &[],
    ),
    ("template<class T> auto g(T t) { return Z<sizeof(f(t))>(); }\n", &[]),
    (
        "template<class T, unsigned long N = sizeof(f(T()))> struct Q {};\n\
         template<class T> void k(Q<T>);\n",
        &[],
    ),
    (
        "template<class T> struct S { void m(char(*)[sizeof(f(T()))]); };\n\
         template<class T> void S<T>::m(char(*)[sizeof(f(T()))]) {}\n",
        &[],
    ),
    // typeof
    ("template<class T> void k(T, void (*)(__typeof__(f(T())) [2]));\n", &[]),
    ("template<class T> void k(T, void (*)(__typeof__(f(T())) [2][3]));\n", &[]),
    ("template<class T> void k(T t) { __typeof__(f(t)) a[2]; }\n", &[]),
    // deduced
    ("template<class T> auto k(T t) { auto x = f(t); return x; }\n", &[]),
    ("template<class T> void k(T t) { auto (*p)(T) = &k<T>; decltype(auto) y = f(t); }\n", &[]),
    ("template<class... T> void k(void (*)(T...[0] [2]), T...);\n", &[]),
    // An adjusted array parameter of a function type keeps its declared
    // type since Kiln WP-2720 (`dc5a7989e`, `TypeView::Decayed`), which
    // rule 2 reads (WP-163): no longer a canonical operand.
    ("template<class T> void k(T, void (*)(__underlying_type(decltype(f(T()))) [2]));\n", &[]),
    // subst-pack
    (
        "template<class... T> struct P { template<class U> void m(U, void (*)(decltype(f(U()) + T())...)); };\n\
         template struct P<int, long>;\n",
        &[],
    ),
    (
        "template<class... T> struct P { template<class... U> void m(void (*)(decltype(f(U())) *...)); };\n\
         template struct P<int>;\n",
        &[],
    ),
    // full
    // As the `__underlying_type` source above (Kiln WP-2720, WP-163).
    ("template<class T> void k(T, void (*)(Z<sizeof(f(T()) + 1_x)> [2]));\n", &[]),
    ("template<class T> void k(T, void (*)(Z<sizeof([] { return 0; }, f(T()))> [2]));\n", &[]),
];

/// Rule 5 through the digest: each source tried reaches the causes listed
/// for it, and no other.
#[test]
fn the_sources_tried_for_rule_5_reach_what_is_listed() {
    let mut bad = Vec::new();
    for (c, want) in RULE_5_TRIED {
        let u = units(&format!("{PRELUDE}long operator\"\"_x(unsigned long long);\n{c}"));
        let mut got: Vec<&str> = u
            .values()
            .flat_map(|u| u.causes.iter())
            .filter_map(|c| match c {
                Cause::Unaccounted(w) if w.starts_with("spelling/") => Some(*w),
                _ => None,
            })
            .collect();
        got.sort_unstable();
        got.dedup();
        if got != *want {
            bad.push(format!("{c:?}: {got:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Rule 5 at the walk: a canonical type handed to the reading (a caller
/// that holds no written type) is `Unaccounted("spelling/<site>")` when
/// it is marked, and determinate when it is not; the written type of the
/// same declaration is read.
#[test]
fn a_marked_canonical_operand_is_unaccounted() {
    let src = "int f(int);\nlong f(long);\ntemplate<unsigned long N> struct Z {};\n\
               template<class T> auto a(T t) -> decltype(f(t));\n\
               template<class T> void b(T t, char (*p)[sizeof(f(T()))]);\n\
               template<class T> void c(T t, void (*p)() noexcept(noexcept(f(T()))));\n\
               template<class T> void d(T t, Z<sizeof(f(T()))> z);\n\
               template<class T> auto e(T t) -> decltype(t.m);\n\
               template<class T> void g(T t, T __attribute__((vector_size(sizeof(f(T())) * 4))) *v);\n\
               template<class T> void h(T t, int __attribute__((address_space(sizeof(f(T()))))) *p);\n\
               template<class... T> void i(T... t, T...[sizeof(f(T()...))] *x);\n";
    // `spelling/vector-size`, `addr-space` and `pack-index` are met here
    // only: since Kiln WP-2720 (WP-163) no unit of the digest hands their
    // canonical operand to the reading (`REACHED`'s note; their
    // `differ/_/spelling-site-*` pairs read the declared array type).
    crate::decl_func::tests::with_walk(src, |w| {
        for (name, site) in [
            ("a", Some("spelling/decltype")),
            ("b", Some("spelling/array-bound")),
            ("c", Some("spelling/noexcept")),
            ("d", Some("spelling/arg")),
            ("e", None),
            ("g", Some("spelling/vector-size")),
            ("h", Some("spelling/addr-space")),
            ("i", Some("spelling/pack-index")),
        ] {
            let d = crate::decl_func::tests::named(w, name, DeclKind::Function)[0];
            let q = w.ast.decls.get(d).ty().expect("a type");
            let canon = w.ast.types.canonical(q);
            let mut s = Stream::new();
            w.unit = crate::walk::UnitState::default();
            super::left_out_of_type(w, &mut s, canon, None);
            assert_eq!(s.cause(), site.map(Cause::Unaccounted), "{name}");
            let mut s = Stream::new();
            w.unit = crate::walk::UnitState::default();
            super::left_out_of_type(w, &mut s, q, None);
            assert_eq!(s.cause(), None, "{name}: its written type");
            assert_eq!(w.unit.facts_due, site.is_some(), "{name}");
        }
    });
}

/// Rule 4: the user's list holds the alias's `Ref` (where the fact is
/// written), and the alias's own list its set; an alias whose spelling
/// holds no set is not in the list.
#[test]
fn a_use_through_an_alias_lists_the_alias() {
    let src = "int f(int);\n\
               template<class T> using R = decltype(f(T()));\n\
               template<class T> using P = T*;\n\
               template<class T> struct S { using M = decltype(f(T())); void u(M m, P<T> p); };\n\
               template<class T> void u(T t, R<T> r, P<T> p);\n";
    crate::decl_func::tests::with_walk(src, |w| {
        let alias_r = crate::decl_func::tests::named(w, "R", DeclKind::TypeAliasTemplate)[0];
        let pattern = w.ast.template_info(alias_r).and_then(|i| i.pattern).expect("R's pattern");
        let member = crate::decl_func::tests::named(w, "M", DeclKind::TypeAlias)[0];
        for (kind, alias) in [(DeclKind::Function, pattern), (DeclKind::CXXMethod, member)] {
            let d = crate::decl_func::tests::named(w, "u", kind)[0];
            let q = w.ast.decls.get(d).ty().expect("a type");
            w.unit = crate::walk::UnitState::default();
            let mut s = Stream::new();
            // As a type, not as `u`'s own (whose parameters their
            // declarations' units read).
            super::left_out_of_type(w, &mut s, q, None);
            assert_eq!(s.cause(), None);
            assert_eq!(w.unit.facts, vec![Fact::Alias(w.ast.first(alias))], "{kind:?}");
            assert!(w.unit.facts_due);
        }
        // The alias's own unit reads its aliased type.
        let under = w.ast.decls.typedef(member).expect("M").underlying;
        w.unit = crate::walk::UnitState::default();
        super::left_out_of_type(w, &mut Stream::new(), under, None);
        assert!(matches!(w.unit.facts.as_slice(), [Fact::Found(_, ds, _)] if ds.len() == 1));
    });
}

/// WP-126 item 1: a `Friend` whose `FriendForm` is `NotCarried` (from a
/// module image, Kiln `spec/ast.md` §23.4-§23.5) stays indeterminate with
/// `spelling/friend-name` at unit level and raises `left_out` off unit level.
#[test]
fn friend_form_not_carried_is_indeterminate() {
    use slip_kiln::kiln::ast::Ast;
    use slip_kiln::kiln::ast::QualType;
    use slip_kiln::kiln::ast::builder::{AstBuilder, DeclHead};
    use slip_kiln::kiln::ast::decl::{FnSpec, FriendTarget, TagKind};
    use slip_kiln::kiln::ast::friend_form::FriendFormAnswer;
    use slip_kiln::kiln::ast::names::DeclName;
    use slip_kiln::kiln::ast::types::{ExcSpec, FuncInfo, TargetTypes, TypeContext};
    use slip_kiln::kiln::source::symbol::Interner;
    use slip_kiln::kiln::source::{Loc, SourceManager};
    use std::sync::Arc;

    let interner = Arc::new(Interner::new());
    let mut types = TypeContext::new(TargetTypes::default());
    let fn_ty = types.function(QualType::VOID, &[], FuncInfo::default(), ExcSpec::None);
    let mut ast = Ast::new(Arc::clone(&interner), types);
    let tu = ast.tu;
    let s_name = interner.intern("S");
    let f_name = interner.intern("f");
    let (fd, target) = {
        let mut b = AstBuilder::new(&mut ast);
        let rec = b.record(
            DeclHead::new(tu, DeclName::ident(s_name), Loc::INVALID),
            TagKind::Struct,
            None,
        );
        let f_decl = b.function(
            DeclHead::new(tu, DeclName::ident(f_name), Loc::INVALID),
            DeclKind::Function,
            fn_ty,
            FnSpec::default(),
            None,
        );
        let target = FriendTarget::Decl(f_decl);
        let fd = b.friend(rec, Loc::INVALID, target);
        (fd, target)
    };
    ast.decls.set_friend_form_not_carried(fd);
    assert!(matches!(ast.friend_form(fd), FriendFormAnswer::NotCarried));

    let sm = SourceManager::new();
    let path = |_| Vec::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &path, inclusions: None };
    let rules = RuleTable::empty();
    let mut w = Walk::new(&input, &rules);

    // At unit level: indeterminate with `FRIEND_NAME` (`spelling/friend-name`).
    let mut s = Stream::new();
    super::friend_name(&mut w, &mut s, fd, target);
    assert_eq!(s.cause(), Some(super::FRIEND_NAME));

    // Off unit level: raises `left_out` instead of marking the stream.
    let before = w.left_out;
    w.in_key += 1;
    let mut s = Stream::new();
    super::friend_name(&mut w, &mut s, fd, target);
    w.in_key -= 1;
    assert_eq!(s.cause(), None);
    assert_eq!(w.left_out, before + 1);
}

/// WP-126 item 3: `pending_names_cause` skips only the exact `spelling/*`
/// cause named on a `# needs:` line of a `# pending` pair.
#[test]
fn pending_cause_matching_is_exact() {
    let pending_friend = "# pending\n# needs: kiln (spelling/friend-name)\nchanged S\n";
    assert!(pending_names_cause(pending_friend, "spelling/friend-name"));
    assert!(!pending_names_cause(pending_friend, "spelling/friend"));
    assert!(!pending_names_cause(pending_friend, "spelling/friend-name-extra"));
    assert!(!pending_names_cause(pending_friend, "spelling/using-enum"));

    let not_pending = "# needs: kiln (spelling/friend-name)\nchanged S\n";
    assert!(!pending_names_cause(not_pending, "spelling/friend-name"));

    let wrong_comment = "# pending\n# see spelling/friend-name\n# needs: kiln\nchanged S\n";
    assert!(!pending_names_cause(wrong_comment, "spelling/friend-name"));
}

#[test]
fn wp434_instantiated_friend_without_written_chain_uses_its_first_head() {
    use slip_kiln::kiln::ast::friend_form::FriendFormAnswer;

    // Kiln matches the two parameter types. The digest retains the alignment
    // attribute on the typedef, so the two heads have different streams.
    let src = "namespace legacy {\n\
               using Aligned __attribute__((aligned(8))) = int;\n\
               template<class T> struct A { template<Aligned U> friend struct G; };\n\
               template<class T> struct B { template<int U> friend struct G; };\n\
               A<int> a;\n\
               B<int> b;\n\
               }";
    crate::decl_func::tests::with_walk(src, |w| {
        let ast = w.ast;
        let ds = crate::decl_func::tests::of_kind(w, DeclKind::Friend);
        let [pattern_friend, _, first_friend, later_friend] = ds[..] else { panic!("{ds:?}") };
        let target = |d| match ast.decls.friend_target(d) {
            FriendTarget::Decl(t) => t,
            other @ FriendTarget::Type { .. } => panic!("{other:?}"),
        };
        let (pattern, first, later) =
            (target(pattern_friend), target(first_friend), target(later_friend));
        assert_eq!(ast.decls.get(later).kind(), DeclKind::ClassTemplate);
        assert!(matches!(ast.friend_form(later_friend), FriendFormAnswer::None));
        assert!(crate::templ::made_by_instantiation(w, later_friend));
        assert_eq!(ast.pattern_friend_declared(pattern), Some(first));
        assert_eq!(ast.first(later), first);
        assert_eq!(w.representative(later), later, "the chain has no written declaration");

        let mut head = |t| {
            let mut stream = Stream::new();
            let params = ast.template_info(t).expect("friend class template").params;
            super::write_friend_heads_key(w, &mut stream, &[params]);
            stream.finish("friend head").digest
        };
        let first_head = head(first);
        assert_ne!(first_head, head(later));
        let mut actual = Stream::new();
        super::friend_name(w, &mut actual, later_friend, FriendTarget::Decl(later));
        assert_eq!(actual.finish("friend head").digest, first_head);
    });
}

/// WP-126 FR1 (kills R7): off unit level (`w.in_key > 0`), a resolved
/// `FriendForm` raises `w.left_out` when its qualifier names a type or it has
/// written template arguments, and does not raise `w.left_out` for a
/// namespace-only qualifier with no arguments.
#[test]
fn friend_form_resolved_raises_left_out_off_unit_level() {
    let check = |src: &str, want_delta: u64| {
        crate::decl_func::tests::with_walk(src, |w| {
            let fds = crate::decl_func::tests::of_kind(w, DeclKind::Friend);
            assert_eq!(fds.len(), 1, "{src}");
            let fd = fds[0];
            let target = slip_kiln::written::friend_target(w.ast, fd);
            let before = w.left_out;
            w.in_key += 1;
            let mut s = Stream::new();
            super::friend_name(w, &mut s, fd, target);
            w.in_key -= 1;
            assert_eq!(s.cause(), None, "{src}");
            assert_eq!(w.left_out - before, want_delta, "{src}");
        });
    };
    check("struct B { void g(); }; struct S { friend void B::g(); };\n", 1);
    check("template<class T> void h(T); struct S { friend void h<int>(int); };\n", 1);
    check("namespace n { void f(); } struct S { friend void n::f(); };\n", 0);
}

/// WP-126 FR2 (SF1): in the resolved branch (`!DEPENDENT`, `FriendTarget::Decl`),
/// `FriendFormFlags::EVERY_SPEC` is unexpected and emits
/// `Cause::Unaccounted("FriendFormFlags/every-spec-resolved")`.
#[test]
fn friend_form_every_spec_resolved_is_indeterminate() {
    use slip_kiln::kiln::ast::Ast;
    use slip_kiln::kiln::ast::QualType;
    use slip_kiln::kiln::ast::builder::{AstBuilder, DeclHead};
    use slip_kiln::kiln::ast::decl::{FnSpec, FriendTarget, TagKind};
    use slip_kiln::kiln::ast::friend_form::{FriendForm, FriendFormFlags, FriendFormKind};
    use slip_kiln::kiln::ast::names::DeclName;
    use slip_kiln::kiln::ast::types::{ExcSpec, FuncInfo, TargetTypes, TypeContext};
    use slip_kiln::kiln::source::symbol::Interner;
    use slip_kiln::kiln::source::{Loc, SourceManager};
    use std::sync::Arc;

    let interner = Arc::new(Interner::new());
    let mut types = TypeContext::new(TargetTypes::default());
    let fn_ty = types.function(QualType::VOID, &[], FuncInfo::default(), ExcSpec::None);
    let mut ast = Ast::new(Arc::clone(&interner), types);
    let tu = ast.tu;
    let s_name = interner.intern("S");
    let f_name = interner.intern("f");
    let (fd, target) = {
        let mut b = AstBuilder::new(&mut ast);
        let rec = b.record(
            DeclHead::new(tu, DeclName::ident(s_name), Loc::INVALID),
            TagKind::Struct,
            None,
        );
        let f_decl = b.function(
            DeclHead::new(tu, DeclName::ident(f_name), Loc::INVALID),
            DeclKind::Function,
            fn_ty,
            FnSpec::default(),
            None,
        );
        let target = FriendTarget::Decl(f_decl);
        let fd = b.friend(rec, Loc::INVALID, target);
        (fd, target)
    };
    let mut row = FriendForm::new(FriendFormKind::Function, DeclName::ident(f_name), Loc::INVALID);
    row.flags = FriendFormFlags::EVERY_SPEC;
    ast.decls.set_friend_form(fd, row).expect("set friend form");

    let sm = SourceManager::new();
    let path = |_| Vec::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &path, inclusions: None };
    let rules = RuleTable::empty();
    let mut w = Walk::new(&input, &rules);
    let mut s = Stream::new();
    super::friend_name(&mut w, &mut s, fd, target);
    assert_eq!(s.cause(), Some(Cause::Unaccounted("FriendFormFlags/every-spec-resolved")));
}

/// WP-126 FR2 (SF2): Kiln never sets `FriendForm::requires` on a `Class` row;
/// a `Class` row carrying `requires` emits
/// `Cause::Unaccounted("FriendForm/class-requires")`.
#[test]
fn friend_form_class_requires_is_indeterminate() {
    use slip_kiln::kiln::ast::Ast;
    use slip_kiln::kiln::ast::builder::{AstBuilder, DeclHead};
    use slip_kiln::kiln::ast::decl::{FriendTarget, TagKind};
    use slip_kiln::kiln::ast::friend_form::{FriendForm, FriendFormKind};
    use slip_kiln::kiln::ast::names::DeclName;
    use slip_kiln::kiln::ast::types::{TargetTypes, TypeContext};
    use slip_kiln::kiln::source::symbol::Interner;
    use slip_kiln::kiln::source::{Loc, SourceManager};
    use std::sync::Arc;

    let interner = Arc::new(Interner::new());
    let types = TypeContext::new(TargetTypes::default());
    let mut ast = Ast::new(Arc::clone(&interner), types);
    let tu = ast.tu;
    let s_name = interner.intern("S");
    let x_name = interner.intern("X");
    let (fd, target) = {
        let mut b = AstBuilder::new(&mut ast);
        let rec = b.record(
            DeclHead::new(tu, DeclName::ident(s_name), Loc::INVALID),
            TagKind::Struct,
            None,
        );
        let x_decl = b.record(
            DeclHead::new(tu, DeclName::ident(x_name), Loc::INVALID),
            TagKind::Struct,
            None,
        );
        let target = FriendTarget::Decl(x_decl);
        let fd = b.friend(rec, Loc::INVALID, target);
        (fd, target)
    };
    let mut row = FriendForm::new(FriendFormKind::Class, DeclName::ident(x_name), Loc::INVALID);
    row.requires = Some(ExprId::new(1));
    ast.decls.set_friend_form(fd, row).expect("set friend form");

    let sm = SourceManager::new();
    let path = |_| Vec::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &path, inclusions: None };
    let rules = RuleTable::empty();
    let mut w = Walk::new(&input, &rules);
    let mut s = Stream::new();
    super::friend_name(&mut w, &mut s, fd, target);
    assert_eq!(s.cause(), Some(Cause::Unaccounted("FriendForm/class-requires")));
}

/// WP-238 (FD-1, kills M6 `EVERY_SPEC`/`DEPENDENT` flags mutant): unresolved
/// `FriendForm` rows differing only in `EVERY_SPEC` or `DEPENDENT` must
/// produce distinct stream bytes, while `GLOBAL` alone must not.
#[test]
fn friend_form_every_spec_and_dependent_flags_distinguish_streams() {
    use slip_kiln::kiln::ast::Ast;
    use slip_kiln::kiln::ast::QualType;
    use slip_kiln::kiln::ast::builder::{AstBuilder, DeclHead};
    use slip_kiln::kiln::ast::decl::{FriendTarget, TagKind};
    use slip_kiln::kiln::ast::friend_form::{FriendForm, FriendFormFlags, FriendFormKind};
    use slip_kiln::kiln::ast::names::DeclName;
    use slip_kiln::kiln::ast::types::{ExcSpec, FuncInfo, TargetTypes, TypeContext};
    use slip_kiln::kiln::source::symbol::Interner;
    use slip_kiln::kiln::source::{Loc, SourceManager};
    use std::sync::Arc;

    let bytes_for = |flags: FriendFormFlags| -> Vec<u8> {
        let interner = Arc::new(Interner::new());
        let mut types = TypeContext::new(TargetTypes::default());
        let fn_ty = types.function(QualType::VOID, &[], FuncInfo::default(), ExcSpec::None);
        let mut ast = Ast::new(Arc::clone(&interner), types);
        let tu = ast.tu;
        let s_name = interner.intern("S");
        let f_name = interner.intern("f");
        let (fd, target) = {
            let mut b = AstBuilder::new(&mut ast);
            let rec = b.record(
                DeclHead::new(tu, DeclName::ident(s_name), Loc::INVALID),
                TagKind::Struct,
                None,
            );
            let target = FriendTarget::Type { ty: fn_ty, owned_tag: None };
            let fd = b.friend(rec, Loc::INVALID, target);
            (fd, target)
        };
        let mut row =
            FriendForm::new(FriendFormKind::Specialization, DeclName::ident(f_name), Loc::INVALID);
        row.flags = flags;
        ast.decls.set_friend_form(fd, row).expect("set friend form");

        let sm = SourceManager::new();
        let path = |_| Vec::new();
        let input = Input { ast: &ast, sm: &sm, subject_path: &path, inclusions: None };
        let rules = RuleTable::empty();
        let mut w = Walk::new(&input, &rules);
        let mut s = Stream::new();
        super::friend_name(&mut w, &mut s, fd, target);
        assert_eq!(s.cause(), None);
        s.as_bytes().to_vec()
    };

    let base = bytes_for(FriendFormFlags::NONE);
    let global = bytes_for(FriendFormFlags::GLOBAL);
    let dep = bytes_for(FriendFormFlags::DEPENDENT);
    let every = bytes_for(FriendFormFlags::DEPENDENT | FriendFormFlags::EVERY_SPEC);
    assert_eq!(base, global, "GLOBAL is spelling and must not change the stream");
    assert_ne!(base, dep, "DEPENDENT must distinguish unresolved friend-form streams");
    assert_ne!(dep, every, "EVERY_SPEC must distinguish unresolved friend-form streams");
}

/// PR #61 FR1 (SF-2): `profile_expr` (`RAISED`) and `own_spelling::expr`
/// (`DIRECT`) must agree on the exact `ExprId`s across every friend head form
/// and constraint operand kind, plus sibling non-friend template argument lists
/// (`push_args` with `ARGS_LIST` and mixed `ARGS_EACH`), where a second
/// spelling shares a canonical `ProfileId` with an earlier spelling.
#[test]
#[allow(clippy::too_many_lines, reason = "variant matrix across all friend head and arg forms")]
fn friend_head_type_constraint_profile_and_walk_agree() {
    let cases: &[(&str, &str)] = &[
        (
            "qual-member-inst",
            "template<class X, bool F> concept CB = F;\n\
             struct O { template<class U, CB<requires(U a, U b){ a + b; }> V> struct In;\n\
               template<class W> struct S { template<class U, CB<requires(U a, U b){ a + b; }> V> friend struct O::In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "global-qual-inst",
            "template<class X, bool F> concept CB = F;\n\
             template<class U, CB<requires(U a, U b){ a + b; }> V> struct In;\n\
             template<class W> struct S { template<class U, CB<requires(U a, U b){ a + b; }> V> friend struct ::In; };\n\
             S<char> inst;\n",
        ),
        (
            "unqual-member-nontmpl-o-inst",
            "template<class X, bool F> concept CB = F;\n\
             struct O { template<class U, CB<requires(U a, U b){ a + b; }> V> struct In;\n\
               template<class W> struct S { template<class U, CB<requires(U a, U b){ a + b; }> V> friend struct In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "unqual-member-nontmpl-s",
            "template<class X, bool F> concept CB = F;\n\
             struct O { template<class U, CB<requires(U a, U b){ a + b; }> V> struct In;\n\
               struct S { template<class U, CB<requires(U a, U b){ a + b; }> V> friend struct In; }; };\n",
        ),
        (
            "unqual-member-tmpl-o-uninst",
            "template<class X, bool F> concept CB = F;\n\
             template<class T> struct O { template<class U, CB<requires(T a, U b){ a + b; }> V> requires requires(T a, U b){ a == b; } struct In;\n\
               template<class W> struct S { template<class U, CB<requires(T a, U b){ a + b; }> V> requires requires(T a, U b){ a == b; } friend struct In; }; };\n",
        ),
        (
            "ns-friend-inst",
            "template<class X, bool F> concept CB = F;\n\
             namespace N { template<class U, CB<requires(U a, U b){ a + b; }> V> struct In; }\n\
             namespace M { template<class W> struct S { template<class U, CB<requires(U a, U b){ a + b; }> V> friend struct N::In; }; }\n\
             M::S<char> inst;\n",
        ),
        (
            "friend-fn-tmpl-inst",
            "template<class X, bool F> concept CB = F;\n\
             template<class U, CB<requires(U a, U b){ a + b; }> V> void ff();\n\
             template<class W> struct S { template<class U, CB<requires(U a, U b){ a + b; }> V> friend void ff(); };\n\
             S<char> inst;\n",
        ),
        (
            "uninst-nontmpl-o",
            "template<class X, bool F> concept CB = F;\n\
             struct O { template<class U, CB<requires(U a, U b){ a + b; }> V> requires requires(U a, U b){ a == b; } struct In;\n\
               template<class W> struct S { template<class U, CB<requires(U a, U b){ a + b; }> V> requires requires(U a, U b){ a == b; } friend struct In; }; };\n",
        ),
        (
            "plain-requires-clause",
            "int g(int);\n\
             struct O { template<class U> requires (sizeof(g(U())) > 0) struct In;\n\
               template<class W> struct S { template<class U> requires (sizeof(g(U())) > 0) friend struct O::In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "type-constraint-sizeof-lookup",
            "template<class X, bool F> concept CB = F;\n\
             int g(int);\n\
             struct O { template<class U, CB<(sizeof(g(U())) > 0)> V> struct In;\n\
               template<class W> struct S { template<class U, CB<(sizeof(g(U())) > 0)> V> friend struct O::In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "type-constraint-type-arg",
            "template<class X, class Y> concept Same = __is_same(X, Y);\n\
             int g(int);\n\
             struct O { template<class U, Same<decltype(g(U()))> V> struct In;\n\
               template<class W> struct S { template<class U, Same<decltype(g(U()))> V> friend struct O::In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "type-constraint-const-nttp",
            "template<class X, int K> concept CK = (sizeof(X) > K);\n\
             constexpr int C0 = 0;\n\
             struct O { template<int N, CK<N + C0> V> struct In;\n\
               template<class W> struct S { template<int N, CK<N + C0> V> friend struct O::In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "concept-only-constraint",
            "template<class X> concept C = sizeof(X) > 0;\n\
             struct O { template<C U> struct In;\n\
               template<class W> struct S { template<C U> friend struct O::In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "type-constraint-pack-arg",
            "template<class X, bool... Fs> concept CBP = (Fs && ...);\n\
             struct O { template<class U, CBP<requires(U a, U b){ a + b; }, requires(U a, U b){ a == b; }> V> struct In;\n\
               template<class W> struct S { template<class U, CBP<requires(U a, U b){ a + b; }, requires(U a, U b){ a == b; }> V> friend struct O::In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "compound-nested-requires",
            "template<class X, bool F> concept CB = F;\n\
             template<class X> concept Has = requires(X x) { { x + x } -> CB<requires(X a){ a == a; }>; };\n\
             struct O { template<class U, CB<requires(U a) { { a + a } -> CB<requires(U b){ b == b; }>; }> V> struct In;\n\
               template<class W> struct S { template<class U, CB<requires(U a) { { a + a } -> CB<requires(U b){ b == b; }>; }> V> friend struct O::In; }; };\n\
             O::S<char> inst;\n",
        ),
        (
            "sibling-non-friend-concepts",
            "template<class X, bool F> concept CB = F;\n\
             template<class U, CB<requires(U a, U b){ a + b; }> V> struct A;\n\
             template<class U, CB<requires(U a, U b){ a + b; }> V> struct B;\n",
        ),
        (
            "push-args-list-and-each",
            "template<int K, bool F> void fn();\n\
             template<class U> void g1() { fn<1 + 1, requires(U a, U b){ a + b; }>(); }\n\
             template<class U> void g2() { fn<1 + 1, requires(U a, U b){ a + b; }>(); }\n\
             template<bool F> void fn1();\n\
             template<class U> void h1() { fn1<requires(U a, U b){ a + b; }>(); }\n\
             template<class U> void h2() { fn1<requires(U a, U b){ a + b; }>(); }\n",
        ),
    ];

    let mut bad = Vec::new();
    for (label, src) in cases {
        crate::decl_func::tests::with_walk(src, |w| {
            let mut saw_raise = 0usize;
            for i in 1..=w.ast.exprs.len() {
                let Some(e) = u32::try_from(i).ok().and_then(ExprId::try_new) else { continue };
                RAISED.with(|r| r.borrow_mut().clear());
                w.in_key += 1;
                crate::expr_dep::profile_expr(w, &mut Stream::new(), e);
                w.in_key -= 1;
                let mut raised: Vec<ExprId> = RAISED.with(|r| {
                    r.borrow().iter().filter(|(_, n)| *n == 1).map(|(e, _)| *e).collect()
                });
                DIRECT.with(|d| d.borrow_mut().clear());
                let saved = w.take_unit();
                super::expr(w, &mut Stream::new(), e, super::Ctx::Known(false));
                w.unit = saved;
                let mut read: Vec<ExprId> = DIRECT.with(|d| d.borrow().clone());
                raised.sort_unstable();
                read.sort_unstable();
                saw_raise += raised.len();
                if raised != read {
                    bad.push(format!("{label} {e:?}: raised {raised:?}, read {read:?}"));
                }
            }
            if matches!(
                *label,
                "qual-member-inst"
                    | "global-qual-inst"
                    | "unqual-member-nontmpl-o-inst"
                    | "unqual-member-nontmpl-s"
                    | "ns-friend-inst"
                    | "friend-fn-tmpl-inst"
                    | "type-constraint-pack-arg"
                    | "sibling-non-friend-concepts"
                    | "push-args-list-and-each"
            ) {
                assert!(saw_raise > 0, "{label}: expected at least one raised left-out fact");
            }
        });
    }
    assert!(bad.is_empty(), "profile/walk left-out disagreement:\n{}", bad.join("\n"));
}

/// WP-363, from the WP-362 review: `profile_expr` (`RAISED`) and
/// `own_spelling::expr` (`DIRECT`) agree on an expression with a recorded
/// found set (`dependent_member_found`) and no owner (`dependent_using_owner`):
/// an explicit `this->fn` that finds a dependent using-declaration. And on
/// one with both: the implicit `fn` of a nested class. The profile must raise
/// each, or the unit reads a found set its key does not leave out.
#[test]
fn found_set_profile_and_walk_agree() {
    let cases: &[(&str, &str)] = &[
        (
            "found-set-no-owner",
            "struct P { static constexpr int fn(int) { return 8; } };\n\
             template<class M> struct Mid : M, P { using M::fn; using P::fn;\n\
               constexpr int h() const { return this->fn(0); } };\n",
        ),
        (
            "found-set-and-owner",
            "struct P { static constexpr int fn(int) { return 8; } };\n\
             template<class M> struct Mid : M, P { using M::fn; using P::fn;\n\
               template<class X> struct N : X { static constexpr int v = fn(0); }; };\n",
        ),
    ];
    let mut bad = Vec::new();
    for (label, src) in cases {
        crate::decl_func::tests::with_walk(src, |w| {
            let (mut found, mut owned) = (0usize, 0usize);
            let mut saw_raise = 0usize;
            for i in 1..=w.ast.exprs.len() {
                let Some(e) = u32::try_from(i).ok().and_then(ExprId::try_new) else { continue };
                if w.ast.templates.dependent_member_found.contains(e) {
                    found += 1;
                    owned += usize::from(w.ast.templates.dependent_using_owner.contains(e));
                }
                RAISED.with(|r| r.borrow_mut().clear());
                w.in_key += 1;
                crate::expr_dep::profile_expr(w, &mut Stream::new(), e);
                w.in_key -= 1;
                let mut raised: Vec<ExprId> = RAISED.with(|r| {
                    r.borrow().iter().filter(|(_, n)| *n == 1).map(|(e, _)| *e).collect()
                });
                DIRECT.with(|d| d.borrow_mut().clear());
                let saved = w.take_unit();
                super::expr(w, &mut Stream::new(), e, super::Ctx::Known(false));
                w.unit = saved;
                let mut read: Vec<ExprId> = DIRECT.with(|d| d.borrow().clone());
                raised.sort_unstable();
                read.sort_unstable();
                saw_raise += raised.len();
                if raised != read {
                    bad.push(format!("{label} {e:?}: raised {raised:?}, read {read:?}"));
                }
            }
            assert_eq!(found, 1, "{label}: one expression has a found set");
            assert_eq!(owned, usize::from(*label == "found-set-and-owner"), "{label}: its owner");
            assert!(saw_raise > 0, "{label}: expected at least one raised left-out fact");
        });
    }
    assert!(bad.is_empty(), "profile/walk left-out disagreement:\n{}", bad.join("\n"));
}

/// Builds one side of a cell in the WP-211 Q4 72-cell matrix.
fn q4_matrix_src(setup: &str, ns: &str, inst: &str, kind: &str, side_b: bool) -> String {
    let mut src = String::new();
    if matches!(setup, "udir" | "udecl") {
        src.push_str("namespace M { template<class T> constexpr int peek(const T &); }\n");
    }
    src.push_str("namespace N {\n");
    match setup {
        "direct" => src.push_str("template<class T> constexpr int peek(const T &);\n"),
        "inline" => src
            .push_str("inline namespace I { template<class T> constexpr int peek(const T &); }\n"),
        "both" => src.push_str(
            "inline namespace I { template<class T> constexpr int peek(const T &); }\n\
             template<class T> constexpr int peek(const T &);\n",
        ),
        "bothrev" => src.push_str(
            "template<class T> constexpr int peek(const T &);\n\
             inline namespace I { template<class T> constexpr int peek(const T &); }\n",
        ),
        "udir" => src.push_str("using namespace M;\n"),
        "udecl" => src.push_str("using M::peek;\n"),
        _ => unreachable!(),
    }
    match ns {
        "N::K" => src.push_str("namespace K {\n"),
        "inline N::J" => src.push_str("inline namespace J {\n"),
        _ => {}
    }
    let friend_decl = if side_b {
        "template<class T> friend constexpr int N::peek(const T &);"
    } else {
        "template<class T> friend constexpr int peek(const T &);"
    };
    if kind == "tmpl" {
        src.push_str("template<class V> class S {\n  static constexpr int secret = 7;\n  ");
        src.push_str(friend_decl);
        src.push_str("\n};\n");
        if inst == "inst" {
            src.push_str("S<int> s;\n");
        }
    } else {
        src.push_str("class S {\n  static constexpr int secret = 7;\n  ");
        src.push_str(friend_decl);
        src.push_str("\n};\n");
        if inst == "inst" {
            src.push_str("S s;\n");
        }
    }
    if ns != "N" {
        src.push_str("}\n");
    }
    src.push_str("}\n");
    src
}

#[test]
fn wp433_certified_pattern_friend_qualifier_keeps_the_same_digest() {
    let digest = |qualifier: &str| {
        let src = format!(
            "namespace n {{ template<class U> int f(U); \
             template<class T> struct S {{ template<class U> friend int {qualifier}f(U); }}; }}"
        );
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0);
                let ast = p.ast;
                let friend =
                    ast.decls.ids().find(|&d| ast.decls.get(d).kind() == DeclKind::Friend).unwrap();
                let FriendTarget::Decl(target) = ast.decls.friend_target(friend) else {
                    panic!("expected a declaration target");
                };
                let row = ast.friend_form(friend).row().unwrap();
                assert!(row.has(FriendFormFlags::DEPENDENT));
                assert_eq!(row.qualifier().is_some(), !qualifier.is_empty());
                assert!(ast.is_pattern_friend_link(target));
                assert_eq!(ast.friend_entity(friend), FriendEntity::Redeclares(ast.first(target)));
                let input = Input {
                    ast,
                    sm: p.sm,
                    subject_path: &|_| Vec::new(),
                    inclusions: Some(p.inclusions()),
                };
                units_of(&input)
            },
        )
        .unwrap()
    };
    assert_eq!(digest(""), digest("n::"));
}

/// WP-211 follow-up (WB1 + SF-B1): pins all 72 cells of the Q4 friend-function-template
/// matrix `{direct, inline, both, udir, udecl, bothrev} x {N, N::K, inline N::J} x
/// {inst, noinst} x {tmpl, plain}`. The 4 `direct x N` cells and the 4
/// `bothrev x N` cells are equal. The remaining 64 cells differ. In `bothrev`
/// the direct `N::peek` is declared before the inline namespace's: Kiln WP-3799/3806
/// bind the qualified friend `N::peek` to the first declared, as clang 19 does, and
/// the unqualified friend binds the same function (clang 19, compiled and run:
/// `.build/impl-pin140/clang/q4/bothrev_{A,B}_direct.cpp` and `bothrev_tmpl_*`; the
/// `_inl` probes fail on access, so `N::I::peek` is befriended on neither side).
/// Kiln WP-5193 certifies this link for pattern friends in `tmpl` cases too.
#[test]
fn wp211_q4_72_cell_matrix() {
    let parse_units = |src: &str| -> (u32, BTreeMap<String, U>) {
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                let path = |_| Vec::new();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                (p.errors, units_of(&input))
            },
        )
        .expect("snippet parses")
    };

    let mut equal_cells = Vec::new();
    let mut total = 0usize;
    for setup in ["direct", "inline", "both", "udir", "udecl", "bothrev"] {
        for ns in ["N", "N::K", "inline N::J"] {
            for inst in ["inst", "noinst"] {
                for kind in ["tmpl", "plain"] {
                    total += 1;
                    let (ea, ua) = parse_units(&q4_matrix_src(setup, ns, inst, kind, false));
                    let (eb, ub) = parse_units(&q4_matrix_src(setup, ns, inst, kind, true));
                    let cell = format!("{setup}/{ns}/{inst}/{kind}");
                    let is_equal = ea == 0 && eb == 0 && ua == ub;
                    let want_equal = ns == "N" && matches!(setup, "direct" | "bothrev");
                    assert_eq!(
                        is_equal, want_equal,
                        "cell {cell}: equal={is_equal} (ea={ea}, eb={eb}), want={want_equal}"
                    );
                    if is_equal {
                        equal_cells.push(cell);
                    }
                }
            }
        }
    }
    assert_eq!(total, 72);
    assert_eq!(
        equal_cells,
        vec![
            "direct/N/inst/tmpl",
            "direct/N/inst/plain",
            "direct/N/noinst/tmpl",
            "direct/N/noinst/plain",
            "bothrev/N/inst/tmpl",
            "bothrev/N/inst/plain",
            "bothrev/N/noinst/tmpl",
            "bothrev/N/noinst/plain",
        ]
    );
}

/// PR #61 FR1 (N-4): `DependentCoawaitExpr` takes `P::Full` in `expr_profile`,
/// so `own_spelling::node` must not emit a duplicate `Fact::Oper` for it when
/// a non-member `operator co_await` is in scope (direct non-reach kill for the
/// `matches!(k, UnaryOperator | BinaryOperator | CompoundAssignOperator | CXXFoldExpr)`
/// guard).
#[test]
fn dependent_coawait_oper_lookups_not_duplicated_in_own_spelling() {
    let src = "\
        namespace std {\n\
        template <class = void> struct coroutine_handle { static coroutine_handle from_address(void *); void *address() const; };\n\
        template <class R, class...> struct coroutine_traits { struct promise_type {\n\
          struct Await { bool await_ready() noexcept; void await_suspend(coroutine_handle<>) noexcept; void await_resume() noexcept; };\n\
          R get_return_object(); Await initial_suspend() noexcept; Await final_suspend() noexcept; void return_void(); void unhandled_exception();\n\
        }; };\n\
        }\n\
        struct Task {};\n\
        struct Aw { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; void await_resume() noexcept; };\n\
        struct Tag {};\n\
        Aw operator co_await(Tag);\n\
        template <class T> Task g(T t) { co_await t; }\n";
    crate::decl_func::tests::with_walk(src, |w| {
        let mut saw_coawait_with_oper = 0usize;
        for i in 1..=w.ast.exprs.len() {
            let Some(e) = u32::try_from(i).ok().and_then(ExprId::try_new) else { continue };
            let k = w.ast.exprs.get(e).kind();
            if k == slip_kiln::kiln::ast::expr::ExprKind::DependentCoawaitExpr
                && w.ast.templates.oper_lookups.of(e).is_some()
            {
                saw_coawait_with_oper += 1;
            }
            RAISED.with(|r| r.borrow_mut().clear());
            w.in_key += 1;
            crate::expr_dep::profile_expr(w, &mut Stream::new(), e);
            w.in_key -= 1;
            let mut raised: Vec<ExprId> = RAISED
                .with(|r| r.borrow().iter().filter(|(_, n)| *n == 1).map(|(e, _)| *e).collect());
            DIRECT.with(|d| d.borrow_mut().clear());
            let saved = w.take_unit();
            super::expr(w, &mut Stream::new(), e, super::Ctx::Known(false));
            w.unit = saved;
            let mut read: Vec<ExprId> = DIRECT.with(|d| d.borrow().clone());
            raised.sort_unstable();
            read.sort_unstable();
            assert_eq!(raised, read, "{e:?} ({k:?}): profile and own_spelling disagreed");
        }
        assert!(saw_coawait_with_oper > 0, "expected DependentCoawaitExpr with oper_lookups entry");
    });
}

/// Substitution checks the alias argument even though the instantiated
/// conversion type is always `void*`. An observer that never instantiates
/// the overload still has to distinguish the two template signatures.
#[test]
fn wp329_conversion_id_digest_keeps_the_written_alias_argument() {
    let source = "template<class...> using void_t = void;\n\
        struct S { operator void*(); };\n\
        template<class T> auto select(S s, T, int) -> decltype(s.operator void_t<typename T::conv>*(), 1);\n\
        template<class T> int select(S, T, long);\n";
    let source_units = units(source);
    let changed = units(&source.replace("typename T::conv", "typename T::missing"));
    let renamed = units(&source.replace("class T", "class U").replace(" T", " U"));
    let name =
        "template <class> decltype(s.operator void *() , 1) select(S, type-parameter-0-0, int)";
    assert_eq!(source_units[name].key, changed[name].key);
    assert_ne!(source_units[name].digest, changed[name].digest);
    assert_eq!(source_units[name], renamed[name]);
    assert!(source_units[name].causes.is_empty(), "{:?}", source_units[name]);
    assert!(changed[name].causes.is_empty(), "{:?}", changed[name]);
}

/// The written target records a dependent call. Its canonical profile does
/// not account for the definition-time lookup set in the template argument.
#[test]
fn wp329_conversion_id_with_an_incomplete_argument_fails_closed() {
    let source = "template<int> using A = void;\n\
        struct S { operator void*(); };\n\
        int f(int);\n\
        template<class T> void observe(S s) { (void)s.operator A<f(T{})>*(); }\n";
    let units = units(source);
    let name = "template <class> void observe(S)";
    assert!(
        units[name].causes.contains(&Cause::Unaccounted("spelling/conversion-name")),
        "{:?}",
        units[name]
    );
}

/// A conversion named through a qualified address or a dependent receiver
/// can have the same canonical target while its written type uses another
/// member of the dependent argument.
#[test]
fn wp329_conversion_id_keeps_qualified_and_dependent_targets() {
    let prelude = "template<class...> using void_t = void;\nstruct S { operator void*(); };\n";
    for (written, name) in [
        (
            "template<class T> auto observe() { return &S::operator void_t<typename T::conv>*; }",
            "template <class> auto observe()",
        ),
        (
            "template<class T> void observe(T t) { (void)t.operator void_t<typename T::conv>*(); }",
            "template <class> void observe(type-parameter-0-0)",
        ),
    ] {
        let source = format!("{prelude}{written}\n");
        let left = units(&source);
        let right = units(&source.replace("T::conv", "T::missing"));
        assert_eq!(left[name].key, right[name].key, "{written}");
        assert_ne!(left[name].digest, right[name].digest, "{written}");
        assert!(left[name].causes.is_empty(), "{written}: {:?}", left[name]);
        assert!(right[name].causes.is_empty(), "{written}: {:?}", right[name]);
    }
}

/// The canonical profile treats a GNU choice as opaque. A conversion
/// operand below it cannot be silently dropped when no own spelling is read.
#[test]
fn wp329_conversion_id_inside_an_opaque_profile_fails_closed() {
    let source = "template<class...> using void_t = void;\n\
        struct S { operator void*(); };\n\
        template<class T> auto observe(S s) -> decltype(__builtin_choose_expr(true,\n\
            s.operator void_t<typename T::conv>*(), static_cast<void*>(nullptr)));\n";
    let units = units(source);
    assert!(
        units.iter().any(|(name, unit)| {
            name.contains("observe") && unit.causes.contains(&Cause::Unaccounted("spelling/full"))
        }),
        "{units:?}"
    );
}

/// WP-467: the `TinyPtrVector` shape. `{conv}` names a conversion from the
/// conversion function template's body.
fn wp467_tiny(conv: &str) -> String {
    format!(
        "namespace other {{ template <typename T> struct ArrayRef {{}}; }}\n\
         namespace legacy {{\n\
         template <typename T> struct ArrayRef {{ ArrayRef(); }};\n\
         template <typename T, typename A = int> struct Vec {{ Vec(); }};\n\
         template <typename T> using Ref = ArrayRef<T>;\n\
         template <typename EltTy> class TinyPtrVector {{\n\
         public:\n\
           typedef ArrayRef<EltTy> Own;\n\
           operator ArrayRef<EltTy>() const;\n\
           operator ArrayRef<EltTy *>() const;\n\
           operator const ArrayRef<EltTy> &() const;\n\
           operator other::ArrayRef<EltTy>() const;\n\
           operator Vec<EltTy>() const;\n\
           operator Vec<EltTy, long>() const;\n\
           template <typename U> operator ArrayRef<U>() const {{ return operator {conv}(); }}\n\
         }};\n\
         }}\n"
    )
}

/// The digest of the conversion function template whose body names a
/// conversion by `conv`.
fn wp467_digest(conv: &str) -> U {
    let name =
        "template <class> legacy::TinyPtrVector::operator ArrayRef<type-parameter-1-0>() const";
    let units = units(&wp467_tiny(conv));
    let unit = units.get(name).unwrap_or_else(|| panic!("{conv}: {:?}", units.keys()));
    assert!(unit.causes.is_empty(), "{conv}: {unit:?}");
    unit.clone()
}

/// spec/landed/digest/WP-467.md: a conversion-function name is compared by
/// the type it denotes. A namespace or global qualifier, a typedef (also
/// through the class), and a default template argument written out keep
/// the denoted type and the digest; so does a qualified alias template.
#[test]
fn wp467_conversion_name_respelled_keeps_the_digest() {
    let base = wp467_digest("ArrayRef<EltTy>");
    for conv in
        ["legacy::ArrayRef<EltTy>", "::legacy::ArrayRef<EltTy>", "Own", "TinyPtrVector::Own"]
    {
        assert_eq!(wp467_digest(conv), base, "{conv}");
    }
    let base = wp467_digest("Vec<EltTy>");
    assert_eq!(wp467_digest("legacy::Vec<EltTy, int>"), base);
    let base = wp467_digest("Ref<EltTy>");
    assert_eq!(wp467_digest("legacy::Ref<EltTy>"), base);
}

/// spec/landed/digest/WP-467.md: a conversion-function name that denotes
/// another type differs: another specialisation, a cv or reference change,
/// a different default template argument, a same-spelled template in
/// another namespace. An alias template is an operand of its own, so
/// writing it out (or in) is a finding too (the limit the spec states).
#[test]
fn wp467_conversion_name_of_another_denoted_type_differs() {
    let base = wp467_digest("ArrayRef<EltTy>");
    for conv in [
        "legacy::ArrayRef<EltTy *>",
        "const legacy::ArrayRef<EltTy> &",
        "other::ArrayRef<EltTy>",
        "Ref<EltTy>",
    ] {
        assert_ne!(wp467_digest(conv), base, "{conv}");
    }
    let base = wp467_digest("Vec<EltTy>");
    assert_ne!(wp467_digest("legacy::Vec<EltTy, long>"), base);
}

/// spec/landed/digest/WP-467.md: an alias template's arguments are
/// substitution's operands although the denoted type drops them, so they
/// stay in the operand however the alias is qualified, wherever the walk
/// meets the alias: directly, under a pointer, in an alias's argument, in a
/// class template's argument, in a dependent name's qualifier and in a
/// dependent template specialisation's argument.
#[test]
fn wp467_alias_operand_is_kept_through_a_qualifier() {
    let prelude = "namespace n { template<class...> using void_t = void; }\n\
        template<class> struct W {};\n\
        template<class> struct Q { typedef int type; };\n\
        template<class, class> struct Q2 { typedef int type; };\n";
    let name = "template <class> void observe(type-parameter-0-0)";
    let digest = |conv: &str| {
        let source = format!(
            "{prelude}template<class T> void observe(T t) {{ (void)t.operator {conv}(); }}\n"
        );
        let units = units(&source);
        assert!(units[name].causes.is_empty(), "{conv}: {:?}", units[name]);
        units[name].digest
    };
    let base = digest("n::void_t<typename T::conv> *");
    assert_eq!(digest("::n::void_t<typename T::conv> *"), base);
    assert_ne!(digest("n::void_t<typename T::conv, int> *"), base);
    for conv in [
        "n::void_t<typename T::conv> *",
        "n::void_t<n::void_t<typename T::conv>> *",
        "W<n::void_t<typename T::conv>>",
        "typename Q<W<n::void_t<typename T::conv>>>::type",
        "typename Q2<n::void_t<typename T::conv>, T>::type",
        "typename T::template R<n::void_t<typename T::conv>>",
    ] {
        let missing = conv.replace("T::conv", "T::missing");
        assert_ne!(digest(conv), digest(&missing), "{conv}");
        let global = conv.replace("n::", "::n::");
        assert_eq!(digest(conv), digest(&global), "{conv}");
    }
}

/// A dependent conversion whose alias can discard its written arguments.
fn wp467_observe(prelude: &str, conv: &str) -> Digest {
    let source = format!(
        "namespace n {{ template<class...> using void_t = void; }}\n\
         {prelude}\ntemplate<class T> void observe(T t) {{ (void)t.operator {conv}(); }}\n"
    );
    let all = units(&source);
    let u = &all["template <class> void observe(type-parameter-0-0)"];
    assert!(u.causes.is_empty(), "{conv}: {u:?}");
    u.digest
}

#[test]
fn wp467_which_alias_template_is_kept() {
    let prelude = "template<class U> using first_void = n::void_t<typename U::other>;\n\
                   template<class...> using void2 = void;";
    let digest = |conv| wp467_observe(prelude, conv);
    let base = digest("n::void_t<typename T::conv> *");
    assert_eq!(digest("::n::void_t<typename T::conv> *"), base);
    // Same result and arguments. Only first_void requires U::other.
    assert_ne!(digest("first_void<typename T::conv> *"), base);
    assert_ne!(digest("void2<typename T::conv> *"), base);
}

#[test]
fn wp467_alias_in_a_qualifier_prefix_is_kept() {
    let prelude = "template<class> struct Q {\n\
        struct X { typedef int type; template<class> struct R { typedef int type; }; };\n\
        template<class> struct R { typedef int type; }; };";
    for conv in [
        // X cannot be resolved before substitution, so Kiln records an identifier prefix.
        "typename T::template N<n::void_t<typename T::conv>>::X::type *",
        "typename Q<n::void_t<typename T::conv>>::X::type *",
        "typename Q<n::void_t<typename T::conv>>::template R<T>::type *",
        "typename Q<n::void_t<typename T::conv>>::X::template R<T>::type *",
    ] {
        let missing = conv.replace("T::conv", "T::missing");
        assert_ne!(wp467_observe(prelude, conv), wp467_observe(prelude, &missing), "{conv}");
    }
}

/// Compare only the operand. The conversion's canonical name independently
/// includes the expression and would mask a missing argument entry.
#[test]
fn wp467_class_expression_is_in_the_conversion_operand() {
    let digest = |target: &str| {
        let src = format!(
            "template<int> struct I {{}};\n\
             template<class T> void observe(T t) {{ (void)t.operator {target} *(); }}"
        );
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++26",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &|_| Vec::new(),
                    inclusions: Some(p.inclusions()),
                };
                let mut targets = (1..=p.ast.exprs.len())
                    .filter_map(|i| ExprId::try_new(u32::try_from(i).ok()?))
                    .filter_map(|e| p.ast.exprs.conv_written_type(e));
                let ty = targets.next().expect("written conversion target");
                assert!(targets.next().is_none());
                let rules = RuleTable::empty();
                let result =
                    crate::expr_dep::conversion_type_digest(&mut Walk::new(&input, &rules), ty);
                assert_eq!(result.cause, None, "{target}");
                result.digest
            },
        )
        .unwrap()
    };
    // Even an empty operand list has the closing marker required by §2.5.
    let mut empty = Stream::scratch();
    empty.opt(false);
    assert_eq!(digest("T"), empty.finish(crate::stream::TYPE_TAG).digest);
    assert_ne!(digest("I<sizeof(T)>"), digest("I<sizeof(T *)>"));
}

/// Build the grouped packs and converted values explicitly. An ordinary
/// source argument list can be flat and keep an integer as an expression.
/// The two inner alias specialisations have the same canonical type.
#[test]
fn wp467_conversion_packs_and_value_types_keep_nested_aliases() {
    use slip_kiln::kiln::ast::consts::{IntBits, Scalar};
    use slip_kiln::kiln::ast::types::{TemplateArg, TemplateName, TypeContext};
    use slip_kiln::kiln::ast::{Ast, QualType};
    use slip_kiln::kiln::source::SourceManager;
    use slip_kiln::kiln::source::symbol::Interner;
    use std::sync::Arc;

    let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
    let template = |index| TemplateName::CanonTemplateTemplateParm { depth: 0, index, pack: false };
    let inner = ast.types.template_name(template(0));
    let outer = ast.types.template_name(template(1));
    let mut integer = |n| {
        ast.consts
            .push_scalar(Scalar::Int {
                ty: QualType::INT,
                signed: true,
                bits: IntBits::from_i128(32, n),
            })
            .unwrap()
    };
    let (value, other) = (integer(7), integer(8));
    // Substitution reads the converted value even when the alias ignores it.
    let mut converted = |n| {
        let args = ast.types.arg_list(&[TemplateArg::value(QualType::INT, n)]);
        ast.types.template_specialization(outer, args, Some(QualType::VOID), true)
    };
    let (seven, eight) = (converted(value), converted(other));
    let mut targets = |arg| {
        let args = ast.types.arg_list(&[TemplateArg::ty(arg)]);
        let alias = ast.types.template_specialization(inner, args, Some(QualType::INT), true);
        let list = ast.types.arg_list(&[TemplateArg::ty(alias)]);
        let pack = ast.types.arg_list(&[TemplateArg::pack(list)]);
        let values = ast.types.arg_list(&[TemplateArg::value(alias, value)]);
        [
            ast.types.template_specialization(outer, pack, None, false),
            ast.types.template_specialization(outer, pack, Some(QualType::VOID), true),
            ast.types.template_specialization(outer, values, Some(QualType::VOID), true),
            ast.types.template_specialization(outer, values, None, false),
        ]
    };
    let left = targets(QualType::INT);
    let right = targets(QualType::VOID);
    let sm = SourceManager::new();
    let input = Input { ast: &ast, sm: &sm, subject_path: &|_| Vec::new(), inclusions: None };
    let rules = RuleTable::empty();
    let digest = |ty| {
        let result = crate::expr_dep::conversion_type_digest(&mut Walk::new(&input, &rules), ty);
        assert_eq!(result.cause, None);
        result.digest
    };
    assert_eq!(ast.types.canonical(seven), ast.types.canonical(eight));
    assert_ne!(digest(seven), digest(eight), "alias value 7 vs 8");
    for ((a, b), case) in left.into_iter().zip(right).zip([
        "class pack",
        "alias pack",
        "alias value type",
        "class value type",
    ]) {
        assert_eq!(ast.types.canonical(a), ast.types.canonical(b), "{case}");
        assert_ne!(digest(a), digest(b), "{case}");
    }
}

/// spec/landed/digest/WP-467.md: the walk enters a typedef's underlying
/// type, so a member typedef's alias argument is the use's operand too.
#[test]
fn wp467_alias_operand_is_kept_through_a_typedef() {
    let digest = |member: &str| {
        let source = format!(
            "template<class...> using void_t = void;\n\
             template<class T> struct H {{\n\
               typedef void_t<typename T::{member}> V;\n\
               void f(T t) {{ (void)t.operator V *(); }}\n\
             }};\n"
        );
        let units = units(&source);
        let f = units.iter().find(|(n, _)| n.ends_with("::f(type-parameter-0-0)"));
        let (_, unit) = f.unwrap_or_else(|| panic!("{:?}", units.keys()));
        assert!(unit.causes.is_empty(), "{unit:?}");
        unit.digest
    };
    assert_ne!(digest("conv"), digest("missing"));
}

/// spec/landed/digest/WP-467.md: a level the walk does not enter (here a
/// member pointer, whose class drops the alias's argument) carries
/// `spelling/conversion-name`, as before.
#[test]
fn wp467_a_level_the_walk_does_not_enter_is_a_cause() {
    let source = "template<class...> using void_t = void;\n\
        template<class> struct W {};\n\
        template<class T> void observe(T t) { (void)t.operator int W<void_t<typename T::conv>>::*(); }\n";
    let units = units(source);
    let unit = &units["template <class> void observe(type-parameter-0-0)"];
    assert!(unit.causes.contains(&Cause::Unaccounted("spelling/conversion-name")), "{unit:?}");
}
