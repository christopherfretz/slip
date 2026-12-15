//! WP-5294 diagnostic ledger. The mapper's placement answer remains authoritative.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use slip_exec::store::Store;
use slip_kiln::PlacementCensusCut;
use slip_kiln::openings::{
    AssumedExternalMacros, AssumedObservedArms, MacroDirectiveKind, MacroUnknownCause,
    MacroUnknownProvenance, PlacementAssumptions, PlacementHazard, PlacementReason, PlacementSite,
    WaivedArmTarget,
};
use slip_model::Observer;
use slip_model::json::{self, Value};

use super::{json_obj, json_u64, opt_str, write_store_file_atomic};

/// Each entry is the intact diagnostic record returned for one name.
pub(super) type Origins = BTreeMap<String, Vec<Value>>;

pub(crate) const MARKER: &str = "placement-hazards.enabled";

pub(super) fn requested() -> bool {
    std::env::var_os("SLIP_PLACEMENT_HAZARD_CENSUS").as_deref() == Some(std::ffi::OsStr::new("1"))
}

fn site_json(site: PlacementSite) -> Value {
    json_obj(vec![
        ("file", Value::Str(site.file)),
        ("byte_range", range(site.byte_range)),
        ("line", json_u64(u64::from(site.line))),
    ])
}

/// Use the model's byte-string representation for a non-UTF-8 directory.
/// Replacement characters would collapse different command origins.
fn directory_json(path: &Path) -> Value {
    use std::fmt::Write as _;
    if let Some(text) = path.to_str() {
        return string(text);
    }
    let mut hex = String::new();
    for byte in path.as_os_str().as_encoded_bytes() {
        let _ = write!(hex, "{byte:02x}");
    }
    json_obj(vec![("hex", Value::Str(hex))])
}

pub(super) fn provenance_json(provenance: MacroUnknownProvenance) -> Value {
    let tu = provenance.origin_tu;
    let directory = tu.working_directory.as_deref().map_or(Value::Null, directory_json);
    let origin = json_obj(vec![
        ("main_file", opt_str(tu.main_file.as_deref())),
        ("working_directory", directory),
        ("command_tag", opt_str(tu.command_tag.as_deref())),
    ]);
    let directives = provenance
        .directives
        .into_iter()
        .map(|directive| {
            let kind = match directive.kind {
                MacroDirectiveKind::Define => "define",
                MacroDirectiveKind::Undef => "undef",
                MacroDirectiveKind::Include => "include",
                MacroDirectiveKind::PushPopMacro => "push_pop_macro",
            };
            json_obj(vec![
                ("site", site_json(directive.site)),
                ("name", Value::Str(directive.name)),
                ("kind", string(kind)),
                ("skipped", Value::Bool(directive.skipped)),
            ])
        })
        .collect();
    let (source, cause) = match provenance.cause {
        MacroUnknownCause::Placement(reason) => ("placement", reason.to_string()),
        MacroUnknownCause::Neutrality(reason) => ("neutrality", format!("{reason:?}")),
    };
    json_obj(vec![
        ("origin_tu", origin),
        ("names", Value::Array(provenance.names.into_iter().map(Value::Str).collect())),
        ("directives", Value::Array(directives)),
        ("source", string(source)),
        ("cause", Value::Str(cause)),
    ])
}

