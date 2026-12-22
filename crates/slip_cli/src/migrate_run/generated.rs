//! Opt-in measurement of the final owned units and published writes.
//! The source of a declaration is independent of the site that moved it.
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use slip_model::migrate::{
    DefinedFact, FACT_KIND_DEFINED, FACT_KIND_OWNERSHIP, FACT_KIND_ROOT_ENTITIES, FactBlob,
    MigrateRule, OwnershipFact, RootEntitiesFact, local_unit_key,
};
use slip_model::{Digest, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::BlobStore;

use super::{EditSet, FoldOutput, Unpublished, Value, json_obj, json_u64, moved_pct_json};

type Paths = BTreeSet<Vec<u8>>;

fn manifest(root: &Path, bytes: &[u8]) -> Result<Paths, String> {
    if !root.is_absolute() {
        return Err("SLIP_GENERATED_ROOT must be absolute".into());
    }
    let mut files = Paths::new();
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        if !line.starts_with(b"build/include/") && !line.starts_with(b"build/lib/") {
            return Err("expected build/include/ or build/lib/ in generated manifest".into());
        }
        let path = root.join(std::ffi::OsStr::from_bytes(line));
        let path = path.as_os_str().as_bytes();
        if !slip_model::transform::is_file_path(path) || !files.insert(path.to_vec()) {
            return Err(format!("invalid or duplicate generated path: {}", path.escape_ascii()));
        }
    }
    Ok(files)
}

#[derive(Default)]
struct Declarations {
    // For locals, only the fold key is file-scoped. The declaration also
    // carries the raw key. Match both so members cannot stand in for a class.
    units: BTreeMap<Digest, Digest>,
    files: BTreeMap<(Digest, Digest), u8>,
}

const GENERATED: u8 = 1;
const HAND: u8 = 2;

impl Declarations {
    fn observe(&mut self, blob: &FactBlob, generated: &Paths) -> Result<(), String> {
        let side = if generated.contains(&blob.file) { GENERATED } else { HAND };
        if let Some(row) = blob.row(FACT_KIND_OWNERSHIP) {
            let f = OwnershipFact::from_bytes(row).map_err(|e| e.to_string())?;
            for (key, entry) in f
                .entities
                .iter()
                .map(|e| (e.key, e))
                .chain(f.local.iter().map(|e| (local_unit_key(&e.key, &blob.file), e)))
            {
                if entry.is_unit {
                    self.units.insert(key, entry.key);
                    *self.files.entry((key, entry.key)).or_default() |= side;
                }
            }
        }
        // One representative ownership entry need not list all declarations.
        // Include actual per-file redeclarations, never mentions or include sites.
        if let Some(row) = blob.row(FACT_KIND_ROOT_ENTITIES) {
            let f = RootEntitiesFact::from_bytes(row).map_err(|e| e.to_string())?;
            for e in f.entities {
                *self.files.entry((e.unit, e.key)).or_default() |= side;
            }
        }
        if let Some(row) = blob.row(FACT_KIND_DEFINED) {
            let f = DefinedFact::from_bytes(row).map_err(|e| e.to_string())?;
            for key in f.defined.into_iter().chain(f.declared_only) {
                *self.files.entry((key, key)).or_default() |= side;
            }
        }
        Ok(())
    }

    fn read(
        shards: &dyn Shards,
        blobs: &dyn BlobStore,
        rule: &MigrateRule,
        generated: &Paths,
    ) -> Result<Self, String> {
        let mut ids = BTreeSet::new();
        for i in 0..shards.len() {
            let observer = shards.observer(i);
            let missing = || format!("incomplete pre-image survey for {observer}");
            let bytes = shards.open(i)?.ok_or_else(missing)?;
            let s = Shard::from_bytes(&bytes).map_err(|e| e.to_string())?;
            let facts = s.facts.ok_or_else(missing)?;
            if s.observer != observer
                || s.outcome.status != Status::Ok
                || !facts.pp_complete
                || facts.rule != *rule
            {
                return Err(missing());
            }
            ids.extend(facts.blobs);
        }
        let mut decls = Self::default();
        for id in ids {
            let bytes = blobs.get(&id)?.ok_or_else(|| format!("missing pre-image fact {id}"))?;
            if slip_model::hash::content_digest(&bytes) != id {
                return Err(format!("wrong pre-image fact digest {id}"));
            }
            let blob = FactBlob::from_bytes(&bytes).map_err(|e| e.to_string())?;
            decls.observe(&blob, generated)?;
        }
        Ok(decls)
    }
}

#[derive(Default)]
struct Counts {
    movers: u64,
    stayers: u64,
    replacements: u64,
    insertions: u64,
}

