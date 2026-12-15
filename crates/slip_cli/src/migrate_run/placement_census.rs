//! WP-5294 and WP-5302 diagnostic ledger. Planning verdicts remain authoritative.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use slip_exec::store::Store;
use slip_kiln::openings::{
    AssumedExternalMacros, AssumedObservedArms, PlacementAssumptions, PlacementHazard,
    PlacementReason, PlacementSite, SplitPlacementSiteHazards, SplitPlacementSiteKind,
    SplitSegmentRefusal, WaivedArmTarget,
};
use slip_kiln::{PlacementCensusReports, SplitPlacementCensus};
use slip_model::Observer;
use slip_model::json::{self, Value};

use super::{json_obj, json_u64, opt_str, write_store_file_atomic};

pub(crate) const MARKER: &str = "placement-hazards.enabled";

pub(crate) fn publish(
    dir: &Path,
    observer: &Observer,
    reports: PlacementCensusReports,
) -> io::Result<()> {
    let path = dir.join(format!("{}.placement-hazards.jsonl", observer.id));
    let mut output = BufWriter::new(File::create(path)?);
    let id = observer.id.to_string();
    let main = String::from_utf8_lossy(&observer.main.path);
    for cut in reports.direct {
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
        write_row(&mut output, &row)?;
    }
    for split in reports.split {
        write_split(&mut output, &id, &main, split)?;
    }
    output.flush()
}

fn write_split(
    output: &mut impl Write,
    id: &str,
    main: &str,
    split: SplitPlacementCensus,
) -> io::Result<()> {
    let observed = split.report.verdict.err();
    let refusal = |r: SplitSegmentRefusal| Value::Str(format!("{:?}", r.reason));
    let (file, offset) =
        split.refusal_location.map_or((Value::Null, Value::Null), |(file, offset)| {
            (Value::Str(file), json_u64(u64::from(offset)))
        });
    write_row(
        output,
        &json_obj(vec![
            ("observer", string(id)),
            ("main", string(main)),
            ("query", string("split_session")),
            ("file", file),
            ("offset", offset),
            ("refusal", split.refusal.map_or(Value::Null, refusal)),
            ("diagnostic_refusal", observed.map_or(Value::Null, refusal)),
            ("diagnostic_agrees", Value::Bool(split.refusal == observed)),
            ("sites", json_u64(split.report.sites.len() as u64)),
        ]),
    )?;
    for mut site in split.report.sites {
        let hazards: Vec<_> = site
            .placement
            .take()
            .into_iter()
            .flat_map(|report| report.hazards.into_iter().map(hazard_json))
            .collect();
        if hazards.is_empty()
            && site.exempt_macros.is_empty()
            && site.exempted_hazards.is_empty()
            && site.refusal.is_none()
        {
            continue;
        }
        write_split_site(output, id, main, site, hazards)?;
    }
    Ok(())
}

fn write_split_site(
    output: &mut impl Write,
    id: &str,
    main: &str,
    site: SplitPlacementSiteHazards,
    hazards: Vec<Value>,
) -> io::Result<()> {
    let query = match site.kind {
        SplitPlacementSiteKind::SplitCut { .. } => "split_cut",
        SplitPlacementSiteKind::AddedDirective { .. } => "split_added_directive",
        SplitPlacementSiteKind::GuardDirective => "split_guard_directive",
    };
    let file = site.site.as_ref().map_or(Value::Null, |site| string(&site.file));
    let offset =
        site.site.as_ref().map_or(Value::Null, |site| json_u64(u64::from(site.byte_range.0)));
    let exempt_macros = site
        .exempt_macros
        .into_iter()
        .map(|pair| {
            json_obj(vec![
                ("opener", Value::Str(pair.opener_macro)),
                ("closer", Value::Str(pair.closer_macro)),
                ("site", pair.site.map_or(Value::Null, placement_site_json)),
            ])
        })
        .collect();
    write_row(
        output,
        &json_obj(vec![
            ("observer", string(id)),
            ("main", string(main)),
            ("query", string(query)),
            ("file", file),
            ("offset", offset),
            ("site_kind", Value::Str(site.kind.to_string())),
            ("site", site.site.map_or(Value::Null, placement_site_json)),
            (
                "refusal",
                site.refusal.map_or(Value::Null, |r| Value::Str(format!("{:?}", r.reason))),
            ),
            ("hazards", Value::Array(hazards)),
            ("exempt_macros", Value::Array(exempt_macros)),
            (
                "exempted_hazards",
                Value::Array(site.exempted_hazards.into_iter().map(hazard_json).collect()),
            ),
        ]),
    )
}

