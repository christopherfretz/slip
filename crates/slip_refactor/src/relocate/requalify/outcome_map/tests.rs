use slip_kiln::ParseOptions;
use slip_kiln::kiln::definition_lookup::MergedEntity;
use slip_kiln::tree::Tree;

use super::*;
use crate::case_scratch::Scratch;

/// WP-986, `spec/landed/migrate/WP-986.md` §1. Each error of the front end's merge check
/// is told by its own name, a collision with its kind too, and each declaration by its
/// name. No declaration id is in a text.
#[test]
fn wp986_each_refusal_has_the_front_ends_word_and_the_names() {
    use DeclIdentityMoveError as Error;
    use DestinationCollisionKind::{Clash, OneEntity, SpecializationMayRebind};
    let scratch = Scratch::in_test_root_or_temp("wp986-refusals").unwrap();
    let main = b"namespace acme { int g(int); }
namespace legacy { int g(int); template <class T> int t(T); template <> int t(char); }\n";
    let tree = Tree::new(&scratch, "case", &[("m.cpp", &main[..])]).unwrap();
    let observer = tree.observer("m.cpp", "c++17", &[]);
    let (_, told) = tree
        .parse(&observer, &ParseOptions::default(), |unit| {
            let ast = unit.ast();
            let named = |name: &str| {
                let mut ids = ast.decls.ids();
                ids.find(|&d| slip_digest::display_name(ast, d) == name)
                    .unwrap_or_else(|| panic!("no {name}"))
            };
            let (incoming, existing) = (named("legacy::g(int)"), named("acme::g(int)"));
            let special = ast.decls.ids().find(|&d| ast.spec_info(d).is_some()).unwrap();
            let primary = ast.spec_info(special).unwrap().1.template;
            let name = |d| slip_digest::display_name(ast, d);
            let collision =
                |kind| refusal(ast, &Error::DestinationCollision { incoming, existing, kind });
            let mut told = vec![
                (collision(Clash), "DestinationCollision Clash".to_owned()),
                (
                    refusal(
                        ast,
                        &Error::DestinationAmbiguous { incoming, scope: ast.tu, existing },
                    ),
                    "DestinationAmbiguous".to_owned(),
                ),
                (
                    refusal(ast, &Error::DestinationInlineMismatch { incoming, existing }),
                    "DestinationInlineMismatch".to_owned(),
                ),
            ];
            for (entity, word) in [
                (MergedEntity::Function, "Function"),
                (MergedEntity::Variable, "Variable"),
                (MergedEntity::ClassOrEnum, "ClassOrEnum"),
                (MergedEntity::TypedefName, "TypedefName"),
                (MergedEntity::NamespaceAlias, "NamespaceAlias"),
            ] {
                let begin = format!("DestinationCollision OneEntity({word})");
                told.push((collision(OneEntity(entity)), begin));
            }
            for (said, begin) in told {
                assert_eq!(said, format!("{begin}: `legacy::g(int)` and `acme::g(int)`"));
            }
            let rebind = Error::DestinationCollision {
                incoming: special,
                existing,
                kind: SpecializationMayRebind { primary },
            };
            assert!(name(primary).starts_with("legacy::t"), "{}", name(primary));
            assert_ne!(name(special), name(primary));
            assert_eq!(
                refusal(ast, &rebind),
                format!(
                    "DestinationCollision SpecializationMayRebind: `{}` and `acme::g(int)`, \
                     primary `{}`",
                    name(special),
                    name(primary)
                )
            );
        })
        .unwrap();
    told.unwrap();
}