pub(crate) fn publish(
    dir: &Path,
    observer: &Observer,
    cuts: Vec<PlacementCensusCut>,
) -> io::Result<()> {
    let path = dir.join(format!("{}.placement-hazards.jsonl", observer.id));
    let mut output = BufWriter::new(File::create(path)?);
    let id = observer.id.to_string();
    let main = String::from_utf8_lossy(&observer.main.path);
    for cut in cuts {
        let verdict = cut.report.as_ref().map(|report| &report.verdict);
        let row = json_obj(vec![
            ("observer", string(&id)),
            ("main", string(&main)),
            ("query", string(cut.query)),
            ("file", Value::Str(cut.file)),
            ("offset", json_u64(u64::from(cut.offset))),
            ("refusal", Value::Str(reason_class(cut.refusal))),
            (
                "kiln_verdict",
                cut.kiln_refusal
                    .map_or_else(|| string("admitted"), |r| Value::Str(reason_class(r))),
            ),
            (
                "diagnostic_verdict",
                match verdict {
                    Some(Ok(_)) => string("admitted"),
                    Some(Err(reason)) => Value::Str(reason_class(*reason)),
                    None => Value::Null,
                },
            ),
            (
                "diagnostic_agrees",
                verdict.map_or(Value::Null, |v| {
                    Value::Bool(v.as_ref().err().copied() == cut.kiln_refusal)
                }),
            ),
            (
                "hazards",
                Value::Array(
                    cut.report
                        .into_iter()
                        .flat_map(|report| report.hazards.into_iter().map(hazard_json))
                        .collect(),
                ),
            ),
        ]);
        let line = json::write_compact(&row).map_err(io::Error::other)?;
        writeln!(output, "{line}")?;
    }
    output.flush()
}

fn hazard_json(hazard: PlacementHazard) -> Value {
    let arms = hazard
        .arms
        .into_iter()
        .map(|arm| {
            let mut fields = site_fields(arm.file, arm.byte_range, arm.chain_id, arm.arm_index);
            fields.push(("condition", Value::Str(arm.condition_text)));
            fields.push(("liveness", Value::Str(arm.liveness.to_string())));
            json_obj(fields)
        })
        .collect();
    let opener = hazard.chain_opener.map_or(Value::Null, site_json);
    let a5 = match hazard.a5_macros {
        AssumedExternalMacros::None => Value::Null,
        AssumedExternalMacros::Known(names) => {
            Value::Array(names.into_iter().map(Value::Str).collect())
        }
        AssumedExternalMacros::Unknown => string("unknown"),
    };
    let a6 = match hazard.a6_receipt {
        AssumedObservedArms::None => Value::Null,
        AssumedObservedArms::Unknown => string("unknown"),
        AssumedObservedArms::Known(targets) => {
            Value::Array(targets.into_iter().map(receipt_json).collect())
        }
    };
    json_obj(vec![
        ("rule", Value::Str(hazard.rule.to_string())),
        ("reason", Value::Str(reason_class(hazard.reason))),
        ("chain_opener", opener),
        ("arms", Value::Array(arms)),
        ("a5_names", a5),
        (
            "a5_unknown_cause",
            opt_str(hazard.a5_unknown_reason.map(|cause| cause.to_string()).as_deref()),
        ),
        (
            "a5_unknown_provenance",
            Value::Array(hazard.a5_unknown_provenance.into_iter().map(provenance_json).collect()),
        ),
        ("a6_receipt", a6),
        (
            "a6_held",
            Value::Bool(
                hazard.waived_by.contains(PlacementAssumptions::A6_OBSERVED_CONFIGURATIONS),
            ),
        ),
        ("waived", Value::Bool(!hazard.waived_by.is_empty())),
        ("waived_by", Value::Array(hazard.waived_by.tags().into_iter().map(string).collect())),
    ])
}

fn receipt_json(target: WaivedArmTarget) -> Value {
    let (kind, file, bytes, chain, arm, text) = match target {
        WaivedArmTarget::ConditionalArm {
            file,
            chain_id,
            arm_index,
            byte_range,
            condition_text,
        } => ("conditional_arm", file, byte_range, chain_id, arm_index, condition_text),
        WaivedArmTarget::SkippedInclude { file, chain_id, arm_index, byte_range, include_text } => {
            ("skipped_include", file, byte_range, chain_id, arm_index, include_text)
        }
    };
    let mut fields = site_fields(file, bytes, chain, arm);
    fields.push(("kind", string(kind)));
    fields.push(("text", Value::Str(text)));
    json_obj(fields)
}

fn site_fields(
    file: String,
    bytes: (u32, u32),
    chain: u32,
    arm: u32,
) -> Vec<(&'static str, Value)> {
    vec![
        ("file", Value::Str(file)),
        ("byte_range", range(bytes)),
        ("chain", json_u64(u64::from(chain))),
        ("arm", json_u64(u64::from(arm))),
    ]
}

