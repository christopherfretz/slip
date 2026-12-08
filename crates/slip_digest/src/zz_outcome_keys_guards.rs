//! Review probe: the two guards of `walk::outcome_keys`' operands branch
//! that no `slip_digest` test pins. `OutcomeKey::subst_kind` is `operands`
//! only for a key with an operand unit (key kind 35) of an entity, empty
//! otherwise; and the name it prints is that of the unit's `read` when it
//! has one (`u.read.or(u.entity)`).

use slip_kiln::kiln::ast::{DeclId, RawId};
use slip_model::keys::{Key, KeyKind, Name, Parent, RuleTable};

use crate::Input;
use crate::operands::SPEC_MISS_DISCARDED;

fn with_walk(f: impl FnOnce(&mut super::Walk<'_>)) {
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

/// Kills a walk that drops `u.kind == KeyKind::Operands`: a unit of
/// another kind, with an entity and no substitution, gets no word.
#[test]
fn zz_non_operand_unit_with_entity_gets_no_operands_word() {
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

/// Kills a walk that names `u.entity` instead of `u.read.or(u.entity)`.
#[test]
fn zz_operand_unit_is_named_by_its_read() {
    with_walk(|w| {
        // Two declarations whose names differ.
        let ids: Vec<DeclId> = (1..64)
            .filter_map(DeclId::try_new)
            .filter(|&d| (d.raw() as usize) <= w.ast.decls.len())
            .collect();
        let names: Vec<(DeclId, String)> =
            ids.into_iter().map(|d| (d, crate::names::display_name(w.ast, d))).collect();
        let a = names.iter().find(|(_, n)| n.contains("alpha")).expect("alpha").0;
        let b = names.iter().find(|(_, n)| n.contains("beta")).expect("beta").0;
        let mut u = crate::units::order_unit(w);
        let key = Key {
            kind: KeyKind::Operands,
            parent: Parent::Unit(u.key),
            name: Name::Operands,
            disc: None,
        };
        u.key = w.key_id(&key);
        u.kind = KeyKind::Operands;
        u.entity = Some(a);
        u.read = Some(b);
        let all = vec![(u.key, vec![SPEC_MISS_DISCARDED])];
        let o = super::outcome_keys(w, std::slice::from_ref(&u), &all);
        assert_eq!(o[0].subst_kind, "operands", "{:?}", o[0]);
        assert_eq!(o[0].template, crate::names::display_name(w.ast, b), "{:?}", o[0]);
    });
}