fn write_row(output: &mut impl Write, row: &Value) -> io::Result<()> {
    let line = json::write_compact(row).map_err(io::Error::other)?;
    writeln!(output, "{line}")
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
    let opener = hazard.chain_opener.map_or(Value::Null, placement_site_json);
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

fn placement_site_json(site: PlacementSite) -> Value {
    json_obj(vec![
        ("file", Value::Str(site.file)),
        ("byte_range", range(site.byte_range)),
        ("line", json_u64(u64::from(site.line))),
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

pub(super) fn collect(
    store: &Store,
    dir: &Path,
    round: u64,
    observers: &[Observer],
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
            let row =
                json::parse(line.as_bytes()).map_err(|err| format!("{}: {err}", path.display()))?;
            aggregate.add(&row)?;
            writeln!(output, "{line}").map_err(|err| err.to_string())?;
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
    split_sessions: u64,
    split_sites: u64,
    split_refusals: BTreeMap<String, u64>,
    classes: BTreeMap<HazardClass, (u64, Value)>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct HazardClass {
    query: String,
    rule: String,
    reason: String,
    unknown: Option<String>,
    waived: bool,
    exempted: bool,
}

impl Aggregate {
    fn add(&mut self, row: &Value) -> Result<(), String> {
        if row.get("diagnostic_agrees").and_then(Value::as_bool) == Some(false) {
            self.diagnostic_mismatches += 1;
        }
        let query = row.get("query").and_then(Value::as_str).ok_or("missing placement query")?;
        if query == "split_session" {
            self.split_sessions += 1;
            if let Some(reason) = row.get("refusal").and_then(Value::as_str) {
                *self.split_refusals.entry(reason.to_owned()).or_default() += 1;
            }
            return Ok(());
        }
        let class_query = if query.starts_with("split_") {
            self.split_sites += 1;
            query
        } else {
            self.cuts += 1;
            if row.get("kiln_verdict").and_then(Value::as_str) == Some("admitted") {
                self.receipt_refusals += 1;
            }
            "direct"
        };
        let hazards = row.get("hazards").and_then(Value::as_array).ok_or("missing hazards")?;
        for hazard in hazards {
            self.add_hazard(row, hazard, class_query, false)?;
        }
        if let Some(hazards) = row.get("exempted_hazards").and_then(Value::as_array) {
            for hazard in hazards {
                self.add_hazard(row, hazard, class_query, true)?;
            }
        }
        Ok(())
    }

    fn add_hazard(
        &mut self,
        row: &Value,
        hazard: &Value,
        query: &str,
        exempted: bool,
    ) -> Result<(), String> {
        let member = |key| hazard.get(key).and_then(Value::as_str).map(str::to_owned);
        let class = HazardClass {
            query: query.to_owned(),
            rule: member("rule").ok_or("missing placement rule")?,
            reason: member("reason").ok_or("missing placement reason")?,
            unknown: member("a5_unknown_cause"),
            waived: hazard.get("waived").and_then(Value::as_bool).ok_or("missing waiver flag")?,
            exempted,
        };
        let (count, _) = self.classes.entry(class).or_insert_with(|| {
            let example = ["observer", "main", "query", "file", "offset", "site_kind"]
                .into_iter()
                .filter_map(|key| row.get(key).cloned().map(|value| (key, value)))
                .collect();
            (0, json_obj(example))
        });
        *count += 1;
        Ok(())
    }

    fn json(self, file: String, requested_observers: u64) -> Value {
        let classes = self
            .classes
            .into_iter()
            .map(|(class, (count, example))| {
                json_obj(vec![
                    ("query", Value::Str(class.query)),
                    ("rule", Value::Str(class.rule)),
                    ("reason", Value::Str(class.reason)),
                    ("a5_unknown_cause", opt_str(class.unknown.as_deref())),
                    ("waived", Value::Bool(class.waived)),
                    ("exempted", Value::Bool(class.exempted)),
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
            ("split_sessions", json_u64(self.split_sessions)),
            ("split_sites", json_u64(self.split_sites)),
            ("split_refusals", super::map_to_json(&self.split_refusals)),
            ("classes", Value::Array(classes)),
        ])
    }
}
