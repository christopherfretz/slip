//! A dependent name's closed definition set contains destination identities.
//! Re-encode the original lookup rows when a repair changes those destinations.
use std::collections::{BTreeMap, BTreeSet};

use slip_digest::map::with_input;
use slip_digest::query::Keys;
use slip_digest::spelling::definition_set_key_after_move;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DeclIdentityMoveError, NamespaceRename,
};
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
        ConflictingSelection, DestinationAmbiguous, DestinationCollision, InvalidNamespacePath,
        InvalidRetainedSpecialization, InvalidSelection, SpecializationWithoutTemplate, Unkeyable,
    };
    match error {
        InvalidNamespacePath => None,
        InvalidSelection(d)
        | InvalidRetainedSpecialization(d)
        | ConflictingSelection(d)
        | SpecializationWithoutTemplate(d)
        | Unkeyable(d) => Some(d),
        DestinationAmbiguous { incoming, .. } | DestinationCollision { incoming, .. } => {
            Some(incoming)
        }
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
        let movement = DeclIdentityMove::new(
            ast,
            unit.sm(),
            rename,
            &moved.into_iter().collect::<Vec<_>>(),
            &retained.into_iter().collect::<Vec<_>>(),
        )
        .map_err(|error| {
            subject(error)
                .and_then(|d| {
                    let entity = ast.entity_key(ast.described_template(d).unwrap_or(d));
                    let holder = namespace_scope_unit(ast, &keys, entity);
                    keys.unit_id(holder).ok()
                })
                .map_or(Failure::Unavailable, Failure::Unit)
        })?;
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
            // spell.rs:672,710 restrict these offers to exact file or argument ranges.
            if range.tier == Tier::MacroBody {
                continue;
            }
            let at = ((input.subject_path)(range.file), range.lo, range.hi);
            if sites.contains(&at) {
                let key =
                    definition_set_key_after_move(&movement, id).ok_or(Failure::Unavailable)?;
                if result.insert(at, key).is_some_and(|old| range.tier == Tier::File || old != key)
                {
                    return Err(Failure::Unavailable);
                }
            }
        }
        Ok(result)
    })
    .map_err(|_| Failure::Unavailable)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;
    use slip_kiln::kiln::definition_lookup::DeclIdentityMoveError as Error;
    use slip_kiln::{ParseOptions, tree::Tree};

    #[test]
    fn wp527_recheck_requires_one_key_for_the_argument() {
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        for (name, scope) in [("same", ""), ("changed", "namespace legacy = Other;")] {
            let scratch = Scratch::in_test_root_or_temp("wp527-recheck").unwrap();
            let source = format!(
                "namespace legacy {{ template<class T> int pick(T); }}
namespace Other {{ template<class T> int pick(T); }}
#define BOTH(c) do {{ (void)(c); {{ {scope} return (c); }} }} while(false)
template<class T> int call(T x) {{ BOTH(legacy::pick(x)); }}"
            );
            let tree = Tree::new(&scratch, name, &[("m.cpp", source.as_bytes())]).unwrap();
            let observer = tree.observer("m.cpp", "c++20", &[]);
            let mut options = ParseOptions::default();
            options.written = true;
            options.pp_record = true;
            let (_, ran) = tree
                .parse(&observer, &options, |unit| {
                    let file = with_input(unit, &<[u8]>::to_vec, |input| {
                        let range = unit
                            .ast()
                            .written_refs
                            .iter()
                            .find_map(|(id, row)| {
                                let span = slip_kiln::written::expression_name_span(unit, id)?;
                                let range = file_range_of_span_in(&unit.tokens(), span)?;
                                (row.role == RefRole::Expr && range.tier == Tier::MacroArgument)
                                    .then_some(range)
                            })
                            .unwrap();
                        (input.subject_path)(range.file)
                    })
                    .unwrap();
                    let lo = u32::try_from(source.rfind("legacy::pick").unwrap()).unwrap();
                    let sites = BTreeSet::from([(file, lo, lo + 12)]);
                    let keys = recheck_definitions(unit, &rule, &BTreeSet::new(), &sites);
                    if scope.is_empty() {
                        assert_eq!(keys.unwrap().len(), 1);
                    } else {
                        assert_eq!(keys, Err(Failure::Unavailable));
                    }
                })
                .unwrap();
            ran.unwrap();
        }
    }

    #[test]
    fn wp465_only_the_incoming_declaration_is_the_subject() {
        let d = DeclId::new(1);
        let other = DeclId::new(2);
        for error in [
            Error::InvalidSelection(d),
            Error::InvalidRetainedSpecialization(d),
            Error::ConflictingSelection(d),
            Error::SpecializationWithoutTemplate(d),
            Error::Unkeyable(d),
            Error::DestinationCollision { incoming: d, existing: other },
            Error::DestinationAmbiguous { incoming: d, scope: other },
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
}
