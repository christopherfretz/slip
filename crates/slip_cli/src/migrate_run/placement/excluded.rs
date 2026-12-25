//! Excluded entries supply preprocessing evidence only. They never join the
//! semantic plan, vote on a proposed write, or receive edits.
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use slip_exec::store::Store;
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::transform::Ownership;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{
    Digest, Excluded, FileRef, Language, Observer, Origin, Phase, Plan, Shard, Status,
};

use crate::args::RunArgs;
use crate::commands;
use crate::migrate_survey::{WorkerPeaks, run_survey_pool};
use crate::survey_key::{self, Key};
use crate::verify_cmd::last_shards;

type Definitions = BTreeSet<(String, Vec<u8>)>;
type Answers = BTreeMap<Origin, ExcludedEvidence>;

// Separate from semantic rounds, qualified surveys and placement probes.
const ROUND: u64 = 1 << 60;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ExcludedEvidence {
    #[default]
    None,
    Refused(String),
    Incomplete(String),
    Complete {
        blob: Digest,
        files: BTreeSet<Vec<u8>>,
        macros: Definitions,
    },
}

impl ExcludedEvidence {
    fn class(&self) -> &'static str {
        match self {
            Self::None | Self::Incomplete(_) => "incomplete",
            Self::Refused(_) => "not_preprocessable",
            Self::Complete { files, macros, .. } if files.is_empty() && macros.is_empty() => {
                "clear"
            }
            Self::Complete { .. } => "touches_run",
        }
    }

    pub(super) fn reason(&self) -> &str {
        match self {
            Self::None => "missing preprocessing record",
            Self::Refused(reason) | Self::Incomplete(reason) => reason,
            Self::Complete { .. } => "",
        }
    }

    pub(super) fn json(&self, path: &str) -> Value {
        use super::super::json_obj;
        let text = |file: &[u8]| Value::Str(String::from_utf8_lossy(file).into_owned());
        let mut fields = vec![
            ("path", Value::Str(path.to_owned())),
            ("class", Value::Str(self.class().to_owned())),
        ];
        if let Self::Complete { blob, files, macros } = self {
            fields.push(("record", Value::Str(blob.to_string())));
            fields.push(("files", Value::Array(files.iter().map(|file| text(file)).collect())));
            fields.push((
                "macros",
                Value::Array(
                    macros
                        .iter()
                        .map(|(name, file)| {
                            json_obj(vec![("name", Value::Str(name.clone())), ("file", text(file))])
                        })
                        .collect(),
                ),
            ));
        } else {
            fields.push(("reason", Value::Str(self.reason().to_owned())));
        }
        json_obj(fields)
    }

    pub(super) fn write(&self, path: &str, out: &mut dyn Write) {
        let _ = write!(out, "  excluded {path}: {}", self.class());
        if let Self::Complete { files, macros, .. } = self {
            for file in files {
                let _ = write!(out, " file={}", String::from_utf8_lossy(file));
            }
            for (name, file) in macros {
                let _ = write!(out, " macro={name}@{}", String::from_utf8_lossy(file));
            }
        } else {
            let _ = write!(out, " ({})", self.reason());
        }
        let _ = writeln!(out);
    }
}

pub(crate) fn job(
    store: &Store,
    dir: &Path,
    observer: &Observer,
    round: u64,
) -> Result<Shard, String> {
    let (shard, proof) = slip_kiln::preprocess::survey(observer, round)?;
    if let Some(reads) = proof {
        let mut e = Encoder::new();
        e.digest(&observer.id).digest(&survey_key::running_image().ok_or("unknown worker image")?);
        e.count(reads.files.len());
        for file in reads.files {
            e.bytes(&file);
        }
        e.count(reads.macros.len());
        for (name, file) in reads.macros {
            e.str(&name).bool(file.is_some());
            if let Some(file) = file {
                e.bytes(&file);
            }
        }
        let id = store.publish_blob(&e.into_bytes()).map_err(|e| e.to_string())?;
        super::publish_file(dir, &observer.id.to_string(), id.0.to_vec())?;
    }
    Ok(shard)
}

fn classify(
    store: &Store,
    key: &Key,
    dir: &Path,
    id: Digest,
    expected: Digest,
    ownership: &Ownership,
    definitions: Option<&Definitions>,
) -> Option<ExcludedEvidence> {
    let shard = store.read_shard(&key.plan, Phase::Map, ROUND, &id).ok()??;
    let (shard, actual) = Shard::from_bytes_with_id(&shard).ok()?;
    if actual != expected
        || shard.observer != id
        || shard.phase != Phase::Map
        || shard.round != ROUND
    {
        return None;
    }
    if shard.outcome.status != Status::Ok {
        let reason = shard.outcome.message;
        return Some(if let Some(msg) = reason.strip_prefix("not_preprocessable: ") {
            ExcludedEvidence::Refused(msg.to_owned())
        } else {
            ExcludedEvidence::Incomplete(reason)
        });
    }
    let Some(definitions) = definitions else {
        return Some(ExcludedEvidence::Incomplete("missing owned macro definitions".into()));
    };
    let blob = Digest(fs::read(dir.join(id.to_string())).ok()?.try_into().ok()?);
    let bytes = store.read_blob(&blob).ok()??;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != id || d.digest().ok()? != key.tool {
        return None;
    }
    let mut files = BTreeSet::new();
    for _ in 0..d.count().ok()? {
        let path = d.bytes().ok()?;
        if ownership.is_owned(path) {
            files.insert(path.to_vec());
        }
    }
    let mut macros = Definitions::new();
    for _ in 0..d.count().ok()? {
        let name = d.str().ok()?;
        if d.bool().ok()? {
            let path = d.bytes().ok()?;
            if ownership.is_owned(path) {
                macros.insert((name.to_owned(), path.to_vec()));
            }
        }
        // An undefined test and a -D expansion both constrain the name.
        macros.extend(
            definitions
                .range((name.to_owned(), Vec::new())..)
                .take_while(|(n, _)| n == name)
                .cloned(),
        );
    }
    d.finish().ok()?;
    Some(ExcludedEvidence::Complete { blob, files, macros })
}

