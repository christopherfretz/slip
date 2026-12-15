//! Probe for Kiln's reverse ABI query. Reopen the original pre-image commands
//! and join the final fold's selected unit IDs to Kiln declaration identities.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use slip_digest::moved_key_probe::{Coverage, Unkeyable, selected_keys};
use slip_kiln::kiln::ast::linkage::{LanguageLinkage, Linkage};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::declared::Declared;
use slip_model::json::{self, Value};
use slip_model::{Digest, Phase, Plan, Shard, Status};

fn array(values: impl IntoIterator<Item = impl ToString>) -> Value {
    Value::Array(values.into_iter().map(|s| Value::Str(s.to_string())).collect())
}

fn unkeyable_row(row: &Unkeyable, source_root: &Path) -> Value {
    let source = Path::new(std::ffi::OsStr::from_bytes(&row.file));
    let relative = source.strip_prefix(source_root).ok().and_then(Path::to_str);
    let reason =
        if row.formal_linkage == Linkage::Internal && row.language_linkage != LanguageLinkage::C {
            "internal_linkage"
        } else {
            "kiln_decl_identity_unavailable"
        };
    let offset = |value: Option<u32>| value.map_or(Value::Null, |v| Value::Int(v.into()));
    Value::Object(vec![
        ("unit".to_owned(), Value::Str(row.unit.to_string())),
        ("file".to_owned(), relative.map_or(Value::Null, |p| Value::Str(p.to_owned()))),
        ("lo".to_owned(), offset(row.lo)),
        ("hi".to_owned(), offset(row.hi)),
        ("decl_kind".to_owned(), Value::Str(format!("{:?}", row.kind))),
        ("identity_kind".to_owned(), Value::Str(format!("{:?}", row.identity_kind))),
        ("formal_linkage".to_owned(), Value::Str(format!("{:?}", row.formal_linkage))),
        ("language_linkage".to_owned(), Value::Str(format!("{:?}", row.language_linkage))),
        ("anonymous_namespace".to_owned(), Value::Bool(row.in_anonymous_namespace)),
        ("macro_origin".to_owned(), Value::Bool(row.macro_origin)),
        ("reason".to_owned(), Value::Str(reason.to_owned())),
    ])
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (compare_kiln, args) = match args.split_last() {
        Some((flag, rest)) if flag == "--compare-kiln" => (true, rest),
        _ => (false, args.as_slice()),
    };
    let [keep, plan_id, source_root, index, jobs] = args else {
        return Err(
            "usage: export_moved_keys KEEP PLAN_ID LLVM_PROJECT_SRC_ROOT INDEX JOBS [--compare-kiln]"
                .into(),
        );
    };
    let (index, jobs): (usize, usize) = (index.parse()?, jobs.parse()?);
    if index >= jobs {
        return Err("worker index must be less than jobs".into());
    }
    let keep = Path::new(keep);
    let source_root = fs::canonicalize(source_root)?;
    let store = keep.join("verify-store");
    let plan_bytes = fs::read(store.join("plans").join(format!("{plan_id}.plan")))?;
    if slip_model::formats::content_id(&plan_bytes)?.to_string() != *plan_id {
        return Err("PLAN does not have the requested content ID".into());
    }
    let plan = Plan::from_bytes(&plan_bytes)?;
    let export_kiln = slip_kiln::kiln_version();
    if plan.tool_kiln != export_kiln && !compare_kiln {
        return Err(
            format!("PLAN needs Kiln {}, exporter has {}", plan.tool_kiln, export_kiln).into()
        );
    }
    let declared = Declared::from_bytes(&fs::read(keep.join("declared.decl"))?)?;
    if declared.rules().is_empty() {
        return Err("DECL has no migration rule".into());
    }
    let summary = json::parse(&fs::read(keep.join("summary.json"))?)?;
    if summary.get("plan").and_then(Value::as_str) != Some(plan_id)
        || summary.get("plan_state").and_then(Value::as_str) != Some("complete")
    {
        return Err("summary does not describe a complete migration of the requested PLAN".into());
    }
    let movers: BTreeSet<_> = summary
        .get("sides")
        .and_then(|s| s.get("movers"))
        .and_then(Value::as_array)
        .ok_or("summary has no final mover set")?
        .iter()
        .map(|v| v.as_str().and_then(|s| Digest::from_hex(s)).ok_or("invalid mover unit ID"))
        .collect::<Result<_, _>>()?;

    for observer in plan.observers.iter().skip(index).step_by(jobs) {
        let main = Path::new(std::ffi::OsStr::from_bytes(&observer.main.path))
            .strip_prefix(&source_root)?
            .to_str()
            .ok_or("main path is not UTF-8")?;
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        let (parsed, coverage) = parse_observer_with(observer, Phase::Map, 0, options, |unit| {
            slip_digest::map::with_input(unit, &|path| path.to_vec(), |input| {
                selected_keys(input, &movers)
            })
        })?;
        let original_path =
            store.join("shards").join(plan_id).join("map.0").join(format!("{}.shard", observer.id));
        let original = match fs::read(original_path) {
            Ok(bytes) => Some(Shard::from_bytes(&bytes)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let inputs = match original.as_ref().and_then(|old| old.inputs.as_ref()) {
            Some(old) if parsed.inputs.as_ref() == Some(old) => "matched",
            Some(_) => "different",
            None => "unavailable",
        };
        let status = parsed.outcome.status;
        let coverage = if status == Status::Ok {
            coverage.ok_or("successful parse did not run export")??
        } else {
            Coverage::default()
        };
        let row = Value::Object(vec![
            ("main".to_owned(), Value::Str(main.to_owned())),
            ("command_id".to_owned(), Value::Str(observer.id.to_string())),
            ("plan_kiln".to_owned(), Value::Str(plan.tool_kiln.clone())),
            ("export_kiln".to_owned(), Value::Str(export_kiln.to_owned())),
            ("moved_keys".to_owned(), array(coverage.keys)),
            ("matched_units".to_owned(), array(coverage.matched)),
            ("unkeyable_units".to_owned(), array(coverage.unkeyable.iter().map(|row| row.unit))),
            (
                "unkeyable_details".to_owned(),
                Value::Array(
                    coverage.unkeyable.iter().map(|row| unkeyable_row(row, &source_root)).collect(),
                ),
            ),
            ("inputs".to_owned(), Value::Str(inputs.to_owned())),
            ("status".to_owned(), Value::Str(status.name().to_owned())),
        ]);
        println!("{}", json::write_compact(&row)?);
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("export_moved_keys: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
