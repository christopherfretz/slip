//! A dependent name's closed definition set contains destination identities.
//! Re-encode the original lookup rows when a repair changes those destinations.
use std::collections::{BTreeMap, BTreeSet, HashSet};

use slip_digest::map::with_input;
use slip_digest::query::Keys;
use slip_digest::spelling::definition_set_key_after_move;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_kiln::kiln::definition_lookup::{DeclIdentityMoveError, NamespaceRename};
use slip_kiln::ranges::{Tier, file_range_of_span_in};
use slip_model::Digest;
use slip_model::migrate::MigrateRule;

use super::{NsCache, namespace_scope_unit, spell, world};

/// File path and half-open byte range of an original dependent expression name.
pub type DefinitionSite = (Vec<u8>, u32, u32);

/// A selective move can fail on a particular declaration. Only a
/// namespace-scope unit named by Kiln is evidence for a repair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Unit(Digest),
    Unavailable,
}

fn subject(error: DeclIdentityMoveError) -> Option<DeclId> {
    use DeclIdentityMoveError::{
        ConflictingSelection, DestinationAmbiguous, DestinationCollision,
        DestinationInlineMismatch, InvalidNamespacePath, InvalidRetainedSpecialization,
        InvalidSelection, InvalidStay, SpecializationWithoutTemplate, StayInUnnamedNamespace,
        StayIsSpecialization, Unkeyable,
    };
    match error {
        InvalidNamespacePath | DeclIdentityMoveError::UndecidedQualifier { .. } => None,
        InvalidSelection(d)
        | InvalidStay(d)
        | StayInUnnamedNamespace(d)
        | StayIsSpecialization(d)
        | InvalidRetainedSpecialization(d)
        | ConflictingSelection(d)
        | SpecializationWithoutTemplate(d)
        | Unkeyable(d) => Some(d),
        DestinationAmbiguous { incoming, .. }
        | DestinationCollision { incoming, .. }
        | DestinationInlineMismatch { incoming, .. } => Some(incoming),
    }
}

/// Return only unique, closed definition sets from the original written rows.
/// The movement is selected by the current namespace-scope units, including
/// file-scoped local keys. No candidate is inferred from the new spelling.
///
/// # Errors
/// Reports an unavailable digest input or an invalid selective movement.
pub fn recheck_definitions(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    movers: &BTreeSet<Digest>,
    sites: &BTreeSet<DefinitionSite>,
) -> Result<BTreeMap<DefinitionSite, Digest>, Failure> {
    let ast = unit.ast();
    let (from, to) = spell::namespace_paths(rule).ok_or(Failure::Unavailable)?;
    let rename = NamespaceRename { from: &from, to: &to };
    with_input(unit, &<[u8]>::to_vec, |input| {
        let mut keys = Keys::new(input);
        let mut ns = NsCache::new(rule);
        let mut moved = BTreeSet::new();
        let mut retained = BTreeSet::new();
        for decl in world::identity_declarations(ast).filter(|&d| ns.under_from(ast, d)) {
            let entity = ast.entity_key(ast.described_template(decl).unwrap_or(decl));
            let holder = namespace_scope_unit(ast, &keys, entity);
            if keys.unit_id(holder).is_ok_and(|k| movers.contains(&k)) {
                moved.insert(entity);
            } else if ast.partial_spec_info(entity).is_some() || ast.spec_info(entity).is_some() {
                retained.insert(entity);
            }
        }
        let movement = world::select(
            ast,
            unit.sm(),
            rename,
            &mut moved.into_iter().collect(),
            &retained.into_iter().collect::<Vec<_>>(),
        )
        .map_err(|error| {
            subject(error)
                .and_then(|d| {
                    // Kiln checks destinations on canonical selections. The
                    // unit walk also maps patterns to templates via Keys::entity.
                    let entity = ast.entity_key(d);
                    let holder = namespace_scope_unit(ast, &keys, entity);
                    keys.unit_id(holder).ok()
                })
                .map_or(Failure::Unavailable, Failure::Unit)
        });
        let named = match &movement {
            Ok(_) => HashSet::new(),
            Err(_) => world::named_by_old_root(ast, rule),
        };
        let mut result = BTreeMap::new();
        for (id, row) in ast.written_refs.iter() {
            if row.role != RefRole::Expr {
                continue;
            }
            let Some(range) = slip_kiln::written::expression_name_span(unit, id)
                .and_then(|span| file_range_of_span_in(&unit.tokens(), span))
            else {
                continue;
            };
            if range.tier != Tier::File {
                continue;
            }
            let at = ((input.subject_path)(range.file), range.lo, range.hi);
            if sites.contains(&at) {
                let key = match &movement {
                    Ok(movement) => {
                        definition_set_key_after_move(movement, id).ok_or(Failure::Unavailable)
                    }
                    Err(failure) => {
                        spell::unplanned_key(unit, id, rule, rename, &named).ok_or(*failure)
                    }
                }?;
                // A place that the unit reads more than once has one answer (WP-1132).
                if result.insert(at, key).is_some_and(|other| other != key) {
                    return Err(Failure::Unavailable);
                }
            }
        }
        // Without a movement, a site with no key gets the reason for that.
        match movement {
            Err(failure) if sites.is_empty() || result.len() < sites.len() => Err(failure),
            _ => Ok(result),
        }
    })
    .map_err(|_| Failure::Unavailable)?
}

