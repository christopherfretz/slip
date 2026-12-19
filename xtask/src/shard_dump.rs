//! `cargo xtask shard-dump`: a read-only look at verify's shards, for the
//! audit of a gate's verdict on a reader (WP-277).
//!
//! ```text
//! cargo xtask shard-dump <shard>
//! cargo xtask shard-dump --store <dir> --plan <id> --observer <id> [--round <n>]
//! ```
//!
//! The first form reads one shard file. The second reads the observer's
//! verify shards of the plan in the store (`shards/<plan>/verify.<round>/`,
//! `spec/exec.md`), every round's or one round's. Each shard prints as one
//! JSON object on its own line: its path, `header`, `outcome` (status,
//! errors, warnings, message), its verdict's findings (kind, key, name;
//! `null` with no verdict) and its spellings' `failed` (`null` with no
//! spellings). The store is read, never opened: no lock is taken.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use slip_model::Shard;
use slip_model::json::{self, Value};

pub const USAGE: &str = "\
usage: cargo xtask shard-dump <shard>
       cargo xtask shard-dump --store <dir> --plan <id> --observer <id> [--round <n>]";

/// The shards a request names.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    File(PathBuf),
    Store { store: PathBuf, plan: String, observer: String, round: Option<u64> },
}

/// Reads the arguments.
pub fn parse(args: &[String]) -> Result<Request, String> {
    if let [one] = args
        && !one.starts_with("--")
    {
        return Ok(Request::File(PathBuf::from(one)));
    }
    let (mut store, mut plan, mut observer, mut round) = (None, None, None, None);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--store" => store = Some(PathBuf::from(value)),
            "--plan" => plan = Some(value.clone()),
            "--observer" => observer = Some(value.clone()),
            "--round" => {
                round = Some(value.parse().map_err(|_| format!("--round {value}: not a number"))?);
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    match (store, plan, observer) {
        (Some(store), Some(plan), Some(observer)) => {
            Ok(Request::Store { store, plan, observer, round })
        }
        _ => Err("give a shard path, or --store, --plan and --observer".to_owned()),
    }
}

/// The shard files `request` names, in round order.
pub fn shards(request: &Request) -> Result<Vec<PathBuf>, String> {
    let (store, plan, observer, round) = match request {
        Request::File(path) => return Ok(vec![path.clone()]),
        Request::Store { store, plan, observer, round } => (store, plan, observer, round),
    };
    let dir = store.join("shards").join(plan);
    let file = format!("{observer}.shard");
    if let Some(round) = round {
        return Ok(vec![dir.join(format!("verify.{round}")).join(file)]);
    }
    let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut found: Vec<(u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let round = name.strip_prefix("verify.")?.parse().ok()?;
            let path = entry.path().join(&file);
            path.is_file().then_some((round, path))
        })
        .collect();
    found.sort();
    Ok(found.into_iter().map(|(_, path)| path).collect())
}

/// One shard's dump: its path and [`Shard::audit_json`].
pub fn dump(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let shard = Shard::from_bytes(&bytes).map_err(|e| format!("{}: {e:?}", path.display()))?;
    let mut fields = vec![("path".to_owned(), Value::Str(path.to_string_lossy().into_owned()))];
    if let Value::Object(audit) = shard.audit_json() {
        fields.extend(audit);
    }
    Ok(Value::Object(fields))
}

pub fn main(args: &[String]) -> ExitCode {
    let paths = match parse(args).and_then(|request| shards(&request)) {
        Ok(paths) => paths,
        Err(m) => {
            eprintln!("xtask shard-dump: {m}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    if paths.is_empty() {
        eprintln!("xtask shard-dump: no shard of that observer");
        return ExitCode::from(1);
    }
    for path in paths {
        match dump(&path).and_then(|v| json::write_compact(&v).map_err(|e| format!("{e:?}"))) {
            Ok(line) => println!("{line}"),
            Err(m) => {
                eprintln!("xtask shard-dump: {m}");
                return ExitCode::from(1);
            }
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;

    #[test]
    fn dumps_an_observers_verify_shards_from_a_store() {
        let golden = include_bytes!("../../crates/slip_model/tests/golden/shard-verdict.json");
        let shard = Shard::from_json(&json::parse(golden).unwrap()).unwrap();
        let scratch = Scratch::in_temp("xtask-shard-dump").unwrap();
        let store = scratch.path().join("store");
        let (plan, observer) = ("p1", shard.observer.to_string());
        for round in [9, 7] {
            let dir = store.join("shards").join(plan).join(format!("verify.{round}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("{observer}.shard")), shard.to_bytes()).unwrap();
        }
        let args: Vec<String> =
            ["--store", &store.to_string_lossy(), "--plan", plan, "--observer", &observer]
                .map(str::to_owned)
                .into();
        let request = parse(&args).unwrap();
        let paths = shards(&request).unwrap();
        let rounds: Vec<String> = paths
            .iter()
            .map(|p| p.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(rounds, ["verify.7", "verify.9"]);
        let dump = dump(&paths[0]).unwrap();
        let outcome = dump.get("outcome").unwrap();
        assert_eq!(outcome.get("status").and_then(Value::as_str), Some("ok"));
        let findings = dump.get("findings").and_then(Value::as_array).unwrap();
        assert_eq!(findings[0].get("kind").and_then(Value::as_str), Some("changed"));
        assert!(findings[0].get("key").and_then(Value::as_str).is_some());
        assert_eq!(dump.get("spellings_failed"), Some(&Value::Null));
        let one = parse(&[paths[1].to_string_lossy().into_owned()]).unwrap();
        assert_eq!(shards(&one).unwrap(), [paths[1].clone()]);
        assert!(parse(&["--store".to_owned()]).is_err());
    }
}