pub(crate) fn origin(entry: &Excluded) -> Origin {
    Origin { configuration: entry.configuration, entry: entry.entry }
}

fn reader(entry: &slip_cdb::database::Entry, origin: Origin) -> Result<Observer, ExcludedEvidence> {
    let norm = slip_cdb::normalise::for_preprocessing(entry)
        .map_err(|e| ExcludedEvidence::Refused(e.detail))?;
    let bytes = fs::read(&norm.main).map_err(|e| ExcludedEvidence::Incomplete(e.to_string()))?;
    let main = FileRef {
        path: norm.main.as_os_str().as_bytes().to_owned(),
        size: bytes.len() as u64,
        content: content_digest(&bytes),
    };
    Ok(Observer {
        id: norm.command.observer_id(),
        command: norm.command,
        // The map envelope requires a semantic language. This field is
        // unused on this pass. Kiln selects the input kind from argv.
        language: Language::C,
        cost_hint: main.size,
        main,
        origins: vec![origin],
    })
}

fn readers(plan: &Plan, answers: &mut Answers) -> Vec<Observer> {
    let mut readers = BTreeMap::new();
    for (i, cfg) in plan.configurations.iter().enumerate() {
        let bytes = fs::read(OsStr::from_bytes(&cfg.database.path));
        let Some(entries) = bytes
            .ok()
            .filter(|b| content_digest(b) == cfg.database.content)
            .and_then(|b| slip_cdb::database::read_json(&b).ok())
        else {
            continue;
        };
        for row in plan.excluded.iter().filter(|row| row.configuration == i as u64) {
            let pos = origin(row);
            let Some(Ok(entry)) = usize::try_from(row.entry).ok().and_then(|j| entries.get(j))
            else {
                answers.insert(pos, ExcludedEvidence::Refused(row.detail.clone()));
                continue;
            };
            match reader(entry, pos) {
                Ok(observer) => {
                    readers
                        .entry(observer.id)
                        .and_modify(|r: &mut Observer| r.origins.push(pos))
                        .or_insert(observer);
                }
                Err(error) => {
                    answers.insert(pos, error);
                }
            }
        }
    }
    readers.into_values().collect()
}

pub(crate) fn survey(
    store: &Store,
    key: &Key,
    plan: &Plan,
    ownership: &Ownership,
    definitions: Option<&Definitions>,
    args: &RunArgs,
    err: &mut dyn Write,
) -> commands::Result<(Answers, WorkerPeaks, BTreeMap<Digest, Vec<u8>>)> {
    let mut answers = Answers::new();
    if plan.excluded.is_empty() {
        return Ok((answers, WorkerPeaks::default(), BTreeMap::new()));
    }
    let readers = readers(plan, &mut answers);
    if readers.is_empty() {
        return Ok((answers, WorkerPeaks::default(), BTreeMap::new()));
    }
    let dir = store
        .scratch_dir()
        .map_err(|e| commands::store_failure(store.root(), &e))?
        // test-scratch: one case owner: the CLI test supplies a private store.
        .join(format!("excluded-{}", std::process::id()));
    super::create(&dir, &super::Pass::Preprocess)?;
    let summary = run_survey_pool(store, key, &readers, ROUND, Some(&dir), args, err)?;
    let missing_workers: BTreeMap<Digest, Vec<u8>> = summary
        .lost_workers
        .iter()
        .map(|id| {
            let main = readers
                .iter()
                .find(|r| r.id == *id)
                .map(|r| r.main.path.clone())
                .unwrap_or_default();
            (*id, main)
        })
        .collect();
    if !missing_workers.is_empty() {
        let _ = fs::remove_dir_all(dir);
        return Ok((answers, WorkerPeaks::from_run(&summary.run), missing_workers));
    }
    let last = last_shards(&summary.run);
    for observer in readers {
        let evidence = last
            .get(&observer.id)
            .copied()
            .flatten()
            .and_then(|expected| {
                classify(store, key, &dir, observer.id, expected, ownership, definitions)
            })
            .unwrap_or_default();
        for pos in observer.origins {
            answers.insert(pos, evidence.clone());
        }
    }
    let _ = fs::remove_dir_all(dir);
    Ok((answers, WorkerPeaks::from_run(&summary.run), BTreeMap::new()))
}