fn range((start, end): (u32, u32)) -> Value {
    Value::Array(vec![json_u64(u64::from(start)), json_u64(u64::from(end))])
}

fn reason_class(reason: PlacementReason) -> String {
    match reason {
        PlacementReason::ConditionalArmChangesScope { .. } => {
            "ConditionalArmChangesScope".to_owned()
        }
        PlacementReason::ConditionalEntry { .. } => "ConditionalEntry".to_owned(),
        _ => format!("{reason:?}"),
    }
}

fn string(text: &str) -> Value {
    Value::Str(text.to_owned())
}

/// Join only the closure used by this query. Local Unknown reports
/// already carry their own provenance, even when discovery found no
/// finite name set and therefore never ran a name check.
fn import_origins(row: &mut Value, facts: &Origins, edits: &Origins) -> Result<(), String> {
    let origins = match row.get("query").and_then(Value::as_str) {
        Some("fact") => facts,
        Some("edit") => edits,
        _ => return Err("invalid placement query".into()),
    };
    if origins.is_empty() {
        return Ok(());
    }
    let Some(Value::Array(hazards)) = member_mut(row, "hazards") else {
        return Err("missing placement hazards".into());
    };
    for hazard in hazards {
        if hazard.get("waived").and_then(Value::as_bool) != Some(false) {
            continue;
        }
        let Some(names) = hazard.get("a5_names").and_then(Value::as_array) else {
            continue;
        };
        let imports = names
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|name| origins.get(name))
            .flatten()
            .collect::<Vec<_>>();
        if imports.is_empty() {
            continue;
        }
        let Some(Value::Array(records)) = member_mut(hazard, "a5_unknown_provenance") else {
            return Err("missing placement provenance".into());
        };
        for record in imports {
            if !records.contains(record) {
                records.push(record.clone());
            }
        }
    }
    Ok(())
}

fn member_mut<'a>(value: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    let Value::Object(members) = value else { return None };
    members.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub(super) fn collect(
    store: &Store,
    dir: &Path,
    round: u64,
    observers: &[Observer],
    facts: &Origins,
    edits: &Origins,
) -> Result<Value, String> {
    let name = format!("placement-hazards.{round}.jsonl");
    let temp = dir.join(&name);
    let mut output =
        BufWriter::new(File::create(&temp).map_err(|e| format!("{}: {e}", temp.display()))?);
    let mut aggregate = Aggregate::default();
    for observer in observers {
        let path = dir.join(format!("{}.placement-hazards.jsonl", observer.id));
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("{}: {err}", path.display())),
        };
        aggregate.observers += 1;
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|err| format!("{}: {err}", path.display()))?;
            let mut row =
                json::parse(line.as_bytes()).map_err(|err| format!("{}: {err}", path.display()))?;
            import_origins(&mut row, facts, edits)?;
            aggregate.add(&row)?;
            let rendered = json::write_compact(&row).map_err(|err| err.to_string())?;
            writeln!(output, "{rendered}").map_err(|err| err.to_string())?;
        }
    }
    output.flush().map_err(|err| err.to_string())?;
    fs::rename(&temp, store.root().join(&name)).map_err(|err| err.to_string())?;
    let summary = aggregate.json(name, observers.len() as u64);
    let rendered = json::write_pretty(&summary).map_err(|err| err.to_string())?;
    write_store_file_atomic(
        store,
        &format!("placement-hazards.{round}.summary.json"),
        rendered.as_bytes(),
    )
    .map_err(|err| format!("{err:?}"))?;
    Ok(summary)
}

#[derive(Default)]
struct Aggregate {
    observers: u64,
    cuts: u64,
    receipt_refusals: u64,
    diagnostic_mismatches: u64,
    classes: BTreeMap<HazardClass, (u64, Value)>,
}

type HazardClass = (String, String, Option<String>, bool);

