//! `walk::outcome_keys` on `<order>`'s operand unit (WP-355). The unit is of
//! key kind 35 with no entity and no read, so its outcome key carries no
//! `operands` word whatever the class of the miss it owes, and the
//! `verified-by-outcome` tier never admits it at R2 (`spec/verify.md` §4
//! step 5). The tests in `tests/template_head_spec_rows.rs` give that miss
//! its discarded class only after the walk (no Kiln record reaches that
//! class on `<order>` today), so this walk-level test is what pins the
//! word against a walk that would decide it by the cause.
//!
//! The tests after it pin the two other lines of that branch (WP-359): the
//! word is for key kind 35 only, whatever entity a unit of another kind
//! carries (`OutcomeKey::subst_kind`: empty otherwise), and an operand
//! unit is named by its `read` when it has one, else by its entity.

use slip_kiln::kiln::ast::{DeclId, RawId};
use slip_model::keys::{Key, KeyKind, Name, Parent, RuleTable};

use crate::Input;
use crate::operands::{SPEC_MISS, SPEC_MISS_DISCARDED};

#[test]
fn order_operand_unit_gets_no_operands_word_whatever_the_class_of_its_miss() {
    let files = [("main.cpp", "int x;\n")];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let rules = RuleTable::empty();
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let mut w = super::Walk::new(&input, &rules);
        // `<order>`'s operand unit as `operands::order` builds it: kind 35
        // under the order unit, no entity, no read.
        let mut u = crate::units::order_unit(&mut w);
        let key = Key {
            kind: KeyKind::Operands,
            parent: Parent::Unit(u.key),
            name: Name::Operands,
            disc: None,
        };
        u.key = w.key_id(&key);
        u.kind = KeyKind::Operands;
        assert!(u.entity.is_none() && u.read.is_none());
        for cause in [SPEC_MISS_DISCARDED, SPEC_MISS] {
            let all = vec![(u.key, vec![cause])];
            let o = super::outcome_keys(&w, std::slice::from_ref(&u), &all);
            assert_eq!(o.len(), 1);
            assert_eq!(o[0].kinds, [KeyKind::Operands], "{cause}: {:?}", o[0]);
            assert_eq!(o[0].subst_kind, "", "{cause}: <order> gets no operands word: {:?}", o[0]);
            assert_eq!(o[0].template, "", "{cause}: {:?}", o[0]);
        }
        // The same unit with an entity: the word, and a name only on the
        // discarded class. The setup above reaches the branch it pins.
        u.entity = DeclId::try_new(1);
        for (cause, named) in [(SPEC_MISS_DISCARDED, true), (SPEC_MISS, false)] {
            let all = vec![(u.key, vec![cause])];
            let o = super::outcome_keys(&w, std::slice::from_ref(&u), &all);
            assert_eq!(o[0].subst_kind, "operands", "{cause}: {:?}", o[0]);
            assert_eq!(!o[0].template.is_empty(), named, "{cause}: {:?}", o[0]);
        }
    })
    .expect("the snippet parses");
}

/// Runs `f` on a walk of a translation unit that declares `alpha` and
/// `beta`.
fn with_walk(f: impl FnOnce(&mut super::Walk<'_>) + Send) {
    let files = [("main.cpp", "int alpha;\nint beta;\n")];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let rules = RuleTable::empty();
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let mut w = super::Walk::new(&input, &rules);
        f(&mut w);
    })
    .expect("the snippet parses");
}

/// The declarations of `alpha` and of `beta` in [`with_walk`]'s unit.
fn alpha_and_beta(w: &super::Walk<'_>) -> (DeclId, DeclId) {
    let names: Vec<(DeclId, String)> = (1..64)
        .filter_map(DeclId::try_new)
        .filter(|&d| (d.raw() as usize) <= w.ast.decls.len())
        .map(|d| (d, crate::names::display_name(w.ast, d)))
        .collect();
    let find = |name: &str| names.iter().find(|(_, n)| n.contains(name)).expect(name).0;
    (find("alpha"), find("beta"))
}

/// A unit of another key kind than 35, with an entity, no substitution
/// part and only the discarded spec-row miss, gets neither the operands
/// word nor a name: only key kind 35 gets the word. Fails under a walk
/// that drops `u.kind == KeyKind::Operands` from the branch.
#[test]
fn non_operand_unit_with_an_entity_and_no_substitution_gets_no_operands_word() {
    with_walk(|w| {
        let mut u = crate::units::order_unit(w);
        assert_eq!(u.kind, KeyKind::Order);
        assert!(u.substitution().is_none());
        u.entity = DeclId::try_new(1);
        let all = vec![(u.key, vec![SPEC_MISS_DISCARDED])];
        let o = super::outcome_keys(w, std::slice::from_ref(&u), &all);
        assert_eq!(o[0].kinds, [KeyKind::Order], "{:?}", o[0]);
        assert_eq!(o[0].subst_kind, "", "only kind 35 gets the operands word: {:?}", o[0]);
        assert_eq!(o[0].template, "", "{:?}", o[0]);
    });
}