impl Counts {
    fn json(&self) -> Value {
        json_obj(vec![
            ("movers", json_u64(self.movers)),
            ("stayers", json_u64(self.stayers)),
            ("owned", json_u64(self.movers + self.stayers)),
            ("moved_pct", moved_pct_json(self.movers, self.stayers)),
            ("replacements", json_u64(self.replacements)),
            ("insertions", json_u64(self.insertions)),
            ("edits", json_u64(self.replacements + self.insertions)),
        ])
    }
}

fn split(
    generated: &Paths,
    declarations: &Declarations,
    sides: impl Iterator<Item = (Digest, bool)>,
    published: Option<&EditSet>,
    changed: &Paths,
) -> Result<Value, String> {
    let mut total = Counts::default();
    let mut by_source = [Counts::default(), Counts::default()];
    let mut overlap = 0;
    let mut seen = BTreeSet::new();
    for (key, moved) in sides {
        if !seen.insert(key) {
            return Err(format!("repeated final census key {key}"));
        }
        let source = declarations
            .units
            .get(&key)
            .and_then(|&raw| declarations.files.get(&(key, raw)))
            .ok_or_else(|| format!("no pre-image unit declaration for {key}"))?;
        overlap += u64::from(*source == (GENERATED | HAND));
        for c in [&mut total, &mut by_source[usize::from(*source == GENERATED)]] {
            if moved {
                c.movers += 1;
            } else {
                c.stayers += 1;
            }
        }
    }
    // Count final writes only. The overlay may coalesce several insertions
    // at one point, so use the published set and require the file to differ.
    for path in changed {
        let set = published.ok_or("changed files without a published edit set")?;
        let file = set.file_index(path).ok_or("changed file missing from published edit set")?;
        let replacements = set.edits_of(file).len() as u64;
        let insertions = set.insertions_of(file).len() as u64;
        if replacements + insertions == 0 {
            return Err("no published write for changed file".into());
        }
        for c in [&mut total, &mut by_source[usize::from(generated.contains(path))]] {
            c.replacements += replacements;
            c.insertions += insertions;
        }
    }
    Ok(json_obj(vec![
        ("available", Value::Bool(true)),
        ("generated", by_source[1].json()),
        ("hand_written", by_source[0].json()),
        ("total", total.json()),
        ("overlap", json_u64(overlap)),
    ]))
}

