//! The `c_homes` section, id 53 of a map shard (`spec/model.md` §8,
//! `spec/verify.md` §4.6): the namespaces that declare each entity with C
//! language linkage (WP-622).
//!
//! Plain data. The binary and JSON forms and the invariants are in `formats`.

use crate::Digest;
use crate::digests::GroupClass;

/// One namespace that declares an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CHome {
    /// The namespace's `KeyId`; `None` for the global namespace. All zero
    /// where the namespace has no determinate key: it equals no namespace.
    pub namespace: Option<Digest>,
    /// The entity's definition is in it.
    pub defines: bool,
}

/// An entity with C language linkage that some namespace other than the
/// global one declares.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CEntity {
    pub key: Digest,
    /// Its different namespaces, in the order its declarations first name
    /// them; not empty, and not the global namespace alone.
    pub homes: Vec<CHome>,
}

/// One namespace that declares an entity, in an image digested with rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedHome {
    /// The namespaces of the pre-image that it stands for (as
    /// [`CHome::namespace`]); none for one that stands for no namespace.
    pub stands_for: Vec<Option<Digest>>,
    pub defines: bool,
}

/// An entity with C language linkage that has a unit, with the group of the
/// unit and all its namespaces, the global one as well.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedEntity {
    pub key: Digest,
    pub class: GroupClass,
    pub file: Vec<u8>,
    pub homes: Vec<PlacedHome>,
    /// The declaration says where the entity is declared: it has a rule for
    /// a namespace, or a line for the entity.
    pub told: bool,
}

/// The `c_homes` section of an image digested without rules, whose homes
/// each stand for themselves; `None` when it would be empty.
pub fn section(entities: &[PlacedEntity]) -> Option<Vec<CEntity>> {
    let list: Vec<CEntity> = entities
        .iter()
        .map(|e| CEntity {
            key: e.key,
            homes: e
                .homes
                .iter()
                .map(|h| CHome {
                    namespace: h.stands_for.first().map_or(Some(Digest([0; 32])), |&ns| ns),
                    defines: h.defines,
                })
                .collect(),
        })
        .filter(|e| e.homes.iter().any(|h| h.namespace.is_some()))
        .collect();
    (!list.is_empty()).then_some(list)
}