#[cfg(test)]
mod tests {
    use slip_digest::spelling::definition_set_key;

    use super::*;
    use crate::case_scratch::Scratch;
    use slip_kiln::kiln::definition_lookup::{
        DeclIdentityMoveError as Error, DestinationCollisionKind, MergedEntity,
    };
    use slip_kiln::{ParseOptions, tree::Tree};

    #[test]
    fn wp465_only_the_incoming_declaration_is_the_subject() {
        let d = DeclId::new(1);
        let other = DeclId::new(2);
        for error in [
            Error::InvalidSelection(d),
            Error::InvalidStay(d),
            Error::StayInUnnamedNamespace(d),
            Error::StayIsSpecialization(d),
            Error::InvalidRetainedSpecialization(d),
            Error::ConflictingSelection(d),
            Error::SpecializationWithoutTemplate(d),
            Error::Unkeyable(d),
            Error::DestinationCollision {
                incoming: d,
                existing: other,
                kind: DestinationCollisionKind::Clash,
            },
            Error::DestinationCollision {
                incoming: d,
                existing: other,
                kind: DestinationCollisionKind::OneEntity(MergedEntity::Function),
            },
            Error::DestinationInlineMismatch { incoming: d, existing: other },
            Error::DestinationCollision {
                incoming: d,
                existing: other,
                kind: DestinationCollisionKind::SpecializationMayRebind { primary: other },
            },
            Error::DestinationAmbiguous { incoming: d, scope: other, existing: other },
        ] {
            assert_eq!(subject(error), Some(d), "{error:?}");
        }
        assert_eq!(subject(Error::InvalidNamespacePath), None);
    }

