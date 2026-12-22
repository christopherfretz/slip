//! The generated files a registry target owns (`spec/landed/harness/WP-586.md`):
//! the `generated` key of `bench/targets.toml`, checked against what the units
//! read, and the share of the moved units those files declare.
//!
//! Nothing here reads C++. What a unit reads is the `inputs` of its round-0 map
//! shard; which file declares a unit is the fact blobs' word; which unit moved
//! is the migration summary's.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use slip_exec::store::{Object, Store};
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::migrate::{
    DefinedFact, FACT_KIND_DEFINED, FACT_KIND_OWNERSHIP, FactBlob, Facts, OwnershipFact,
    local_unit_key,
};
use slip_model::migrate_survey::{FACT_KIND_ROOT_ENTITIES, RootEntitiesFact};
use slip_model::overlay::Overlay;
use slip_model::{Digest, FileRef, Found, Observer, Phase, Shard, Status};

use crate::corpus::asked::Sides;
use crate::corpus::migrate::moved_pct;
use crate::corpus::support_tests::{obj, u64_val};
use crate::corpus::{Corpus, Layout};

/// Whether `path` is a corpus-relative path of plain names: not absolute, no
/// empty, `.` or `..` part, no control character.
pub(crate) fn plain(path: &str) -> bool {
    !path.chars().any(char::is_control)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// The problems of a `generated` list, by its text alone, against the other
/// ownership lists of the target (WP-586 §1). An empty list has none.
pub(crate) fn check_entries(
    generated: &[String],
    owned: &[String],
    readonly: &[String],
    rebuilt: &[String],
    unobserved: &[String],
) -> Vec<String> {
    let mut problems = Vec::new();
    for (i, g) in generated.iter().enumerate() {
        if !plain(g) || !g.starts_with("build/") {
            problems.push(format!(
                "`generated`: `{g}` is not a plain path under `build/` (no `..`, no `.`, no empty \
                 part, no trailing `/`)"
            ));
        }
        for other in &generated[..i] {
            if Path::new(g).starts_with(other) || Path::new(other).starts_with(g) {
                problems
                    .push(format!("`generated` lists `{g}` and `{other}`: one covers the other"));
            }
        }
    }
    if generated.is_empty() {
        return problems;
    }
    for (key, list) in
        [("owned", owned), ("readonly", readonly), ("rebuilt", rebuilt), ("unobserved", unobserved)]
    {
        for other in list {
            let path = other.strip_suffix('/').unwrap_or(other);
            if !plain(path) {
                problems.push(format!(
                    "`{key}`: `{other}` is not a plain path, which a target with `generated` needs"
                ));
                continue;
            }
            if key == "owned" && Path::new(path).starts_with("build") {
                problems.push(format!(
                    "`owned` lists `{other}`: a target owns files under `build/` by `generated`"
                ));
            }
            for g in generated {
                let inside = Path::new(path).starts_with(g);
                let covers = Path::new(g).starts_with(path);
                // A `rebuilt` entry may cover a generated one: the longer entry decides.
                if inside || (covers && key != "rebuilt") {
                    problems.push(format!("`generated` lists `{g}`, and `{key}` lists `{other}`"));
                }
            }
        }
    }
    problems
}

/// `path` with every link resolved, which must be `path` itself.
pub(crate) fn unlinked(path: &Path) -> Result<(), String> {
    let real =
        fs::canonicalize(path).map_err(|e| format!("cannot resolve {}: {e}", path.display()))?;
    if real != path {
        return Err(format!("{} goes through a symbolic link", path.display()));
    }
    Ok(())
}

/// `path` with the `.` and `..` in its text taken out, as clang looks a path up
/// in an overlay: no link is followed.
fn without_dots(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// The bytes of the regular file `path`, no part of which is a link.
pub(crate) fn read_regular(path: &Path) -> Result<Vec<u8>, String> {
    unlinked(path)?;
    if !path.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// Every regular file under `dir`, relative to `root`. A link is an error: what
/// it names may be a file the target does not own.
fn regular_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        let (path, kind) = (entry.path(), entry.file_type());
        let kind = kind.map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if kind.is_dir() {
            regular_files(root, &path, out)?;
        } else if kind.is_file() {
            out.push(relative(root, &path)?);
        } else {
            return Err(format!("{} is no regular file", path.display()));
        }
    }
    Ok(())
}

fn relative(root: &Path, path: &Path) -> Result<String, String> {
    path.strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{} is no UTF-8 path under {}", path.display(), root.display()))
}

/// Refuses a corpus row whose configure arguments the frozen build would
/// silently replace (the flags its overlay goes in) or that puts another
/// program before the compiler, which the compilation database does not show.
pub(crate) fn check_configure(c: &Corpus) -> Result<(), String> {
    for (i, arg) in c.configure.iter().enumerate() {
        let alone = i > 0 && c.configure[i - 1] == "-D";
        let Some(setting) = arg.strip_prefix("-D").or(alone.then_some(arg)) else { continue };
        let name = setting.split(['=', ':']).next().unwrap_or_default();
        let flags = name.strip_suffix("_INIT").unwrap_or(name);
        let flags = matches!(flags, "CMAKE_C_FLAGS" | "CMAKE_CXX_FLAGS" | "CMAKE_ASM_FLAGS");
        if flags || name.ends_with("_COMPILER_LAUNCHER") {
            return Err(format!(
                "corpus `{}` configures with `{arg}`: a target with `generated` cannot be built \
                 with it",
                c.name
            ));
        }
    }
    Ok(())
}

/// The generated files a target owns, as they are before the migration.
#[derive(Debug)]
pub(crate) struct Owned {
    /// The corpus directory, links resolved.
    root: PathBuf,
    /// The registry's entries; `true`: a directory.
    entries: Vec<(String, bool)>,
    /// The read-only entries, relative to the corpus directory.
    readonly: Vec<String>,
    /// Every listed file and every file under a listed directory.
    before: BTreeMap<String, Digest>,
}

impl Owned {
    /// Reads the files `generated` names, before the migration runs. `None`
    /// without an entry. `owned`, `readonly`, `rebuilt` and `unobserved` are the
    /// run's, resolved.
    pub(crate) fn take(
        c: &Corpus,
        layout: &Layout,
        generated: &[String],
        [owned, readonly, rebuilt, unobserved]: [&[PathBuf]; 4],
    ) -> Result<Option<Self>, String> {
        if generated.is_empty() {
            return Ok(None);
        }
        let corpus_relative = |paths: &[PathBuf]| -> Vec<String> {
            paths
                .iter()
                .map(|p| p.strip_prefix(&layout.dir).unwrap_or(p).display().to_string())
                .collect()
        };
        let readonly = corpus_relative(readonly);
        let problems = check_entries(
            generated,
            &corpus_relative(owned),
            &readonly,
            &corpus_relative(rebuilt),
            &corpus_relative(unobserved),
        );
        if !problems.is_empty() {
            return Err(problems.join("; "));
        }
        check_configure(c)?;
        // One name for each file: what the units read, what the facts and the
        // overlay name and what the build compiles are compared as paths.
        unlinked(&layout.dir).map_err(|e| format!("`generated`: the corpus directory: {e}"))?;
        let root = layout.dir.clone();
        let mut entries = Vec::new();
        let mut before = BTreeMap::new();
        for g in generated {
            let path = root.join(g);
            unlinked(&path).map_err(|e| format!("`generated`: {e}"))?;
            let mut files = Vec::new();
            if path.is_dir() {
                regular_files(&root, &path, &mut files)
                    .map_err(|e| format!("`generated` lists {g}: {e}"))?;
            } else {
                files.push(g.clone());
            }
            entries.push((g.clone(), path.is_dir()));
            for name in files {
                let digest = content_digest(&read_regular(&root.join(&name))?);
                before.insert(name, digest);
            }
        }
        Ok(Some(Self { root, entries, readonly, before }))
    }

    /// The entries as `slip`'s `--owned` paths.
    pub(crate) fn paths<'a>(&'a self, layout: &'a Layout) -> impl Iterator<Item = PathBuf> + 'a {
        self.entries.iter().map(|(name, _)| layout.dir.join(name))
    }

    /// The corpus-relative name of a file under `build/`; `None` for any other.
    /// A file counts by the path it was read as and by the path its links lead
    /// to, so no spelling of a generated file goes unseen.
    fn name_of(&self, path: &Path) -> Result<Option<String>, String> {
        let build = self.root.join("build");
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        for p in [real.as_path(), path] {
            if p.starts_with(&build) {
                return relative(&self.root, p).map(Some);
            }
        }
        Ok(None)
    }

    fn covers(&self, name: &str) -> bool {
        self.entries.iter().any(|(e, _)| Path::new(name).starts_with(e))
    }

    /// Checks the entries against what every one of `observers` read before the
    /// first edit and against what the migration wrote (WP-586 §2). Whatever
    /// cannot be read is an error, never a file less. A problem of a file names
    /// one unit that reads it.
    pub(crate) fn audit<'a>(
        &self,
        store: &Store,
        plan: &Digest,
        observers: impl Iterator<Item = &'a Observer>,
        overlay: Option<Digest>,
    ) -> Result<GeneratedRun, String> {
        let mut read: BTreeMap<String, Digest> = BTreeMap::new();
        let mut blobs = BTreeSet::new();
        // Each input path once: most units read the same headers.
        let mut names: BTreeMap<Vec<u8>, Option<String>> = BTreeMap::new();
        let mut problems: BTreeMap<(String, &str), String> = BTreeMap::new();
        for o in observers {
            let main = Path::new(OsStr::from_bytes(&o.main.path));
            let unit = main.strip_prefix(&self.root).unwrap_or(main).display();
            let (inputs, found, facts) = read_map(store, plan, o, &unit)?;
            blobs.extend(facts.blobs);
            for input in &inputs {
                if !names.contains_key(&input.path) {
                    let name = self.name_of(Path::new(OsStr::from_bytes(&input.path)))?;
                    names.insert(input.path.clone(), name);
                }
                let Some(name) = names[&input.path].clone() else { continue };
                if self.readonly.iter().any(|r| Path::new(&name).starts_with(r)) {
                    continue;
                }
                let problem = match self.before.get(&name) {
                    _ if !self.covers(&name) => "it is neither in `generated` nor read-only",
                    None => "it appeared during the run",
                    Some(digest) if *digest != input.content => {
                        "the unit read other bytes than the run started with"
                    }
                    Some(digest) => {
                        read.insert(name, *digest);
                        continue;
                    }
                };
                problems.entry((name, problem)).or_insert_with(|| unit.to_string());
            }
            for place in &found.places {
                let input = usize::try_from(place.input).ok().and_then(|i| inputs.get(i));
                let input = input.ok_or_else(|| format!("the round-0 map of {unit} is invalid"))?;
                let Some(name) = names[&input.path].clone().filter(|n| self.covers(n)) else {
                    continue;
                };
                // The overlay of the migrated build has the file's own path only.
                let spelled = without_dots(Path::new(OsStr::from_bytes(&place.path)));
                if spelled != self.root.join(&name) {
                    let problem = "the unit reaches it through a link, by which the migrated build \
                                   would read the regenerated file";
                    problems.entry((name, problem)).or_insert_with(|| unit.to_string());
                }
            }
        }
        let mut problems: BTreeSet<String> = problems
            .into_iter()
            .map(|((name, problem), unit)| format!("{name} (read by {unit}): {problem}"))
            .collect();
        for (entry, dir) in &self.entries {
            if !read.keys().any(|name| Path::new(name).starts_with(entry)) {
                problems.insert(if *dir {
                    format!("no unit reads a file under {entry}, which `generated` lists")
                } else {
                    format!("no unit reads {entry}, which `generated` lists")
                });
            }
        }
        for (name, digest) in &read {
            let bytes = read_regular(&self.root.join(name))?;
            if content_digest(&bytes) != *digest {
                problems.insert(format!("{name} changed during the run"));
            }
            let root = self.root.as_os_str().as_bytes();
            if bytes.windows(root.len()).any(|w| w == root) {
                problems.insert(format!(
                    "{name} names the corpus directory: its migrated copy would lead the build \
                     back to the corpus's own files"
                ));
            }
        }
        let overlay = overlay.map(|id| read_overlay(store, id)).transpose()?;
        let mut rewritten = Vec::new();
        for file in overlay.iter().flat_map(|o| &o.files) {
            let Some(name) = self.name_of(Path::new(OsStr::from_bytes(&file.path)))? else {
                continue;
            };
            match read.get(&name) {
                None => {
                    problems.insert(format!(
                        "the migration writes {name}, which is no owned generated file a unit reads"
                    ));
                }
                Some(digest) if *digest != file.pre.content => {
                    problems.insert(format!("the migration rewrites other bytes of {name}"));
                }
                Some(_) if file.pre != file.post => rewritten.push(name),
                Some(_) => {}
            }
        }
        if !problems.is_empty() {
            let problems: Vec<String> = problems.into_iter().collect();
            return Err(format!("generated files: {}", problems.join("; ")));
        }
        rewritten.sort();
        Ok(GeneratedRun { root: self.root.clone(), inputs: read, overlay, rewritten, blobs })
    }
}

