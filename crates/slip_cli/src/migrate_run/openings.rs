//! The destination's openings that a run's declaration names
//! (`spec/verify.md` §2.1, `docs/wp/WP-660.md`).
//!
//! Verify reads the post-image under the inverse of the run's rule. An owned
//! namespace that was there before the move is then a namespace of the old
//! code only when the declaration says so: through an entity it lists as
//! existing, or through an opening it lists. Without either, verify reports the
//! namespace as removed and the gate rejects the reader. The openings come
//! from the owned lists of the readers' pre-image maps, which hold them as the
//! front end declared them.

use std::collections::BTreeSet;
use std::collections::btree_map::{BTreeMap, Entry};

use slip_exec::store::Store;
use slip_model::declared::{Declared, ExistingLocal, ExistingOpening};
use slip_model::keys::Parent;
use slip_model::migrate::{MigrateRule, namespace_parent};
use slip_model::owned_lists::OwnedList;
use slip_model::{Digest, Shard};

use crate::commands::{self, Failure, Result};

/// One namespace at or below the destination in one owned file.
struct Space {
    key: Digest,
    /// The namespace around it, `None` for the destination itself.
    parent: Option<Digest>,
    opened: bool,
    /// The entities listed directly under it, as in `OwnedList`.
    wide: Vec<Digest>,
    local: Vec<Digest>,
}

/// What an owned list holds at and below the destination.
struct Below {
    file: Vec<u8>,
    spaces: Vec<Space>,
}

impl Below {
    fn new(list: OwnedList, to: &[Vec<u8>]) -> Below {
        let Parent::Unit(destination) = namespace_parent(to) else {
            return Below { file: list.file, spaces: Vec::new() };
        };
        // Closed under parents, so the chain of a space is in the list.
        let parents: BTreeMap<Digest, Parent> =
            list.spaces.iter().map(|sp| (sp.space.id(), sp.space.parent)).collect();
        let below = |mut key: Digest| {
            // One step per namespace: a chain longer than the list is a cycle.
            for _ in 0..=parents.len() {
                if key == destination {
                    return true;
                }
                match parents.get(&key) {
                    Some(Parent::Unit(parent)) => key = *parent,
                    _ => return false,
                }
            }
            false
        };
        let spaces = list
            .spaces
            .into_iter()
            .filter_map(|sp| {
                let key = sp.space.id();
                below(key).then(|| Space {
                    key,
                    parent: match sp.space.parent {
                        Parent::Unit(parent) if key != destination => Some(parent),
                        _ => None,
                    },
                    opened: sp.opened,
                    wide: sp.wide.into_iter().map(|e| e.key).collect(),
                    local: sp.local.into_iter().map(|e| e.key).collect(),
                })
            })
            .collect();
        Below { file: list.file, spaces }
    }

    /// What an entity that `declared` lists as existing keeps here, and what
    /// is opened here and not kept.
    fn held(&self, declared: &Declared) -> Held {
        let parents: BTreeMap<Digest, Option<Digest>> =
            self.spaces.iter().map(|sp| (sp.key, sp.parent)).collect();
        let mut kept = BTreeSet::new();
        for space in &self.spaces {
            let wide = |key| declared.existing().binary_search(key).is_ok();
            let local = |&key| {
                let entry = ExistingLocal { key, file: self.file.clone() };
                declared.existing_local().binary_search(&entry).is_ok()
            };
            if space.wide.iter().any(wide) || space.local.iter().any(local) {
                let mut around = Some(space.key);
                while let Some(key) = around.filter(|key| kept.insert(*key)) {
                    around = parents.get(&key).copied().flatten();
                }
            }
        }
        let open = self.spaces.iter().filter(|sp| sp.opened && !kept.contains(&sp.key));
        let open = open.map(|sp| sp.key).collect();
        Held { kept, open }
    }
}