    #[test]
    fn wp465_split_movement_names_the_specialization_not_the_primary() {
        let scratch = Scratch::in_test_root_or_temp("wp465-split").unwrap();
        let tree = Tree::new(
            &scratch, "split",
            &[("m.cpp",b"namespace legacy { template<class T> struct A {}; template<> struct A<int> {}; }\n")],
        ).unwrap();
        let observer = tree.observer("m.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.written = true;
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let (_, ran) = tree
            .parse(&observer, &options, |unit| {
                let ast = unit.ast();
                let (primary, spec) = with_input(unit, &<[u8]>::to_vec, |input| {
                    let mut keys = Keys::new(input);
                    let (spec, template) = ast
                        .decls
                        .ids()
                        .find_map(|d| ast.spec_info(d).map(|(_, s)| (d, s.template)))
                        .unwrap();
                    (keys.unit_id(template).unwrap(), keys.unit_id(spec).unwrap())
                })
                .unwrap();
                assert_ne!(primary, spec);
                let run = |live| recheck_definitions(unit, &rule, &live, &BTreeSet::new());
                assert_eq!(run(BTreeSet::from([spec])), Err(Failure::Unit(spec)));
                assert!(run(BTreeSet::from([primary, spec])).is_ok());
                assert!(run(BTreeSet::new()).is_ok());
            })
            .unwrap();
        ran.unwrap();
    }

    /// `using acme::Dep;` in the old root comes to stand beside the class it names.
    /// It is no part of the movement, and the reader has every key that it has
    /// without that line (WP-793).
    /// A reader without a movement still knows the sets that no movement
    /// changes. For any other set the answer is the reason for the collision.
    /// `acme::look` is the template of `fourth`, and `using third::look;` brings
    /// another one of the same signature to `acme`. The front end refuses that move.
    /// What `acme` only sees through using-directives refuses no move (WP-986): the
    /// reader `directive` has a movement and a key for each set.
    #[test]
    fn wp798_without_a_movement_only_an_unmoved_set_has_a_key() {
        let body = "namespace lib { template<class T> T mv(T &); }
namespace legacy { namespace d { template<class T> T tw(T); using lib::mv; }
template<class T> void f(T y) { lib::mv(y); d::tw(y); d::mv(y); } }
";
        let beside = format!(
            "namespace acme {{ struct Dep {{}}; }}\nnamespace legacy {{ using acme::Dep; }}\n{body}"
        );
        let reaches = |parameter: &str, there: &str| {
            format!(
                "namespace third {{ template<class T> T look(T); }}\n\
                 namespace fourth {{ template<class T> T look({parameter}); }}\n\
                 namespace acme {{ {there} }}\n\
                 namespace legacy {{ using third::look; }}\n{body}\
                 namespace legacy {{ template<class T> void g(T y) {{ acme::look(y); }} }}\n"
            )
        };
        let directive = reaches("T *", "using namespace third; using namespace fourth;");
        let clash = reaches("T", "using fourth::look;");
        for standard in ["c++17", "c++23"] {
            let scratch = Scratch::in_test_root_or_temp("wp798-recheck").unwrap();
            let files = [
                ("moves.cpp", body.as_bytes()),
                ("beside.cpp", beside.as_bytes()),
                ("directive.cpp", directive.as_bytes()),
                ("clash.cpp", clash.as_bytes()),
            ];
            let tree = Tree::new(&scratch, "recheck", &files).unwrap();
            let [with, beside, directive, clash] = files.map(|(main, _)| {
                let observer = tree.observer(main, standard, &[]);
                let mut options = ParseOptions::default();
                options.written = true;
                options.pp_record = true;
                options.odr_uses = true;
                tree.parse(&observer, &options, answers).unwrap().1.unwrap()
            });
            // With a movement every set has a key.
            let [mv, tw, by_using] = ["lib::mv", "d::tw", "d::mv"]
                .map(|name| with.1.iter().find(|(text, _)| text == name).unwrap().1.unwrap());
            assert!(with.0.is_ok() && mv != tw, "{standard}: {with:?}");
            // `lib::mv` is one choice, with or without a using-declaration (WP-967).
            assert_eq!(mv, by_using, "{standard}: {with:?}");
            // Without one the key of an unmoved set is the same.
            assert_eq!(with.2, Ok(with.1.len()), "{standard}");
            assert_eq!(beside, with, "{standard}");
            assert!(directive.0.is_ok(), "{standard}: {directive:?}");
            assert_eq!(directive.2, Ok(4), "{standard}");
            assert!(directive.1.iter().all(|(_, key)| key.is_ok()), "{standard}: {directive:?}");
            let why = clash.0.unwrap_err();
            assert!(matches!(why, Failure::Unit(_)), "{standard}: {why:?}");
            // One set without a key takes the others with it.
            assert_eq!(clash.2, Err(why), "{standard}");
            assert_eq!(clash.1.len(), 4, "{standard}");
            for (name, answer) in clash.1 {
                let expected = if name == "lib::mv" { Ok(mv) } else { Err(why) };
                assert_eq!(answer, expected, "{standard} {name}");
            }
        }
    }

    /// `acme::look` finds one function through a using-directive, and `using
    /// third::look;` moves to `acme` and names the same one. The call had no key
    /// before WP-967. The earlier end rested on a refused construction of the move.
    /// Now the reader has a movement, and each key that it states is the key of the
    /// same call in the image.
    #[test]
    fn wp967_a_using_declaration_of_what_the_destination_reaches_leaves_every_key() {
        let source = "namespace third { template<class T> T look(T); }
namespace acme { using namespace third; }
namespace legacy { using third::look; template<class T> T own(T);
template<class T> void g(T y) { acme::look(y); legacy::own(y); } }
";
        let image = source.replace("legacy", "acme");
        for standard in ["c++17", "c++20", "c++23"] {
            let scratch = Scratch::in_test_root_or_temp("wp967-recheck").unwrap();
            let files = [("source.cpp", source.as_bytes()), ("image.cpp", image.as_bytes())];
            let tree = Tree::new(&scratch, "recheck", &files).unwrap();
            let mut options = ParseOptions::default();
            options.written = true;
            options.pp_record = true;
            options.odr_uses = true;
            let observer = tree.observer("source.cpp", standard, &[]);
            let (movement, stated, _) =
                tree.parse(&observer, &options, answers).unwrap().1.unwrap();
            let observer = tree.observer("image.cpp", standard, &[]);
            let found = tree.parse(&observer, &options, image_keys).unwrap().1.unwrap();
            assert_eq!(movement, Ok(()), "{standard}");
            let stated: Vec<_> = stated.into_iter().map(|(_, key)| key.ok()).collect();
            assert_eq!(stated.len(), 2, "{standard}");
            assert!(stated.iter().all(Option::is_some), "{standard}: {stated:?}");
            assert_eq!(stated, found, "{standard}");
        }
    }

    /// The key of the set that each qualified call finds. The image has neither
    /// namespace of the rename, so each declaration has the key of where it is.
    fn image_keys(unit: &Unit<'_>) -> Vec<Option<Digest>> {
        let ast = unit.ast();
        let rename = NamespaceRename { from: &["legacy"], to: &["elsewhere"] };
        let mut keys: Vec<_> = ast
            .written_refs
            .iter()
            .filter(|(_, row)| row.role == RefRole::Expr)
            .filter_map(|(id, _)| {
                let span = slip_kiln::written::expression_name_span(unit, id)?;
                let at = file_range_of_span_in(&unit.tokens(), span)?;
                let text = &unit.sm().text(at.file)[at.lo as usize..at.hi as usize];
                text.contains("::").then(|| (at.lo, definition_set_key(unit, id, rename)))
            })
            .collect();
        keys.sort_unstable_by_key(|(lo, _)| *lo);
        keys.into_iter().map(|(_, key)| key).collect()
    }

    /// The declarations under the old root.
    fn every_mover(unit: &Unit<'_>, rule: &MigrateRule) -> BTreeSet<Digest> {
        let ast = unit.ast();
        with_input(unit, &<[u8]>::to_vec, |input| {
            let mut keys = Keys::new(input);
            let mut ns = NsCache::new(rule);
            world::identity_declarations(ast)
                .filter(|&d| ns.under_from(ast, d))
                .filter_map(|d| {
                    let holder = namespace_scope_unit(ast, &keys, ast.entity_key(d));
                    keys.unit_id(holder).ok()
                })
                .collect()
        })
        .unwrap()
    }

    /// WP-1132 (`spec/landed/migrate/WP-1132.md`): a place that a unit reads more than once has
    /// one answer. Both class templates find `legacy::own::pick` by the line, so the movement gives
    /// both readings one key. Another `own::pick` in the second namespace is another set,
    /// and the place has no key then.
    #[test]
    fn wp1132_a_place_read_twice_is_rechecked_as_one() {
        let program = |other: &str| {
            format!(
                "namespace legacy {{ namespace own {{ template<class T> int pick(T); }} }}\n\
                 namespace legacy {{ namespace a {{ template<class T> struct A {{\n\
                 #include \"line.inc\"\n}}; }} }}\n\
                 namespace legacy {{ namespace b {{ {other} template<class T> struct B {{\n\
                 #include \"line.inc\"\n}}; }} }}\n"
            )
        };
        let (one, two) = (program(""), program("namespace own { template<class T> int pick(T); }"));
        let line: &str = "int get(T t) { return own::pick(t); }\n";
        let files = [
            ("one.cpp", one.as_bytes()),
            ("two.cpp", two.as_bytes()),
            ("line.inc", line.as_bytes()),
        ];
        let scratch = Scratch::in_test_root_or_temp("wp1132-recheck").unwrap();
        let tree = Tree::new(&scratch, "recheck", &files).unwrap();
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        options.odr_uses = true;
        let ask = |main| {
            let observer = tree.observer(main, "c++20", &[]);
            let ran = tree.parse(&observer, &options, |unit| {
                let lo = u32::try_from(line.find("own").unwrap()).unwrap();
                let refs = &unit.ast().written_refs;
                let at = refs.iter().filter_map(|(id, _)| {
                    let span = slip_kiln::written::expression_name_span(unit, id)?;
                    let at = file_range_of_span_in(&unit.tokens(), span)?;
                    (unit.sm().text(at.file) == line && at.lo == lo).then_some(at)
                });
                let at: Vec<_> = at.collect();
                assert_eq!(at.len(), 2, "two readings of one place");
                let site = with_input(unit, &<[u8]>::to_vec, |input| {
                    ((input.subject_path)(at[0].file), at[0].lo, at[0].hi)
                });
                let rule = MigrateRule::parse("legacy", "acme").unwrap();
                let sites = BTreeSet::from([site.unwrap()]);
                recheck_definitions(unit, &rule, &every_mover(unit, &rule), &sites)
            });
            ran.unwrap().1.unwrap()
        };
        assert_eq!(ask("one.cpp").map(|keys| keys.len()), Ok(1));
        assert_eq!(ask("two.cpp"), Err(Failure::Unavailable));
    }

    /// The answer for no site, for each qualified call alone, and how many keys
    /// the calls have together.
    type Answers =
        (Result<(), Failure>, Vec<(String, Result<Digest, Failure>)>, Result<usize, Failure>);

    /// Everything under the old root moves.
    fn answers(unit: &Unit<'_>) -> Answers {
        let ast = unit.ast();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let movers = every_mover(unit, &rule);
        let sites = with_input(unit, &<[u8]>::to_vec, |input| {
            let sites: Vec<DefinitionSite> = ast
                .written_refs
                .iter()
                .filter(|(_, row)| row.role == RefRole::Expr)
                .filter_map(|(id, _)| slip_kiln::written::expression_name_span(unit, id))
                .filter_map(|span| file_range_of_span_in(&unit.tokens(), span))
                .map(|at| ((input.subject_path)(at.file), at.lo, at.hi))
                .collect();
            sites
        })
        .unwrap();
        let text = |at: &DefinitionSite| {
            let file = unit.main_file().unwrap();
            unit.sm().text(file)[at.1 as usize..at.2 as usize].to_owned()
        };
        let ask = |sites| recheck_definitions(unit, &rule, &movers, &sites);
        let calls: BTreeSet<_> = sites.into_iter().filter(|at| text(at).contains("::")).collect();
        let each = calls
            .iter()
            .map(|at| (text(at), ask(BTreeSet::from([at.clone()])).map(|keys| keys[at])))
            .collect();
        (ask(BTreeSet::new()).map(|_| ()), each, ask(calls).map(|keys| keys.len()))
    }
}