/// What the round-0 map of `o` says the unit reads, all of it or an error.
fn read_map(
    store: &Store,
    plan: &Digest,
    o: &Observer,
    unit: &dyn std::fmt::Display,
) -> Result<(Vec<FileRef>, Found, Facts), String> {
    let shard = store
        .read_shard(plan, Phase::Map, 0, &o.id)
        .map_err(|e| format!("the round-0 map of {unit}: {e}"))?
        .ok_or_else(|| format!("{unit} has no round-0 map: what it reads is unknown"))?;
    let shard = Shard::from_bytes(&shard).map_err(|e| format!("the round-0 map of {unit}: {e}"))?;
    if shard.observer != o.id || shard.phase != Phase::Map || shard.round != 0 {
        return Err(format!("the round-0 map of {unit} is another unit's or round's"));
    }
    let (Status::Ok | Status::Diagnosed, Some(inputs), Some(found), Some(facts)) =
        (shard.outcome.status, shard.inputs, shard.found, shard.facts)
    else {
        return Err(format!("the round-0 map of {unit} does not say what it reads"));
    };
    if !facts.pp_complete {
        return Err(format!("the round-0 map of {unit} stopped before the unit's end"));
    }
    Ok((inputs, found, facts))
}

fn read_overlay(store: &Store, id: Digest) -> Result<Overlay, String> {
    let bytes = store
        .read_object(Object::Overlay, &id)
        .map_err(|e| format!("cannot read overlay {id}: {e}"))?
        .ok_or_else(|| format!("overlay {id} is missing from the migrate store"))?;
    Overlay::from_bytes(&bytes).map_err(|e| format!("invalid overlay {id}: {e}"))
}