/// Every key kind other than 35 whose unit carries an entity: an entity
/// unit's kind (`keys::info`'s `Entity` and `Content` roles, and
/// `Decomposition` for a structured binding's variable), a part unit's
/// (`Resolved`, `DefaultArgument`, `demand::write_part`) and a
/// substitution unit's (`Substitution`, `subst.rs`). `Order` (the order
/// unit has none) and `ExplicitInstantiation` (no unit of that kind is
/// written) carry none.
const ENTITY_KINDS: [KeyKind; 32] = [
    KeyKind::Namespace,
    KeyKind::Class,
    KeyKind::Enumeration,
    KeyKind::Enumerator,
    KeyKind::Function,
    KeyKind::Variable,
    KeyKind::Field,
    KeyKind::Alias,
    KeyKind::ClassTemplate,
    KeyKind::FunctionTemplate,
    KeyKind::VariableTemplate,
    KeyKind::AliasTemplate,
    KeyKind::Concept,
    KeyKind::Specialisation,
    KeyKind::PartialSpecialisation,
    KeyKind::DeductionGuide,
    KeyKind::UsingDeclaration,
    KeyKind::UsingEnum,
    KeyKind::NamespaceAlias,
    KeyKind::Binding,
    KeyKind::Decomposition,
    KeyKind::UsingDirective,
    KeyKind::StaticAssert,
    KeyKind::Friend,
    KeyKind::FileScopeAsm,
    KeyKind::ConstevalBlock,
    KeyKind::Resolved,
    KeyKind::DefaultArgument,
    KeyKind::TemplateParamObject,
    KeyKind::UsingShadow,
    KeyKind::UnresolvedIfExists,
    KeyKind::Substitution,
];

/// For each of [`ENTITY_KINDS`]: a unit of that kind with no substitution
/// part and only the discarded spec-row miss gets no operands word and
/// no name, with an entity and a read (as the walk writes it), with an
/// entity alone and with a read alone. Fails under a walk whose branch
/// drops the kind-35 guard, or tests for an entity or a read in its stead.
#[test]
fn unit_of_each_entity_kind_but_operands_gets_no_operands_word() {
    with_walk(|w| {
        let (alpha, beta) = alpha_and_beta(w);
        let base = crate::units::order_unit(w);
        assert!(base.substitution().is_none());
        for kind in ENTITY_KINDS {
            for (entity, read) in
                [(Some(alpha), Some(beta)), (Some(alpha), None), (None, Some(beta))]
            {
                let mut u = base.clone();
                u.kind = kind;
                u.entity = entity;
                u.read = read;
                let all = vec![(u.key, vec![SPEC_MISS_DISCARDED])];
                let o = super::outcome_keys(w, std::slice::from_ref(&u), &all);
                let what = format!("{kind:?}, entity {entity:?}, read {read:?}: {:?}", o[0]);
                assert_eq!(o[0].kinds, [kind], "{what}");
                assert_eq!(o[0].subst_kind, "", "only kind 35 gets the operands word: {what}");
                assert_eq!(o[0].template, "", "{what}");
            }
        }
    });
}

/// An operand unit with both a read and an entity, on a key whose only
/// cause is the discarded spec-row miss, is named by its read, as its
/// owner's unit is. Fails under a walk that names `u.entity` first.
#[test]
fn operand_unit_is_named_by_its_read_before_its_entity() {
    with_walk(|w| {
        let (alpha, beta) = alpha_and_beta(w);
        assert_ne!(
            crate::names::display_name(w.ast, alpha),
            crate::names::display_name(w.ast, beta)
        );
        let mut u = crate::units::order_unit(w);
        let key = Key {
            kind: KeyKind::Operands,
            parent: Parent::Unit(u.key),
            name: Name::Operands,
            disc: None,
        };
        u.key = w.key_id(&key);
        u.kind = KeyKind::Operands;
        u.entity = Some(alpha);
        u.read = Some(beta);
        let all = vec![(u.key, vec![SPEC_MISS_DISCARDED])];
        let o = super::outcome_keys(w, std::slice::from_ref(&u), &all);
        assert_eq!(o[0].subst_kind, "operands", "{:?}", o[0]);
        assert_eq!(o[0].template, crate::names::display_name(w.ast, beta), "{:?}", o[0]);
        // With no read, the entity names it.
        u.read = None;
        let o = super::outcome_keys(w, std::slice::from_ref(&u), &all);
        assert_eq!(o[0].subst_kind, "operands", "{:?}", o[0]);
        assert_eq!(o[0].template, crate::names::display_name(w.ast, alpha), "{:?}", o[0]);
    });
}
