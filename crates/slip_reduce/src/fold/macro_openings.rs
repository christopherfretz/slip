//! Combine a shared replacement-list token's uses before admitting a write.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::migrate::{MacroOpeningFate, MacroOpeningUse, MacroWitness, ReadingFact};

#[derive(Default)]
pub(super) struct Facts {
    definitions: BTreeMap<Vec<u8>, BTreeMap<(u64, u64), Site>>,
    reading_groups: BTreeMap<Vec<u8>, Vec<(u32, usize)>>,
    declarations: Decisions,
}

#[derive(Default)]
struct Site {
    seen: BTreeSet<u32>,
    roots: BTreeSet<(Vec<u8>, u64)>,
    cause: Option<&'static str>,
    /// WP-258: the definition witness of every certified delivery, over every
    /// observer, and whether some delivery had no certificate.
    witnesses: BTreeSet<MacroWitness>,
    uncertified: bool,
}

/// A replacement-list token: the definition's file and the token's range.
pub(super) type HeaderToken = (Vec<u8>, u64, u64);

#[derive(Default)]
pub(super) struct Decisions {
    refusals: BTreeMap<Vec<u8>, BTreeMap<u64, &'static str>>,
    /// WP-258: root opening -> the replacement-list token that renames it.
    renames: BTreeMap<(Vec<u8>, u64), HeaderToken>,
}

impl Facts {
    pub(super) fn read(&mut self, file: &[u8], blob: u32, rows: Vec<MacroOpeningUse>) {
        let definitions = self.definitions.entry(file.to_vec()).or_default();
        for row in rows {
            match row.fate {
                MacroOpeningFate::ReadOnlyDefinition => {
                    self.declarations.note(file.to_vec(), row.lo, "read_only_definition");
                    continue;
                }
                MacroOpeningFate::MacroBraces => {
                    self.declarations.note(file.to_vec(), row.lo, "macro_brace");
                    continue;
                }
                _ => {}
            }
            let site = definitions.entry((row.lo, row.hi)).or_default();
            site.seen.insert(blob);
            let cause = match row.fate {
                MacroOpeningFate::Root { file, offset } => {
                    site.roots.insert((file, offset));
                    site.uncertified = true;
                    continue;
                }
                MacroOpeningFate::CertifiedRoot { file, offset, witness } => {
                    site.roots.insert((file, offset));
                    site.witnesses.insert(witness);
                    continue;
                }
                MacroOpeningFate::Unused => continue,
                MacroOpeningFate::OtherRole => "other_role",
                MacroOpeningFate::Pasted => "pasted",
                MacroOpeningFate::Stringized => "stringized",
                MacroOpeningFate::Dropped => "dropped",
                MacroOpeningFate::Invoked => "invoked",
                MacroOpeningFate::Directive => "directive_use",
                MacroOpeningFate::Unrecorded => "record_gap",
                MacroOpeningFate::ReadOnlyDefinition | MacroOpeningFate::MacroBraces => {
                    unreachable!("opening shapes do not describe a definition token")
                }
            };
            site.cause = Some(site.cause.map_or(cause, |old| old.min(cause)));
        }
    }

    pub(super) fn reading(&mut self, file: &[u8], blob: u32, group: usize) {
        self.reading_groups.entry(file.to_vec()).or_default().push((blob, group));
    }

    pub(super) fn decide(
        self,
        readings: &BTreeMap<Vec<u8>, Vec<(ReadingFact, u32)>>,
        all_movers: impl Fn(&[u8], u64) -> Option<bool>,
        can_write_file: impl Fn(&[u8]) -> bool,
    ) -> Decisions {
        let mut decisions = self.declarations;
        for (definition, sites) in self.definitions {
            for ((lo, hi), site) in sites {
                if site.roots.is_empty() {
                    continue;
                }
                let complete = self.reading_groups.get(&definition).is_some_and(|groups| {
                    groups.iter().all(|&(blob, group)| {
                        readings[&definition][group].0.instances.iter().all(|reading| {
                            !reading.opaque && (site.seen.contains(&blob) || !reading.lexes(lo, hi))
                        })
                    })
                });
                let cause = if !complete || !can_write_file(&definition) {
                    "record_gap"
                } else if let Some(cause) = site.cause {
                    cause
                } else {
                    match site.roots.iter().try_fold(true, |all, (file, offset)| {
                        all_movers(file, *offset).map(|here| all && here)
                    }) {
                        Some(true) if certified(&definition, lo, &site) => "rename_certified",
                        Some(true) => "rename_projection",
                        Some(false) => "wrap_projection",
                        None => "record_gap",
                    }
                };
                for (file, offset) in site.roots {
                    if cause == "rename_certified" {
                        decisions
                            .renames
                            .insert((file.clone(), offset), (definition.clone(), lo, hi));
                    }
                    decisions.note(file, offset, cause);
                }
            }
        }
        decisions
    }
}

/// WP-258: every observer that delivers the token at a root opening has Kiln's
/// certificate for renaming it there (none is missing), and every certificate
/// names one and the same definition, in this file, before the token.
fn certified(definition: &[u8], lo: u64, site: &Site) -> bool {
    let mut witnesses = site.witnesses.iter();
    match (witnesses.next(), witnesses.next()) {
        (Some(w), None) => !site.uncertified && w.path == definition && w.name_offset < lo,
        _ => false,
    }
}