/// The namespaces of one file, for one declaration.
struct Held {
    /// Those an existing entity is directly in, and those around them.
    kept: BTreeSet<Digest>,
    /// The others that the file opens.
    open: Vec<Digest>,
}

/// The owned openings at and below the destination, by pre-image.
#[derive(Default)]
pub(super) struct Openings {
    /// Each owned list read so far.
    lists: BTreeMap<Digest, Below>,
    /// By the round of the pre-image maps: the readers' lists that hold
    /// something at or below the destination. Readers with the same lists
    /// count once.
    rounds: BTreeMap<u64, BTreeSet<Vec<Digest>>>,
}

impl Openings {
    /// Take the owned lists of one reader's pre-image map of `round`. A map
    /// without complete lists has none: its reader keeps the answer it had.
    pub fn read(
        &mut self,
        store: &Store,
        rule: &MigrateRule,
        files: Digest,
        round: u64,
        pre: &Shard,
    ) -> Result<()> {
        let mut of_reader = Vec::new();
        for &id in crate::verify_job::complete_owned_lists(pre, files).unwrap_or_default() {
            let below = match self.lists.entry(id) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let bad =
                        |e: String| Failure::Input(format!("migrate run: owned list {id}: {e}"));
                    let bytes = store
                        .read_blob(&id)
                        .map_err(|e| commands::store_failure(store.root(), &e))?
                        .ok_or_else(|| bad("missing from the store".to_owned()))?;
                    let list = OwnedList::from_bytes(&bytes).map_err(|e| bad(e.to_string()))?;
                    entry.insert(Below::new(list, &rule.to))
                }
            };
            if !below.spaces.is_empty() {
                of_reader.push(id);
            }
        }
        if !of_reader.is_empty() {
            self.rounds.entry(round).or_default().insert(of_reader);
        }
        Ok(())
    }

    /// `declared`, with the openings of the pre-image of `round` that nothing
    /// else in it keeps for some reader.
    pub fn declare(&self, round: u64, declared: Declared) -> Result<Declared> {
        let mut held: BTreeMap<Digest, Held> = BTreeMap::new();
        let mut openings = BTreeSet::new();
        for reader in self.rounds.get(&round).into_iter().flatten() {
            for id in reader {
                held.entry(*id).or_insert_with(|| self.lists[id].held(&declared));
            }
            let mut open = reader.iter().filter(|id| !held[*id].open.is_empty()).peekable();
            if open.peek().is_none() {
                continue;
            }
            // The entities of every file count: a header can hold the
            // resident of the namespace that the main file opens.
            let kept: BTreeSet<Digest> =
                reader.iter().flat_map(|id| &held[id].kept).copied().collect();
            for id in open {
                for &key in held[id].open.iter().filter(|key| !kept.contains(key)) {
                    openings.insert(ExistingOpening { key, file: self.lists[id].file.clone() });
                }
            }
        }
        declared
            .with_existing_openings(openings.into_iter().collect())
            .map_err(|e| Failure::Input(format!("migrate run: declared: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use slip_model::keys::{Key, KeyKind, Name};
    use slip_model::owned_lists::{Entry, Space as Listed};

    use super::*;

    const ENTITY: Digest = Digest([1; 32]);

    fn path(path: &str) -> Vec<Vec<u8>> {
        path.split("::").map(|name| name.as_bytes().to_vec()).collect()
    }

    fn key(name: &str) -> Digest {
        let Parent::Unit(key) = namespace_parent(&path(name)) else { unreachable!() };
        key
    }

    /// The namespace `name`, opened, with `wide` and `local` entities.
    fn space(name: &str, wide: &[Digest], local: &[Digest]) -> Listed {
        let mut path = path(name);
        let last = path.pop().unwrap();
        let entry = |&key: &Digest| Entry { key, line: 1, column: 1, name: String::new() };
        Listed {
            space: Key {
                kind: KeyKind::Namespace,
                parent: namespace_parent(&path),
                name: Name::Identifier(last),
                disc: None,
            },
            opened: true,
            wide: wide.iter().map(entry).collect(),
            local: local.iter().map(entry).collect(),
        }
    }

    fn list(file: &str, spaces: Vec<Listed>) -> Below {
        let list = OwnedList { scheme: 0, file: file.into(), spaces };
        Below::new(list, &path("acme"))
    }

    /// The openings declared for `readers`, as `<namespace>@<file>`.
    fn declared(readers: Vec<Vec<Below>>, declared: Declared) -> Vec<String> {
        let mut openings = Openings::default();
        for reader in readers {
            let mut ids = Vec::new();
            for below in reader {
                let id = Digest([u8::try_from(openings.lists.len()).unwrap(); 32]);
                openings.lists.insert(id, below);
                ids.push(id);
            }
            openings.rounds.entry(3).or_default().insert(ids);
        }
        assert_eq!(openings.declare(4, declared.clone()).unwrap(), declared, "another round");
        let names = ["acme", "acme::n", "acme::n::m"].map(|name| (key(name), name));
        let mut out: Vec<_> = (openings.declare(3, declared).unwrap().existing_openings().iter())
            .map(|o| {
                let name = names.iter().find(|(key, _)| *key == o.key).unwrap().1;
                format!("{name}@{}", String::from_utf8_lossy(&o.file))
            })
            .collect();
        out.sort();
        out
    }

    fn existing(wide: &[Digest], local: &[(Digest, &str)]) -> Declared {
        let local = local.iter().map(|&(key, file)| ExistingLocal { key, file: file.into() });
        Declared::none().with_existing(wide.to_vec(), local.collect()).unwrap()
    }

    #[test]
    fn only_the_destination_and_what_is_below_it_is_listed() {
        let names = ["acme::n::m", "acme::n", "acme", "legacy", "legacy::n", "acmes"];
        let spaces = names.iter().map(|name| space(name, &[], &[])).collect();
        assert_eq!(
            declared(vec![vec![list("f", spaces)]], Declared::none()),
            ["acme::n::m@f", "acme::n@f", "acme@f"]
        );
        let mut closed = space("acme", &[], &[]);
        closed.opened = false;
        let spaces = vec![closed, space("acme::n", &[], &[])];
        assert_eq!(declared(vec![vec![list("f", spaces)]], Declared::none()), ["acme::n@f"]);
    }

    #[test]
    fn an_entity_keeps_its_namespace_and_those_around_it() {
        let spaces = |wide: &[Digest], local: &[Digest]| {
            vec![list(
                "f",
                vec![
                    space("acme", &[], &[]),
                    space("acme::n", wide, local),
                    space("acme::n::m", &[], &[]),
                ],
            )]
        };
        let all = ["acme::n::m@f", "acme::n@f", "acme@f"];
        for (reader, with, expect) in [
            (spaces(&[ENTITY], &[]), existing(&[ENTITY], &[]), &all[..1]),
            (spaces(&[ENTITY], &[]), Declared::none(), &all[..]),
            (spaces(&[], &[ENTITY]), existing(&[], &[(ENTITY, "f")]), &all[..1]),
            // The entity of another file is another entity.
            (spaces(&[], &[ENTITY]), existing(&[], &[(ENTITY, "g")]), &all[..]),
        ] {
            assert_eq!(declared(vec![reader], with), expect);
        }
    }

    #[test]
    fn each_reader_is_asked_with_its_own_files() {
        let f = || list("f", vec![space("acme", &[], &[])]);
        let g = || list("g", vec![space("acme", &[ENTITY], &[])]);
        let with = || existing(&[ENTITY], &[]);
        assert!(declared(vec![vec![f(), g()]], with()).is_empty());
        assert_eq!(declared(vec![vec![f(), g()], vec![f()]], with()), ["acme@f"]);
    }
}