/// What the audit proved: the generated files the units read, and what the
/// migration did to them.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedRun {
    /// The corpus directory, links resolved.
    pub root: PathBuf,
    /// Each owned generated file some unit reads, relative to `root`, and its
    /// content before the migration.
    pub inputs: BTreeMap<String, Digest>,
    /// The migration's overlay, if it wrote one.
    pub overlay: Option<Overlay>,
    /// The files of `inputs` the migration changed, sorted.
    pub rewritten: Vec<String>,
    /// The fact blobs of the selection's round-0 maps.
    pub(crate) blobs: BTreeSet<Digest>,
}

/// Which files declare a unit.
#[derive(Default)]
struct Declared {
    owned: bool,
    generated: bool,
    other: bool,
}

impl GeneratedRun {
    /// The result's `generated_inventory`.
    pub fn inventory(&self) -> Value {
        let row = |(name, digest): (&String, &Digest)| {
            obj(vec![("path", Value::Str(name.clone())), ("pre", Value::Str(digest.to_string()))])
        };
        obj(vec![
            ("inputs", Value::Array(self.inputs.iter().map(row).collect())),
            ("rewritten", Value::Array(self.rewritten.iter().cloned().map(Value::Str).collect())),
        ])
    }

    /// The result's `generated_census` (WP-586 §4): the run's movers and
    /// stayers split into the units only owned generated files declare and all
    /// others. `total` is the run's own movers and stayers, which the split must
    /// add up to; a run that published nothing moved nothing.
    pub fn census(
        &self,
        store: &Store,
        sides: &Sides,
        published: bool,
        total: (u64, u64),
    ) -> Result<Value, String> {
        let mut units: BTreeMap<Digest, Declared> = BTreeMap::new();
        for id in &self.blobs {
            let bytes = store
                .read_blob(id)
                .map_err(|e| format!("cannot read fact blob {id}: {e}"))?
                .ok_or_else(|| format!("fact blob {id} is missing from the migrate store"))?;
            let bad = |e: &dyn std::fmt::Display| format!("invalid fact blob {id}: {e}");
            let blob = FactBlob::from_bytes(&bytes).map_err(|e| bad(&e))?;
            let file = Path::new(OsStr::from_bytes(&blob.file));
            let generated = file
                .strip_prefix(&self.root)
                .ok()
                .and_then(Path::to_str)
                .is_some_and(|name| self.inputs.contains_key(name));
            let mut declare = |unit: Digest, owned: bool| {
                let d = units.entry(unit).or_default();
                d.owned |= owned;
                *(if generated { &mut d.generated } else { &mut d.other }) = true;
            };
            if let Some(row) = blob.row(FACT_KIND_OWNERSHIP) {
                let fact = OwnershipFact::from_bytes(row).map_err(|e| bad(&e))?;
                for e in fact.entities.iter().filter(|e| e.is_unit) {
                    declare(e.key, !e.dependency);
                }
                for e in fact.local.iter().filter(|e| e.is_unit) {
                    declare(local_unit_key(&e.key, &blob.file), !e.dependency);
                }
            }
            if let Some(row) = blob.row(FACT_KIND_ROOT_ENTITIES) {
                let fact = RootEntitiesFact::from_bytes(row).map_err(|e| bad(&e))?;
                // A member written elsewhere does not declare its class.
                fact.entities
                    .iter()
                    .filter(|e| e.key == e.unit)
                    .for_each(|e| declare(e.unit, false));
            }
            if let Some(row) = blob.row(FACT_KIND_DEFINED) {
                let fact = DefinedFact::from_bytes(row).map_err(|e| bad(&e))?;
                fact.defined.iter().chain(&fact.declared_only).for_each(|k| declare(*k, false));
            }
        }
        let owned: BTreeMap<String, Declared> =
            units.into_iter().filter(|(_, d)| d.owned).map(|(k, d)| (k.to_string(), d)).collect();
        if let Some(unit) = sides.movers.iter().find(|u| !owned.contains_key(*u)) {
            return Err(format!("generated census: the facts own no unit {unit}, which moved"));
        }
        let (mut generated, mut hand_written, mut both) = ((0, 0), (0, 0), 0);
        for (unit, d) in &owned {
            let moved = sides.movers.contains(unit);
            if !moved && !sides.stayers.contains(unit) {
                return Err(format!("generated census: the summary gives unit {unit} no side"));
            }
            both += u64::from(d.generated && d.other);
            // A unit both kinds of file declare counts as hand-written.
            let part = if d.other { &mut hand_written } else { &mut generated };
            *(if moved && published { &mut part.0 } else { &mut part.1 }) += 1;
        }
        let sum = (generated.0 + hand_written.0, generated.1 + hand_written.1);
        if sum != total {
            return Err(format!(
                "generated census: generated and hand-written add up to {} mover(s) and {} \
                 stayer(s), and the migration summary has {} and {}",
                sum.0, sum.1, total.0, total.1
            ));
        }
        let part = |(movers, stayers): (u64, u64)| {
            obj(vec![
                ("movers", u64_val(movers)),
                ("stayers", u64_val(stayers)),
                ("moved_pct", moved_pct(movers, stayers).map_or(Value::Null, Value::Float)),
            ])
        };
        Ok(obj(vec![
            ("generated", part(generated)),
            ("hand_written", part(hand_written)),
            ("total", part(total)),
            ("declared_in_both", u64_val(both)),
        ]))
    }
}

#[cfg(test)]
pub(crate) mod tests;
