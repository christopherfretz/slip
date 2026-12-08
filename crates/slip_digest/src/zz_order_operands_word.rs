//! Review probe (WP-355): `<order>`'s operand unit gets no `operands` word
//! from `outcome_keys`, whatever the class of the miss it owes. The tests
//! in `tests/template_head_spec_rows.rs` give the miss its discarded class
//! only after the walk (no Kiln record reaches that class on `<order>`
//! today), so they cannot see a walk that decides the word by the cause.

use slip_model::keys::{Key, KeyKind, Name, Parent, RuleTable};

use crate::Input;
use crate::operands::{SPEC_MISS, SPEC_MISS_DISCARDED};

#[test]
fn zz_order_operand_unit_gets_no_word_whatever_the_class_of_its_miss() {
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
    })
    .expect("the snippet parses");
}
