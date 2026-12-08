//! `walk::outcome_keys` on `<order>`'s operand unit (WP-355). The unit is of
//! key kind 35 with no entity and no read, so its outcome key carries no
//! `operands` word whatever the class of the miss it owes, and the
//! `verified-by-outcome` tier never admits it at R2 (`spec/verify.md` §4
//! step 5). The tests in `tests/template_head_spec_rows.rs` give that miss
//! its discarded class only after the walk (no Kiln record reaches that
//! class on `<order>` today), so this walk-level test is what pins the
//! word against a walk that would decide it by the cause.

use slip_kiln::kiln::ast::DeclId;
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