pub(super) fn append(
    doc: &mut Value,
    survey: (&dyn Shards, &dyn BlobStore, &MigrateRule),
    fold: Option<&FoldOutput>,
    stopped: Option<&Unpublished<'_>>,
    published: Option<&EditSet>,
    changed: &Paths,
) {
    let Some(path) = std::env::var_os("SLIP_GENERATED_INPUTS") else { return };
    let measure = || {
        let root = std::env::var_os("SLIP_GENERATED_ROOT").ok_or("missing SLIP_GENERATED_ROOT")?;
        let files = manifest(Path::new(&root), &std::fs::read(path).map_err(|e| e.to_string())?)?;
        let decls = Declarations::read(survey.0, survey.1, survey.2, &files)?;
        if let Some(stop) = stopped {
            return split(&files, &decls, stop.owned.iter().map(|&k| (k, false)), None, changed);
        }
        let fold = fold.ok_or("missing final census")?;
        let sides = fold
            .mover_units
            .iter()
            .map(|&k| (k, true))
            .chain(fold.stayer_units.iter().map(|&k| (k, false)));
        split(&files, &decls, sides, published, changed)
    };
    if let Value::Object(fields) = doc {
        let result = measure().unwrap_or_else(|e| {
            json_obj(vec![("available", Value::Bool(false)), ("reason", Value::Str(e))])
        });
        fields.push(("generated_census".into(), result));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::edits::{Piece, Side, TokenRange, tiers};
    use slip_model::editset::InsertEdit;
    use slip_model::keys::KeyKind;
    use slip_model::migrate::OwnershipEntry;

    const GEN: &[u8] = b"/src/build/include/generated.h";
    const HANDWRITTEN: &[u8] = b"/src/lib/a.cpp";

    fn entry(n: u8) -> OwnershipEntry {
        OwnershipEntry {
            key: Digest([n; 32]),
            kind: KeyKind::Function,
            dependency: false,
            rebuilt_opening: false,
            is_unit: true,
            unit: None,
            name: format!("old::f{n}"),
            namespace_path: vec![b"old".to_vec()],
            designator: None,
            designator_known: true,
        }
    }

    #[test]
    fn exact_manifest_paths_only() {
        let root = Path::new("/src");
        let paths = manifest(root, b"build/include/generated.h\nbuild/lib/g.inc\n").unwrap();
        assert!(paths.contains(GEN));
        assert!(paths.contains(b"/src/build/lib/g.inc".as_slice()));
        assert!(!paths.contains(b"/src/build/include/other.h".as_slice()));
        assert!(manifest(root, b"build/lib/../a").is_err());
        assert!(manifest(root, b"build/lib/a\nbuild/lib/a").is_err());
        assert!(manifest(root, b"other/build/include/b").is_err());
        assert!(manifest(Path::new("relative"), b"build/lib/a").is_err());
    }

    #[test]
    fn hand_redeclaration_wins_and_locals_are_file_scoped() {
        let paths = Paths::from([GEN.to_vec()]);
        let mut declarations = Declarations::default();
        let generated = OwnershipFact { entities: vec![entry(1), entry(2)], local: vec![entry(3)] };
        let hand = OwnershipFact { entities: vec![], local: vec![entry(3)] };
        let redeclared = DefinedFact {
            defined: vec![],
            declared_only: vec![entry(1).key],
            declared_only_members: vec![],
        };
        declarations
            .observe(&FactBlob::new(GEN.to_vec(), vec![generated.into_row()]), &paths)
            .unwrap();
        declarations
            .observe(
                &FactBlob::new(HANDWRITTEN.to_vec(), vec![hand.into_row(), redeclared.into_row()]),
                &paths,
            )
            .unwrap();
        // Only the reported keys count. Unit 2 has a declaration but is absent
        // from the final census. A local in each file shares a raw key.
        let sides = [
            (entry(1).key, true),
            (local_unit_key(&entry(3).key, GEN), true),
            (local_unit_key(&entry(3).key, HANDWRITTEN), false),
        ];
        let report = split(&paths, &declarations, sides.into_iter(), None, &Paths::new()).unwrap();
        assert_eq!(report.get("overlap"), Some(&json_u64(1)));
        for (row, yes, no, pct) in
            [("generated", 1, 0, 100.0), ("hand_written", 1, 1, 50.0), ("total", 2, 1, 66.7)]
        {
            let r = report.get(row).unwrap();
            assert_eq!(r.get("movers"), Some(&json_u64(yes)));
            assert_eq!(r.get("stayers"), Some(&json_u64(no)));
            assert_eq!(r.get("moved_pct"), Some(&Value::Float(pct)));
        }
        let withheld = split(
            &paths,
            &declarations,
            sides.into_iter().map(|(k, _)| (k, false)),
            None,
            &Paths::new(),
        )
        .unwrap();
        let total = withheld.get("total").unwrap();
        assert_eq!(total.get("stayers"), Some(&json_u64(3)));
        assert_eq!(total.get("movers"), Some(&json_u64(0)));
        assert_eq!(total.get("edits"), Some(&json_u64(0)));
    }

    #[test]
    fn missing_or_duplicate_unit_is_unavailable() {
        let paths = Paths::new();
        let mut declarations = Declarations::default();
        let key = entry(1).key;
        let missing = split(&paths, &declarations, [(key, false)].into_iter(), None, &paths);
        assert!(missing.unwrap_err().contains("no pre-image"));
        declarations.units.insert(key, key);
        declarations.files.insert((key, key), HAND);
        let repeated =
            split(&paths, &declarations, [(key, false), (key, true)].into_iter(), None, &paths);
        assert!(repeated.unwrap_err().contains("repeated"));
    }

    #[test]
    fn published_write_counts_include_inserts_and_exclude_unchanged_files() {
        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let mut set = EditSet::from_json(&json).unwrap();
        set.files.truncate(1);
        set.files[0].path = GEN.to_vec();
        let mut second = set.files[0].clone();
        second.path = HANDWRITTEN.to_vec();
        set.files.push(second);
        set.edits.truncate(1);
        set.edits[0].file = 0;
        set.insertions.edits = vec![InsertEdit {
            file: 1,
            at: 1,
            side: Side::After,
            rank: 0,
            token: TokenRange { lo: 0, hi: 1 },
            pieces: vec![Piece::Literal(b"ns".to_vec())],
            subjects: vec![],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![],
        }];
        let files = Paths::from([GEN.to_vec()]);
        let counts =
            |paths| split(&files, &Declarations::default(), std::iter::empty(), Some(&set), &paths);
        let result = counts(Paths::from([GEN.to_vec(), HANDWRITTEN.to_vec()])).unwrap();
        assert_eq!(result.get("generated").unwrap().get("replacements"), Some(&json_u64(1)));
        assert_eq!(result.get("hand_written").unwrap().get("insertions"), Some(&json_u64(1)));
        assert_eq!(result.get("total").unwrap().get("edits"), Some(&json_u64(2)));
        let one = counts(files.clone()).unwrap();
        assert_eq!(one.get("total").unwrap().get("edits"), Some(&json_u64(1)));
        assert!(counts(Paths::from([b"/other".to_vec()])).is_err());
    }
}