impl Decisions {
    fn note(&mut self, file: Vec<u8>, offset: u64, cause: &'static str) {
        self.refusals
            .entry(file)
            .or_default()
            .entry(offset)
            .and_modify(|previous| *previous = (*previous).min(cause))
            .or_insert(cause);
    }

    /// The replacement-list token `(definition, lo, hi)` that renames the root
    /// opening at `offset` of `file`, when its cause is `rename_certified`.
    pub(super) fn header_rename(&self, file: &[u8], offset: u64) -> Option<&HeaderToken> {
        (self.cause(file, offset) == "rename_certified")
            .then(|| self.renames.get(&(file.to_vec(), offset)))
            .flatten()
    }

    pub(super) fn cause(&self, file: &[u8], offset: u64) -> &'static str {
        self.refusals
            .get(file)
            .and_then(|rows| rows.get(&offset))
            .copied()
            .unwrap_or("no_owned_body_token")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::migrate::ReadInstance;

    fn witness(content_id: u64) -> MacroWitness {
        MacroWitness {
            path: b"/owned/scope.h".to_vec(),
            file_len: 64,
            file_hash: 7,
            define_offset: 0,
            name_offset: 1,
            content_id,
        }
    }

    /// WP-258: the cause of the root at `/owned/main.cpp`+32 when two observers
    /// (blobs 1 and 2) each deliver the token at it with `fates`.
    fn certified_cause(fates: [MacroOpeningFate; 2]) -> (&'static str, bool) {
        let definition = b"/owned/scope.h";
        let mut facts = Facts::default();
        for (blob, fate) in (1..).zip(fates) {
            facts.read(definition, blob, vec![MacroOpeningUse { lo: 4, hi: 10, fate }]);
            facts.reading(definition, blob, 0);
        }
        let readings = BTreeMap::from([(
            definition.to_vec(),
            vec![(
                ReadingFact { instances: vec![ReadInstance::default()], ..ReadingFact::default() },
                1,
            )],
        )]);
        let decisions = facts.decide(&readings, |_, _| Some(true), |_| true);
        let source = b"/owned/main.cpp";
        (decisions.cause(source, 32), decisions.header_rename(source, 32).is_some())
    }

    fn certified(w: MacroWitness) -> MacroOpeningFate {
        MacroOpeningFate::CertifiedRoot {
            file: b"/owned/main.cpp".to_vec(),
            offset: 32,
            witness: w,
        }
    }

    #[test]
    fn wp258_every_observer_certifies_one_definition() {
        assert_eq!(
            certified_cause([certified(witness(9)), certified(witness(9))]),
            ("rename_certified", true)
        );
    }

    /// An observer that delivers the token at a root with no certificate is a
    /// missing answer: the rename is not admitted, the cause is main's.
    #[test]
    fn wp258_a_missing_certificate_refuses_the_rename() {
        let root = MacroOpeningFate::Root { file: b"/owned/main.cpp".to_vec(), offset: 32 };
        assert_eq!(certified_cause([certified(witness(9)), root]), ("rename_projection", false));
    }

    /// Two observers name different definitions (any field of the witness).
    #[test]
    fn wp258_different_witnesses_refuse_the_rename() {
        let mut other_file = witness(9);
        other_file.file_hash = 8;
        let mut other_define = witness(9);
        other_define.define_offset = 1;
        for w in [witness(10), other_file, other_define] {
            assert_eq!(
                certified_cause([certified(witness(9)), certified(w)]),
                ("rename_projection", false)
            );
        }
    }

    /// A witness of another file, or of a `#define` whose name is not before
    /// the token, does not hold the token.
    #[test]
    fn wp258_a_witness_must_hold_the_token() {
        let mut elsewhere = witness(9);
        elsewhere.path = b"/owned/other.h".to_vec();
        let mut after = witness(9);
        after.name_offset = 5;
        for w in [elsewhere, after] {
            assert_eq!(
                certified_cause([certified(w.clone()), certified(w)]),
                ("rename_projection", false)
            );
        }
    }

    #[test]
    fn wp426_missing_fate_in_lexing_observer_refuses_cut() {
        let definition = b"/owned/scope.h";
        let source = b"/owned/main.cpp";
        for (reading, cause) in [
            (ReadInstance::default(), "record_gap"),
            (ReadInstance { opaque: true, ..ReadInstance::default() }, "record_gap"),
            (
                ReadInstance { skipped: vec![(0, 12)], ..ReadInstance::default() },
                "rename_projection",
            ),
        ] {
            let mut facts = Facts::default();
            facts.read(
                definition,
                1,
                vec![MacroOpeningUse {
                    lo: 4,
                    hi: 10,
                    fate: MacroOpeningFate::Root { file: source.to_vec(), offset: 32 },
                }],
            );
            facts.reading(definition, 1, 0);
            facts.reading(definition, 2, 1);
            let readings = BTreeMap::from([(
                definition.to_vec(),
                vec![
                    (
                        ReadingFact {
                            instances: vec![ReadInstance::default()],
                            ..ReadingFact::default()
                        },
                        1,
                    ),
                    (ReadingFact { instances: vec![reading], ..ReadingFact::default() }, 2),
                ],
            )]);
            let decisions = facts.decide(&readings, |_, _| Some(true), |_| true);
            assert_eq!(decisions.cause(source, 32), cause);
        }
    }
}
