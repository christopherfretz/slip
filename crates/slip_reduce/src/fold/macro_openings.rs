//! Combine a shared replacement-list token's uses before admitting a write.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::migrate::{MacroOpeningFate, MacroOpeningUse, ReadingFact};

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
}

#[derive(Default)]
pub(super) struct Decisions {
    refusals: BTreeMap<Vec<u8>, BTreeMap<u64, &'static str>>,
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
                        Some(true) => "rename_projection",
                        Some(false) => "wrap_projection",
                        None => "record_gap",
                    }
                };
                for (file, offset) in site.roots {
                    decisions.note(file, offset, cause);
                }
            }
        }
        decisions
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

    pub(super) fn cause(&self, file: &[u8], offset: u64) -> &'static str {
        self.refusals
            .get(file)
            .and_then(|rows| rows.get(&offset))
            .copied()
            .unwrap_or("no_owned_body_token")
    }
}