impl Aggregate {
    fn add(&mut self, row: &Value) -> Result<(), String> {
        self.cuts += 1;
        if row.get("kiln_verdict").and_then(Value::as_str) == Some("admitted") {
            self.receipt_refusals += 1;
        }
        if row.get("diagnostic_agrees").and_then(Value::as_bool) == Some(false) {
            self.diagnostic_mismatches += 1;
        }
        let hazards = row.get("hazards").and_then(Value::as_array).ok_or("missing hazards")?;
        for hazard in hazards {
            let member = |key| hazard.get(key).and_then(Value::as_str).map(str::to_owned);
            let rule = member("rule").ok_or("missing placement rule")?;
            let reason = member("reason").ok_or("missing placement reason")?;
            let unknown = member("a5_unknown_cause");
            let waived =
                hazard.get("waived").and_then(Value::as_bool).ok_or("missing waiver flag")?;
            let (count, _) =
                self.classes.entry((rule, reason, unknown, waived)).or_insert_with(|| {
                    let example = ["observer", "main", "query", "file", "offset"]
                        .into_iter()
                        .filter_map(|key| row.get(key).cloned().map(|value| (key, value)))
                        .collect();
                    (0, json_obj(example))
                });
            *count += 1;
        }
        Ok(())
    }

    fn json(self, file: String, requested_observers: u64) -> Value {
        let classes = self
            .classes
            .into_iter()
            .map(|((rule, reason, unknown, waived), (count, example))| {
                json_obj(vec![
                    ("rule", Value::Str(rule)),
                    ("reason", Value::Str(reason)),
                    ("a5_unknown_cause", opt_str(unknown.as_deref())),
                    ("waived", Value::Bool(waived)),
                    ("count", json_u64(count)),
                    ("example", example),
                ])
            })
            .collect();
        json_obj(vec![
            ("file", Value::Str(file)),
            ("requested_observers", json_u64(requested_observers)),
            ("reported_observers", json_u64(self.observers)),
            ("refused_cuts", json_u64(self.cuts)),
            ("receipt_refusals", json_u64(self.receipt_refusals)),
            ("diagnostic_mismatches", json_u64(self.diagnostic_mismatches)),
            ("classes", Value::Array(classes)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn wp230_preserves_non_utf8_working_directory_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/a/\xff"));
        assert_eq!(directory_json(path).get("hex"), Some(&string("2f612fff")));
    }

    // WP-452. The fixed survey and the round's edits close independently.
    #[test]
    fn wp230_imports_only_the_matching_closure_once_per_origin() {
        let source = br#"{"query":"edit","hazards":[
          {"a5_names":["X","Y"],"waived":false,"a5_unknown_provenance":[]},
          {"a5_names":["Z"],"waived":false,"a5_unknown_provenance":[]},
          {"a5_names":["X"],"waived":true,"a5_unknown_provenance":[]},
          {"a5_names":"unknown","waived":false,"a5_unknown_provenance":[{"local":true}]}
        ]}"#;
        let fact = json::parse(br#"{"origin_tu":{"command_tag":"0:4"}}"#).unwrap();
        let a = json::parse(br#"{"origin_tu":{"command_tag":"0:2"}}"#).unwrap();
        let b = json::parse(br#"{"origin_tu":{"command_tag":"0:3"}}"#).unwrap();
        let facts = Origins::from([("X".into(), vec![fact.clone()])]);
        let edits = Origins::from([
            ("X".into(), vec![a.clone(), b.clone()]),
            ("Y".into(), vec![a.clone()]),
        ]);
        for (query, expected) in [("fact", vec![fact]), ("edit", vec![a, b])] {
            let mut row = json::parse(source).unwrap();
            *member_mut(&mut row, "query").unwrap() = string(query);
            let original = row.clone();
            import_origins(&mut row, &facts, &edits).unwrap();
            let hazards = row.get("hazards").unwrap().as_array().unwrap();
            assert_eq!(hazards[0].get("a5_unknown_provenance"), Some(&Value::Array(expected)));
            assert_eq!(hazards[1..], original.get("hazards").unwrap().as_array().unwrap()[1..]);
        }
    }
}
