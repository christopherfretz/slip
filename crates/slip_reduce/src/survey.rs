//! Survey fold aggregator, census summary and report renderer
//! (`docs/design/09-namespace-migration.md` §11.1, `spec/migrate.md` §10,
//! work package WP-192).
//!
//! Pure over model types: no Kiln dependency. Plugs [`SurveyCollector`] into
//! `slip_reduce::fold::fold` via [`FoldRule`] (consuming WP-192's raw fact
//! kinds `16..=28` in one streaming pass without modifying `fold.rs`), then
//! builds the 12-section [`SurveyReport`] in both deterministic human-readable
//! text and `--format json` (`format: "slip.survey.v1"`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use slip_model::Digest;
use slip_model::json::{self, Value};
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    AdlUseEntry, AdlUsesFact, AliasesFact, BlockDisposition, DirectivesFact, FACT_KIND_ADL_USES,
    FACT_KIND_ALIASES, FACT_KIND_DIRECTIVE_TABLE, FACT_KIND_DIRECTIVES, FACT_KIND_GENERATED,
    FACT_KIND_MACRO_NAMES, FACT_KIND_NAMES, FACT_KIND_READONLY_REFS, FACT_KIND_ROOT_ENTITIES,
    FACT_KIND_SHADOWS, FACT_KIND_SIGNATURES, FACT_KIND_STRINGS_RTTI, FACT_KIND_UNCOVERED,
    GeneratedFact, MacroExpansionObs, MacroNamesFact, MigrateRule, NamesFact, ReadOnlyRefEntry,
    ReadOnlyRefsFact, RootEntitiesFact, ShadowsFact, SignaturesFact, StayReason, StringsRttiEntry,
    StringsRttiFact, StringsRttiKind, UncoveredCause, UncoveredFact, UncoveredRange,
};
use slip_model::unit_ref;
use slip_model::{Shard, Status};

use crate::Shards;
use crate::fold::{
    DirectiveTie, EntityInfo, FoldContext, FoldOutput, FoldRule, PolicyBinding, PolicyTargetForm,
};

/// JSON format identifier for `slip migrate survey --format json`.
pub const SURVEY_JSON_FORMAT: &str = "slip.survey.v1";

/// JSON format identifier matching WP-166's `<store>/census.json`.
pub const CENSUS_JSON_FORMAT: &str = "slip.census.v1";

/// Maximum sample observers per census cause (matches WP-166).
pub const CENSUS_SAMPLE_OBSERVERS: usize = 5;

// ---------------------------------------------------------------------------
// SurveyCollector: pluggable FoldRule ingesting WP-192 raw facts (16..=28)

const SURVEY_FACT_KINDS: &[u64] = &[
    FACT_KIND_SIGNATURES,
    FACT_KIND_ADL_USES,
    FACT_KIND_NAMES,
    FACT_KIND_ROOT_ENTITIES,
    FACT_KIND_SHADOWS,
    FACT_KIND_DIRECTIVES,
    FACT_KIND_DIRECTIVE_TABLE,
    FACT_KIND_MACRO_NAMES,
    FACT_KIND_ALIASES,
    FACT_KIND_UNCOVERED,
    FACT_KIND_STRINGS_RTTI,
    FACT_KIND_READONLY_REFS,
    FACT_KIND_GENERATED,
];

#[derive(Clone, Debug)]
struct RootEntityAcc {
    key: Digest,
    unit: Digest,
    kind: KeyKind,
    ident: Vec<u8>,
    name: String,
    ever_defined: bool,
    files: BTreeSet<Vec<u8>>,
}

#[derive(Clone, Debug)]
struct MacroAcc {
    file: Vec<u8>,
    name: Vec<u8>,
    is_readonly: bool,
    is_crossing: bool,
    total_expansions: u64,
    expansions: BTreeSet<MacroExpansionObs>,
}

#[derive(Clone, Debug)]
struct UncoveredFileAcc {
    entered_only_via_readonly: bool,
    /// Intersected uncovered ranges across every distinct blob observed for this file.
    ranges: Vec<UncoveredRange>,
}

#[derive(Clone, Debug, Default)]
struct GeneratedFileAcc {
    opens_root: bool,
    included_in_root: bool,
    mentions_root_qualifier: bool,
    referenced_keys: BTreeSet<Digest>,
}

/// Snapshot captured from [`SurveyCollector`] once `fold()` converges.
#[derive(Clone, Debug, Default)]
pub struct SurveySnapshot {
    entities: BTreeMap<Digest, EntityInfo>,
    local_entities: BTreeMap<(Digest, Vec<u8>), EntityInfo>,
    stay_set: BTreeMap<Digest, BTreeSet<StayReason>>,
    root_entities: BTreeMap<Digest, RootEntityAcc>,
    readonly_refs: BTreeMap<Vec<u8>, Vec<ReadOnlyRefEntry>>,
    adl_uses: Vec<(Vec<u8>, AdlUseEntry)>,
    macros: BTreeMap<(Vec<u8>, u64, u64, Vec<u8>), MacroAcc>,
    generated: BTreeMap<Vec<u8>, GeneratedFileAcc>,
    uncovered: BTreeMap<Vec<u8>, UncoveredFileAcc>,
    /// Number of observers that emitted a `FACT_KIND_UNCOVERED` row for each file.
    uncovered_observer_count: BTreeMap<Vec<u8>, u64>,
    strings_rtti: BTreeMap<Vec<u8>, BTreeSet<StringsRttiEntry>>,
    /// Per-file count of owned directives and aliases (used in estimate).
    directives_per_file: BTreeMap<Vec<u8>, u64>,
    aliases_per_file: BTreeMap<Vec<u8>, u64>,
    /// All distinct owned files read by at least one observer.
    read_owned_files: BTreeSet<Vec<u8>>,
}

impl SurveySnapshot {
    /// Set of owned files observed by at least one observer (from `UncoveredFact`).
    pub fn read_owned_files(&self) -> &BTreeSet<Vec<u8>> {
        &self.read_owned_files
    }
}

/// Shared handle through which the caller retrieves [`SurveySnapshot`] after `fold()`.
#[derive(Clone, Debug, Default)]
pub struct SurveyHandle(Arc<Mutex<Option<SurveySnapshot>>>);

impl SurveyHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn take(&self) -> Option<SurveySnapshot> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Pluggable [`FoldRule`] that ingests WP-192's raw facts (`16..=28`) during
/// `slip_reduce::fold::fold` without adding any stay reasons of its own.
#[derive(Debug)]
pub struct SurveyCollector {
    handle: SurveyHandle,
    state: SurveySnapshot,
}

impl SurveyCollector {
    pub fn new(handle: SurveyHandle) -> Self {
        SurveyCollector { handle, state: SurveySnapshot::default() }
    }

    fn ingest_root_entities(&mut self, file: &[u8], payload: &[u8]) -> Result<(), String> {
        let fact = RootEntitiesFact::from_bytes(payload).map_err(|e| e.to_string())?;
        for ent in fact.entities {
            let acc = self.state.root_entities.entry(ent.key).or_insert_with(|| RootEntityAcc {
                key: ent.key,
                unit: ent.unit,
                kind: ent.kind,
                ident: ent.ident.clone(),
                name: ent.name.clone(),
                ever_defined: false,
                files: BTreeSet::new(),
            });
            acc.ever_defined |= ent.is_defined;
            acc.files.insert(file.to_vec());
            if ent.name < acc.name {
                acc.name = ent.name;
            }
        }
        Ok(())
    }

    fn ingest_macro_names(
        &mut self,
        file: &[u8],
        payload: &[u8],
        multiplicity: u64,
    ) -> Result<(), String> {
        let fact = MacroNamesFact::from_bytes(payload).map_err(|e| e.to_string())?;
        for m in fact.macros {
            let key = (file.to_vec(), m.def_lo, m.def_hi, m.name.clone());
            let acc = self.state.macros.entry(key).or_insert_with(|| MacroAcc {
                file: file.to_vec(),
                name: m.name,
                is_readonly: m.is_readonly,
                is_crossing: m.is_crossing,
                total_expansions: 0,
                expansions: BTreeSet::new(),
            });
            acc.is_readonly |= m.is_readonly;
            acc.is_crossing |= m.is_crossing;
            acc.total_expansions =
                acc.total_expansions.saturating_add(m.expansion_count.saturating_mul(multiplicity));
            acc.expansions.extend(m.expansions);
        }
        Ok(())
    }

    fn ingest_uncovered(
        &mut self,
        file: &[u8],
        payload: &[u8],
        multiplicity: u64,
    ) -> Result<(), String> {
        let fact = UncoveredFact::from_bytes(payload).map_err(|e| e.to_string())?;
        self.state.read_owned_files.insert(file.to_vec());
        *self.state.uncovered_observer_count.entry(file.to_vec()).or_default() += multiplicity;
        match self.state.uncovered.get_mut(file) {
            None => {
                self.state.uncovered.insert(
                    file.to_vec(),
                    UncoveredFileAcc {
                        entered_only_via_readonly: fact.entered_only_via_readonly,
                        ranges: fact.ranges,
                    },
                );
            }
            Some(cur) => {
                cur.entered_only_via_readonly &= fact.entered_only_via_readonly;
                cur.ranges = intersect_uncovered_ranges(&cur.ranges, &fact.ranges);
            }
        }
        Ok(())
    }
}

type ClosureSiteSet = BTreeSet<(String, u64, u64)>;

fn touch_dir<'a>(
    map: &'a mut BTreeMap<String, EstimateDirRow>,
    dir: &str,
) -> &'a mut EstimateDirRow {
    map.entry(dir.to_owned()).or_insert_with(|| EstimateDirRow {
        dir: dir.to_owned(),
        movers: 0,
        stayers: 0,
        edits_expected: 0,
        refusals_expected: 0,
    })
}

impl FoldRule for SurveyCollector {
    fn name(&self) -> &'static str {
        "m4-s0-survey"
    }

    fn fact_kinds(&self) -> &[u64] {
        SURVEY_FACT_KINDS
    }

    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        multiplicity: u64,
    ) -> Result<(), String> {
        match kind {
            FACT_KIND_SIGNATURES => {
                // Validate decode (S4 fold rule lands in M4-R2).
                let _ = SignaturesFact::from_bytes(payload).map_err(|e| e.to_string())?;
            }
            FACT_KIND_ADL_USES => {
                let fact = AdlUsesFact::from_bytes(payload).map_err(|e| e.to_string())?;
                for u in fact.uses {
                    self.state.adl_uses.push((file.to_vec(), u));
                }
            }
            FACT_KIND_NAMES => {
                let _ = NamesFact::from_bytes(payload).map_err(|e| e.to_string())?;
            }
            FACT_KIND_ROOT_ENTITIES => self.ingest_root_entities(file, payload)?,
            FACT_KIND_SHADOWS => {
                let _ = ShadowsFact::from_bytes(payload).map_err(|e| e.to_string())?;
            }
            FACT_KIND_DIRECTIVES => {
                let fact = DirectivesFact::from_bytes(payload).map_err(|e| e.to_string())?;
                let slot = self.state.directives_per_file.entry(file.to_vec()).or_default();
                *slot = (*slot).max(fact.entries.len() as u64);
            }
            FACT_KIND_MACRO_NAMES => self.ingest_macro_names(file, payload, multiplicity)?,
            FACT_KIND_ALIASES => {
                let fact = AliasesFact::from_bytes(payload).map_err(|e| e.to_string())?;
                let slot = self.state.aliases_per_file.entry(file.to_vec()).or_default();
                *slot = (*slot).max(fact.aliases.len() as u64);
            }
            FACT_KIND_UNCOVERED => self.ingest_uncovered(file, payload, multiplicity)?,
            FACT_KIND_STRINGS_RTTI => {
                let fact = StringsRttiFact::from_bytes(payload).map_err(|e| e.to_string())?;
                self.state.strings_rtti.entry(file.to_vec()).or_default().extend(fact.entries);
            }
            FACT_KIND_READONLY_REFS => {
                let fact = ReadOnlyRefsFact::from_bytes(payload).map_err(|e| e.to_string())?;
                let bucket = self.state.readonly_refs.entry(file.to_vec()).or_default();
                bucket.extend(fact.refs);
            }
            FACT_KIND_GENERATED => {
                let fact = GeneratedFact::from_bytes(payload).map_err(|e| e.to_string())?;
                let acc = self.state.generated.entry(file.to_vec()).or_default();
                acc.opens_root |= fact.opens_root;
                acc.included_in_root |= fact.included_in_root;
                acc.mentions_root_qualifier |= fact.mentions_root_qualifier;
                acc.referenced_keys.extend(fact.referenced_keys);
            }
            // FACT_KIND_DIRECTIVE_TABLE is validated at blob decode and consumed by M4-R4.
            _ => {}
        }
        Ok(())
    }

    fn step_stay(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        // Survey adds no stay reasons of its own; S4 (M4-R2) and S5 (M4-R1b) plug in later.
        Ok(Vec::new())
    }

    fn finish_root(
        &mut self,
        ctx: &FoldContext<'_>,
    ) -> Result<Vec<slip_model::migrate::FactRow>, String> {
        self.state.entities = ctx.entities.clone();
        self.state.local_entities = ctx.local_entities.clone();
        self.state.stay_set = ctx.stay_set.clone();
        *self.handle.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.state.clone());
        Ok(Vec::new())
    }
}

/// Computes the byte-range intersection of two sorted uncovered-range lists for
/// the same owned file (`09` §3.3, §9.4).
///
/// Any byte range that one observer parsed (absent from either list) disappears
/// from the intersection.
fn intersect_uncovered_ranges(a: &[UncoveredRange], b: &[UncoveredRange]) -> Vec<UncoveredRange> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut out: BTreeMap<(u64, u64, UncoveredCause), UncoveredRange> = BTreeMap::new();
    for ra in a {
        for rb in b {
            let lo = ra.lo.max(rb.lo);
            let hi = ra.hi.min(rb.hi);
            if lo >= hi {
                continue;
            }
            let cause = if ra.cause == rb.cause { ra.cause } else { ra.cause.min(rb.cause) };
            let context_unit = if ra.context_unit == rb.context_unit {
                ra.context_unit
            } else {
                ra.context_unit.or(rb.context_unit)
            };
            // Intersect token lists (when the range shrank to a sub-span, tokens in both).
            let b_set: BTreeSet<&[u8]> = rb.tokens.iter().map(Vec::as_slice).collect();
            let tokens: Vec<Vec<u8>> =
                ra.tokens.iter().filter(|t| b_set.contains(t.as_slice())).cloned().collect();
            out.entry((lo, hi, cause))
                .and_modify(|cur| {
                    let mut merged: BTreeSet<Vec<u8>> = cur.tokens.iter().cloned().collect();
                    merged.extend(tokens.iter().cloned());
                    cur.tokens = merged.into_iter().collect();
                })
                .or_insert(UncoveredRange { lo, hi, cause, context_unit, tokens });
        }
    }
    out.into_values().collect()
}

// ---------------------------------------------------------------------------
// Census aggregation (WP-166 format, computed from round-0 shards)

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CensusCauseRow {
    pub cause: String,
    pub keys: u64,
    pub observers: u64,
    pub sample_observers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CensusCauseTextRow {
    pub name: String,
    pub keys: u64,
    pub observers: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SurveyCensus {
    pub observers: u64,
    pub ok: u64,
    pub unparsed: u64,
    pub unparsed_by_status: BTreeMap<String, u64>,
    pub not_ok: u64,
    pub not_ok_by_status: BTreeMap<String, u64>,
    pub indeterminate_keys: u64,
    pub indeterminate_observers: u64,
    pub causes: Vec<CensusCauseRow>,
    pub cause_texts: Vec<CensusCauseTextRow>,
    /// Total WP-192 `m4.s0.fact_bytes` across observers.
    pub total_survey_fact_bytes: u64,
    /// Maximum `m4.s0.fact_bytes` for any single observer.
    pub max_observer_fact_bytes: u64,
    /// Maximum `m4.s0.directive_table_passes` across observers.
    pub max_directive_table_passes: u64,
    /// Per canonical file path: number of `Ok` observers whose `shard.inputs` read that file.
    pub observer_file_counts: BTreeMap<Vec<u8>, u64>,
    /// WP-255: the owned directives under `--from` by Kiln's witness answer,
    /// summed over observers (`m4.survey.udir_witness.*`, by the name after that
    /// prefix): `exact`, `unknown`, and `gap.<reason>` per reason of Kiln's gaps.
    pub udir_witness: BTreeMap<String, u64>,
}

impl SurveyCensus {
    pub fn is_clean(&self) -> bool {
        self.observers > 0
            && self.not_ok == 0
            && self.indeterminate_keys == 0
            && self.indeterminate_observers == 0
            && self.causes.is_empty()
    }

    pub fn summary_line(&self) -> String {
        if self.observers == 0 {
            return "census: clean (0 observers)".to_owned();
        }
        if self.is_clean() {
            if self.unparsed > 0 {
                format!(
                    "census: clean ({} observers; {} unparsed (not counted))",
                    self.observers, self.unparsed
                )
            } else {
                format!("census: clean ({} observers)", self.observers)
            }
        } else {
            let mut line = format!(
                "census: {} indeterminate keys in {} of {} observers, {} causes; {} not ok",
                self.indeterminate_keys,
                self.indeterminate_observers,
                self.observers,
                self.causes.len(),
                self.not_ok
            );
            if self.unparsed > 0 {
                let _ = write!(line, "; {} unparsed (not counted)", self.unparsed);
            }
            line
        }
    }

    /// Renders a WP-166-compatible `census.json` (`format: "slip.census.v1"`) Value.
    pub fn to_census_json(&self, plan_id: &Digest, tool_slip: &str, tool_kiln: &str) -> Value {
        let causes = self
            .causes
            .iter()
            .map(|c| {
                Value::Object(vec![
                    ("cause".to_owned(), Value::Str(c.cause.clone())),
                    ("keys".to_owned(), ju64(c.keys)),
                    ("observers".to_owned(), ju64(c.observers)),
                    (
                        "sample_observers".to_owned(),
                        Value::Array(c.sample_observers.iter().cloned().map(Value::Str).collect()),
                    ),
                ])
            })
            .collect();
        let cause_texts = self
            .cause_texts
            .iter()
            .map(|c| {
                Value::Object(vec![
                    ("name".to_owned(), Value::Str(c.name.clone())),
                    ("keys".to_owned(), ju64(c.keys)),
                    ("observers".to_owned(), ju64(c.observers)),
                ])
            })
            .collect();
        let map_obj = |m: &BTreeMap<String, u64>| {
            Value::Object(m.iter().map(|(k, &v)| (k.clone(), ju64(v))).collect())
        };
        Value::Object(vec![
            ("format".to_owned(), Value::Str(CENSUS_JSON_FORMAT.to_owned())),
            ("plan".to_owned(), Value::Str(plan_id.to_string())),
            ("tool_slip".to_owned(), Value::Str(tool_slip.to_owned())),
            ("tool_kiln".to_owned(), Value::Str(tool_kiln.to_owned())),
            ("clean".to_owned(), Value::Bool(self.is_clean())),
            ("observers".to_owned(), ju64(self.observers)),
            ("ok".to_owned(), ju64(self.ok)),
            ("unparsed".to_owned(), ju64(self.unparsed)),
            ("unparsed_by_status".to_owned(), map_obj(&self.unparsed_by_status)),
            ("not_ok".to_owned(), ju64(self.not_ok)),
            ("not_ok_by_status".to_owned(), map_obj(&self.not_ok_by_status)),
            ("indeterminate_keys".to_owned(), ju64(self.indeterminate_keys)),
            ("indeterminate_observers".to_owned(), ju64(self.indeterminate_observers)),
            ("causes".to_owned(), Value::Array(causes)),
            ("cause_texts".to_owned(), Value::Array(cause_texts)),
            ("udir_witness".to_owned(), map_obj(&self.udir_witness)),
        ])
    }

    /// Renders this census record as a deterministic JSON string (`slip.census.v1`).
    pub fn render_json(
        &self,
        plan_id: &Digest,
        tool_slip: &str,
        tool_kiln: &str,
    ) -> Result<String, String> {
        let mut s = json::write_pretty(&self.to_census_json(plan_id, tool_slip, tool_kiln))
            .map_err(|e| e.to_string())?;
        if !s.ends_with('\n') {
            s.push('\n');
        }
        Ok(s)
    }
}

/// Tallies WP-166 census counters and `m4.s0.*` counters from one `Ok` shard.
fn tally_ok_shard_counters(
    shard: &Shard,
    obs_path: &str,
    census: &mut SurveyCensus,
    cause_acc: &mut BTreeMap<String, (u64, u64, BTreeSet<String>)>,
    text_acc: &mut BTreeMap<String, (u64, u64)>,
) {
    if let Some(inputs) = &shard.inputs {
        let mut seen: BTreeSet<&[u8]> = BTreeSet::new();
        for inp in inputs {
            if seen.insert(inp.path.as_slice()) {
                *census.observer_file_counts.entry(inp.path.clone()).or_default() += 1;
            }
        }
    }

    let mut total_counter = 0u64;
    let mut top_causes: BTreeMap<String, u64> = BTreeMap::new();
    let mut sub_causes: BTreeMap<String, u64> = BTreeMap::new();
    let mut any_indet = false;

    for c in &shard.counters {
        if c.name == "m4.s0.fact_bytes" {
            census.total_survey_fact_bytes = census.total_survey_fact_bytes.saturating_add(c.value);
            census.max_observer_fact_bytes = census.max_observer_fact_bytes.max(c.value);
            continue;
        }
        if c.name == "m4.s0.directive_table_passes" {
            census.max_directive_table_passes = census.max_directive_table_passes.max(c.value);
            continue;
        }
        if c.value == 0 {
            continue;
        }
        if let Some(name) = c.name.strip_prefix("m4.survey.udir_witness.") {
            *census.udir_witness.entry(name.to_owned()).or_default() += c.value;
            continue;
        }
        if c.name == "digest.indeterminate" {
            total_counter = total_counter.max(c.value);
            any_indet = true;
        } else if let Some(cause) = c.name.strip_prefix("digest.indeterminate.") {
            any_indet = true;
            let entry = cause_acc.entry(cause.to_owned()).or_default();
            entry.0 += c.value;
            entry.1 += 1;
            entry.2.insert(obs_path.to_owned());
            if let Some((parent, _)) = cause.split_once('.') {
                *sub_causes.entry(parent.to_owned()).or_default() += c.value;
            } else {
                *top_causes.entry(cause.to_owned()).or_default() += c.value;
            }
        } else if let Some(detail) = c.name.strip_prefix("digest.cause.") {
            let entry = text_acc.entry(detail.to_owned()).or_default();
            entry.0 += c.value;
            entry.1 += 1;
        }
    }
    let mut obs_keys: u64 = top_causes.values().sum();
    for (parent, sub_sum) in &sub_causes {
        if !top_causes.contains_key(parent) {
            obs_keys += *sub_sum;
        }
    }
    obs_keys = obs_keys.max(total_counter);
    if any_indet || obs_keys > 0 {
        census.indeterminate_keys += obs_keys;
        census.indeterminate_observers += 1;
    }
}

/// Streams round-0 shards once to collect WP-166 census counts and `m4.s0.*`
/// counters (`m4.s0.fact_bytes`, `m4.s0.directive_table_passes`).
pub fn collect_census(
    shards: &dyn Shards,
    relative_to: Option<&[u8]>,
) -> Result<SurveyCensus, String> {
    let mut census = SurveyCensus { observers: shards.len() as u64, ..SurveyCensus::default() };
    let mut cause_acc: BTreeMap<String, (u64, u64, BTreeSet<String>)> = BTreeMap::new();
    let mut text_acc: BTreeMap<String, (u64, u64)> = BTreeMap::new();

    for i in 0..shards.len() {
        let obs_path = shards.observer_file(i).map_or_else(
            || shards.observer(i).to_string(),
            |p| rel_path(p.as_bytes(), relative_to),
        );
        let Some(bytes) = shards.open(i)? else {
            census.not_ok += 1;
            *census.not_ok_by_status.entry("incomplete".to_owned()).or_default() += 1;
            continue;
        };
        let shard = Shard::from_bytes(&bytes).map_err(|e| format!("bad shard: {e}"))?;
        match shard.outcome.status {
            Status::Ok => {
                if shard.digests.is_none() {
                    census.not_ok += 1;
                    *census.not_ok_by_status.entry("no_digests".to_owned()).or_default() += 1;
                    continue;
                }
                census.ok += 1;
                tally_ok_shard_counters(
                    &shard,
                    &obs_path,
                    &mut census,
                    &mut cause_acc,
                    &mut text_acc,
                );
            }
            Status::Diagnosed => {
                census.unparsed += 1;
                *census.unparsed_by_status.entry("diagnosed".to_owned()).or_default() += 1;
            }
            Status::Rejected => {
                census.unparsed += 1;
                *census.unparsed_by_status.entry("rejected".to_owned()).or_default() += 1;
            }
            Status::Failed => {
                census.not_ok += 1;
                *census.not_ok_by_status.entry("failed".to_owned()).or_default() += 1;
            }
        }
    }

    let mut causes: Vec<CensusCauseRow> = cause_acc
        .into_iter()
        .map(|(cause, (keys, observers, paths))| CensusCauseRow {
            cause,
            keys,
            observers,
            sample_observers: paths.into_iter().take(CENSUS_SAMPLE_OBSERVERS).collect(),
        })
        .collect();
    causes.sort_by(|a, b| b.keys.cmp(&a.keys).then_with(|| a.cause.cmp(&b.cause)));

    let mut cause_texts: Vec<CensusCauseTextRow> = text_acc
        .into_iter()
        .map(|(name, (keys, observers))| CensusCauseTextRow { name, keys, observers })
        .collect();
    cause_texts.sort_by(|a, b| b.keys.cmp(&a.keys).then_with(|| a.name.cmp(&b.name)));

    census.causes = causes;
    census.cause_texts = cause_texts;
    Ok(census)
}

// ---------------------------------------------------------------------------
// SurveyReport (all 12 sections of 09 §11.1)

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosureEntityGroup {
    pub entity: String,
    pub key: Digest,
    /// `(relative_file, line, col)` sorted.
    pub sites: Vec<(String, u64, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosureSection {
    pub readonly_users: Vec<ClosureEntityGroup>,
    pub owned_only_via_readonly: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaySetSection {
    pub s1_count: u64,
    pub s1g_count: u64,
    pub s2_count: u64,
    pub s3_count: u64,
    /// `None` => `pending M4-R2`.
    pub s4_list: Option<Vec<String>>,
    /// `None` => `pending WP-196`.
    pub s5_list: Option<Vec<String>>,
    pub s6_count: u64,
    pub s7_count: u64,
    pub s8_count: u64,
    pub physical_friend_count: u64,
    pub s1g_list: Vec<String>,
    pub s2_list: Vec<String>,
    pub s7_list: Vec<String>,
    pub physical_friend_list: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredNeverDefinedSection {
    pub s2_functions_and_vars: Vec<String>,
    pub unimplemented_classes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroVoteStatus {
    Agree,
    Diverge,
    Unexpanded,
}

impl MacroVoteStatus {
    pub const fn name(self) -> &'static str {
        match self {
            MacroVoteStatus::Agree => "agree",
            MacroVoteStatus::Diverge => "diverge",
            MacroVoteStatus::Unexpanded => "unexpanded",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedMacroAuditRow {
    pub file: String,
    pub name: String,
    pub expansions: u64,
    pub vote: MacroVoteStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrossingMacroAuditRow {
    pub file: String,
    pub name: String,
    pub expansions: u64,
    pub movers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadOnlyMacroAuditRow {
    pub file: String,
    pub name: String,
    pub expansions: u64,
    pub owned_entities: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroAuditSection {
    pub owned: Vec<OwnedMacroAuditRow>,
    pub crossing: Vec<CrossingMacroAuditRow>,
    pub readonly_naming_owned: Vec<ReadOnlyMacroAuditRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GeneratedKind {
    Fragment,
    Requalify,
    OpensRoot,
}

impl GeneratedKind {
    pub const fn name(self) -> &'static str {
        match self {
            GeneratedKind::Fragment => "fragment",
            GeneratedKind::Requalify => "requalify",
            GeneratedKind::OpensRoot => "opens_root",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedFileRow {
    pub file: String,
    pub kind: GeneratedKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UncoveredDirSummary {
    pub dir: String,
    pub bytes: u64,
    pub ranges: u64,
    pub skipped_group: u64,
    pub unsubstituted_arg: u64,
    pub unexpanded_macro: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UncoveredRangeRow {
    pub file: String,
    pub lo: u64,
    pub hi: u64,
    pub cause: UncoveredCause,
    pub affected_identifiers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UncoveredSection {
    pub by_dir: Vec<UncoveredDirSummary>,
    pub ranges: Vec<UncoveredRangeRow>,
    pub unread_owned_files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringsRttiRow {
    pub file: String,
    pub line: u64,
    pub col: u64,
    pub kind: StringsRttiKind,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorBridgeRow {
    pub enum_name: String,
    pub operators: Vec<String>,
    /// `true` when the enumeration did not move solely because `StayReason::S4Adl` held it
    /// (WP-234 Ruling #3: a pre-image bridge would let it move); `false` when it moves.
    pub held_by_adl: bool,
}

/// An operator use whose associated set is unknown (`assoc_unknown`) and whose callee
/// stays: the section cannot tell whether a moving enumeration needs a bridge for it,
/// so it lists the use to be checked by hand (re-check c of WP-192, SF-c2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OperatorUnknownRow {
    /// The operator's spelling (`operator<`).
    pub operator: String,
    /// The file of the use, relative to the report's root.
    pub file: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorBridgesSection {
    pub enums: Vec<OperatorBridgeRow>,
    pub suggested_bridge_lines: Vec<String>,
    /// Operator uses with a staying callee and an unknown set, one per (operator, file),
    /// ascending.
    pub unknown: Vec<OperatorUnknownRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EstimateDirRow {
    pub dir: String,
    pub movers: u64,
    pub stayers: u64,
    pub edits_expected: u64,
    pub refusals_expected: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EstimateSection {
    pub by_dir: Vec<EstimateDirRow>,
    pub total_movers: u64,
    pub total_stayers: u64,
    pub total_edits_expected: u64,
    pub total_refusals_expected: u64,
}

/// Complete 12-section survey report (`09` §11.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurveyReport {
    pub rule: MigrateRule,
    pub basis: Digest,
    pub observers: u64,
    pub closure: ClosureSection,
    pub stay_set: StaySetSection,
    pub declared_never_defined: DeclaredNeverDefinedSection,
    /// Section 4 (`collisions`): `None` => `pending M4-R1b`.
    pub collisions_pending: &'static str,
    pub macro_audit: MacroAuditSection,
    pub generated: Vec<GeneratedFileRow>,
    /// Units held by `StayReason::S1gGenerated` in `--rebuilt` root openings
    /// until derived edits exist (OWN-G3).
    pub generated_held: Vec<String>,
    /// Files covered by none of `--owned`, `--readonly` or `--rebuilt` that
    /// declared an entity under `--from` (OWN-G2; populated under
    /// `--unlisted-readonly`).
    pub unlisted_root_files: Vec<String>,
    pub uncovered: UncoveredSection,
    pub strings_rtti: Vec<StringsRttiRow>,
    pub operator_bridges: OperatorBridgesSection,
    /// Section 10 (`ADL watch list`): `pending WP-196`.
    pub adl_watch_list_pending: &'static str,
    pub census: SurveyCensus,
    pub estimate: EstimateSection,
    /// Per-entry policy bindings in policy order (`FoldOutput::bindings`).
    pub policy_bindings: Vec<PolicyBinding>,
    /// Fold diagnostic notes (multi-unit name bindings, SF-I2 notes, etc.; `FoldOutput::notes`).
    pub notes: Vec<String>,
}

/// Builds the complete 12-section [`SurveyReport`] from the folded `basis.0`,
/// the [`SurveySnapshot`] captured during `fold()`, the round-0 [`SurveyCensus`],
/// and any owned files on disk that no observer read.
#[allow(
    clippy::too_many_lines,
    reason = "computes all 12 sections of 09 §11.1 cleanly from folded facts"
)]
pub fn build_report(
    fold_out: &FoldOutput,
    snap: &SurveySnapshot,
    census: SurveyCensus,
    unread_owned_files: &[Vec<u8>],
    relative_to: Option<&[u8]>,
) -> SurveyReport {
    let rule = &fold_out.basis.rule;
    let from_path = MigrateRule::format_path(&rule.from);
    let to_path = MigrateRule::format_path(&rule.to);

    let name_of = |key: &Digest| -> String {
        if let Some(info) = snap.entities.get(key) {
            return info.name.clone();
        }
        if let Some(re) = snap.root_entities.get(key) {
            return re.name.clone();
        }
        key.to_string()
    };

    let is_stayer = |key: &Digest| -> bool { snap.stay_set.contains_key(key) };
    let is_mover = |key: &Digest| -> bool {
        !snap.stay_set.contains_key(key) && snap.entities.get(key).is_some_and(|e| e.ever_owned)
    };
    let is_held_only_by_adl = |key: &Digest| -> bool {
        snap.entities.get(key).is_some_and(|e| e.ever_owned)
            && snap
                .stay_set
                .get(key)
                .is_some_and(|reasons| reasons.len() == 1 && reasons.contains(&StayReason::S4Adl))
    };

    // --- Section 1: closure ---
    let mut closure_by_ent: BTreeMap<(String, Digest), ClosureSiteSet> = BTreeMap::new();
    let mut closure_refusal_count_by_dir: BTreeMap<String, u64> = BTreeMap::new();
    for (file, refs) in &snap.readonly_refs {
        let rel = rel_path(file, relative_to);
        for r in refs {
            if is_mover(&r.key) {
                let ent_name =
                    snap.entities.get(&r.key).map_or_else(|| r.name.clone(), |e| e.name.clone());
                closure_by_ent.entry((ent_name, r.key)).or_default().insert((
                    rel.clone(),
                    r.line,
                    r.col,
                ));
            }
        }
    }
    let readonly_users: Vec<ClosureEntityGroup> = closure_by_ent
        .into_iter()
        .map(|((entity, key), sites)| {
            for (file, _, _) in &sites {
                *closure_refusal_count_by_dir.entry(dir_of(file)).or_default() += 1;
            }
            ClosureEntityGroup { entity, key, sites: sites.into_iter().collect() }
        })
        .collect();

    let covered_by_clean_observer = |file: &[u8]| -> bool {
        let n_uncov = snap.uncovered_observer_count.get(file).copied().unwrap_or(0);
        census.observer_file_counts.get(file).is_some_and(|&n_read| n_read > n_uncov)
    };

    let owned_only_via_readonly: Vec<String> = snap
        .uncovered
        .iter()
        .filter(|(file, u)| u.entered_only_via_readonly && !covered_by_clean_observer(file))
        .map(|(file, _)| rel_path(file, relative_to))
        .collect();

    let closure = ClosureSection { readonly_users, owned_only_via_readonly };

    // --- Section 2: stay set ---
    let mut s1_count = 0u64;
    let mut gen_count = 0u64;
    let mut s2_count = 0u64;
    let mut s3_count = 0u64;
    let mut s6_count = 0u64;
    let mut s7_count = 0u64;
    let mut s8_count = 0u64;
    let mut physical_friend_count = 0u64;
    let mut gen_list: BTreeSet<String> = BTreeSet::new();
    let mut s2_list: BTreeSet<String> = BTreeSet::new();
    let mut s4_set: BTreeSet<String> = BTreeSet::new();
    let mut s5_set: BTreeSet<String> = BTreeSet::new();
    let mut s7_list: BTreeSet<String> = BTreeSet::new();
    let mut physical_friend_list = BTreeSet::new();

    for (key, reasons) in &snap.stay_set {
        let nm = name_of(key);
        for &r in reasons {
            match r {
                StayReason::S1Dependency => s1_count += 1,
                StayReason::S1gGenerated => {
                    gen_count += 1;
                    gen_list.insert(nm.clone());
                }
                StayReason::S2DeclaredOnly => {
                    s2_count += 1;
                    s2_list.insert(nm.clone());
                }
                StayReason::S3Policy => s3_count += 1,
                StayReason::S4Adl => {
                    s4_set.insert(nm.clone());
                }
                StayReason::S5Collision => {
                    s5_set.insert(nm.clone());
                }
                StayReason::S6Pin => s6_count += 1,
                StayReason::S7Primary => {
                    s7_count += 1;
                    s7_list.insert(nm.clone());
                }
                StayReason::S8Frozen => s8_count += 1,
                StayReason::PhysicalFriend => {
                    physical_friend_count += 1;
                    physical_friend_list.insert(nm.clone());
                }
            }
        }
    }
    let gen_list: Vec<String> = gen_list.into_iter().collect();
    let generated_held = gen_list.clone();
    let unlisted_root_files: Vec<String> =
        fold_out.unlisted_root_files.iter().map(|p| rel_path(p, relative_to)).collect();
    let stay_set = StaySetSection {
        s1_count,
        s1g_count: gen_count,
        s2_count,
        s3_count,
        s4_list: (!s4_set.is_empty()).then(|| s4_set.into_iter().collect()),
        s5_list: (!s5_set.is_empty()).then(|| s5_set.into_iter().collect()),
        s6_count,
        s7_count,
        s8_count,
        physical_friend_count,
        s1g_list: gen_list,
        s2_list: s2_list.into_iter().collect(),
        s7_list: s7_list.into_iter().collect(),
        physical_friend_list: physical_friend_list.into_iter().collect(),
    };

    // --- Section 3: declared, never defined ---
    let mut s2_fns_vars: BTreeSet<String> = BTreeSet::new();
    for (key, reasons) in &snap.stay_set {
        if reasons.contains(&StayReason::S2DeclaredOnly) {
            s2_fns_vars.insert(name_of(key));
        }
    }
    let mut unimpl_classes: BTreeSet<String> = BTreeSet::new();
    for re in snap.root_entities.values() {
        if matches!(re.kind, KeyKind::Class | KeyKind::ClassTemplate)
            && !re.ever_defined
            && snap.entities.get(&re.key).is_none_or(|e| e.ever_owned && !e.ever_dependency)
        {
            unimpl_classes.insert(re.name.clone());
        }
    }
    let declared_never_defined = DeclaredNeverDefinedSection {
        s2_functions_and_vars: s2_fns_vars.into_iter().collect(),
        unimplemented_classes: unimpl_classes.into_iter().collect(),
    };

    // --- Section 5: macro audit ---
    let mut owned_macros = Vec::new();
    let mut crossing_macros = Vec::new();
    let mut readonly_macros = Vec::new();
    let mut edited_macro_names: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut crossing_refusals_by_dir: BTreeMap<String, u64> = BTreeMap::new();

    for m in snap.macros.values() {
        let rel = rel_path(&m.file, relative_to);
        let name = String::from_utf8_lossy(&m.name).into_owned();
        if m.is_readonly {
            let mut owned_ents: BTreeSet<String> = BTreeSet::new();
            for obs in &m.expansions {
                for r in &obs.referents {
                    if snap.entities.get(r).is_some_and(|e| e.ever_owned) {
                        owned_ents.insert(name_of(r));
                    }
                }
            }
            if !owned_ents.is_empty() {
                readonly_macros.push(ReadOnlyMacroAuditRow {
                    file: rel,
                    name,
                    expansions: m.total_expansions,
                    owned_entities: owned_ents.into_iter().collect(),
                });
            }
        } else if m.is_crossing {
            let mut movers: BTreeSet<String> = BTreeSet::new();
            for obs in &m.expansions {
                for r in &obs.referents {
                    if is_mover(r) {
                        movers.insert(name_of(r));
                    }
                }
            }
            if !movers.is_empty() {
                *crossing_refusals_by_dir.entry(dir_of(&rel)).or_default() += movers.len() as u64;
            }
            crossing_macros.push(CrossingMacroAuditRow {
                file: rel,
                name,
                expansions: m.total_expansions,
                movers: movers.into_iter().collect(),
            });
        } else {
            edited_macro_names.insert(m.name.clone());
            let vote = if m.total_expansions == 0 {
                MacroVoteStatus::Unexpanded
            } else {
                // Classify each expansion's move/stay outcome to see if expansions vote alike.
                let mut outcomes: BTreeSet<(Vec<bool>, Option<bool>, bool)> = BTreeSet::new();
                for obs in &m.expansions {
                    let ref_moves: Vec<bool> = obs.referents.iter().map(is_mover).collect();
                    let ctx_moves = obs.context_unit.as_ref().map(is_mover);
                    outcomes.insert((ref_moves, ctx_moves, obs.qualified));
                }
                if outcomes.len() <= 1 { MacroVoteStatus::Agree } else { MacroVoteStatus::Diverge }
            };
            owned_macros.push(OwnedMacroAuditRow {
                file: rel,
                name,
                expansions: m.total_expansions,
                vote,
            });
        }
    }
    owned_macros.sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.name.cmp(&b.name)));
    crossing_macros.sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.name.cmp(&b.name)));
    readonly_macros.sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.name.cmp(&b.name)));
    let macro_audit = MacroAuditSection {
        owned: owned_macros,
        crossing: crossing_macros,
        readonly_naming_owned: readonly_macros,
    };

    // --- Section 6: generated ---
    let mut generated = Vec::new();
    for (file, g) in &snap.generated {
        let kind = if g.opens_root {
            GeneratedKind::OpensRoot
        } else {
            let refs_stayer = g.referenced_keys.iter().any(is_stayer);
            let refs_mover = g.referenced_keys.iter().any(is_mover);
            if g.mentions_root_qualifier || refs_stayer || (!g.included_in_root && refs_mover) {
                GeneratedKind::Requalify
            } else {
                GeneratedKind::Fragment
            }
        };
        generated.push(GeneratedFileRow { file: rel_path(file, relative_to), kind });
    }
    generated.sort_by(|a, b| a.file.cmp(&b.file));

    // --- Section 7: uncovered ---
    // Affected raw-token identifiers (`09` §9.4):
    // - the identifier the rule renames (the last component of `--from`: the root
    //   under a root rule, `legacy` of `outer::legacy` under a nested one, WP-394),
    // - identifiers of root entities (stayers in moved code, movers in staying code, or either when context unknown),
    // - names of owned macros whose definitions the run edits.
    let mut mover_idents: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut stayer_idents: BTreeSet<Vec<u8>> = BTreeSet::new();
    for re in snap.root_entities.values() {
        if is_stayer(&re.unit) || is_stayer(&re.key) {
            stayer_idents.insert(re.ident.clone());
        } else if is_mover(&re.unit) || is_mover(&re.key) {
            mover_idents.insert(re.ident.clone());
        }
    }
    let from_leaf = rule.from.last().map_or(&[][..], Vec::as_slice);

    let mut by_dir_acc: BTreeMap<String, UncoveredDirSummary> = BTreeMap::new();
    let mut uncovered_ranges: Vec<UncoveredRangeRow> = Vec::new();

    for (file, acc) in &snap.uncovered {
        if covered_by_clean_observer(file) {
            continue;
        }
        let rel = rel_path(file, relative_to);
        let dir = dir_of(&rel);
        for r in &acc.ranges {
            let bytes = r.hi.saturating_sub(r.lo);
            let d = by_dir_acc.entry(dir.clone()).or_insert_with(|| UncoveredDirSummary {
                dir: dir.clone(),
                bytes: 0,
                ranges: 0,
                skipped_group: 0,
                unsubstituted_arg: 0,
                unexpanded_macro: 0,
            });
            d.bytes = d.bytes.saturating_add(bytes);
            d.ranges += 1;
            match r.cause {
                UncoveredCause::SkippedGroup => d.skipped_group += 1,
                UncoveredCause::UnsubstitutedArg => d.unsubstituted_arg += 1,
                UncoveredCause::UnexpandedMacro => d.unexpanded_macro += 1,
            }

            let in_moved_code = r.context_unit.as_ref().is_some_and(is_mover);
            let in_staying_code = r.context_unit.as_ref().is_some_and(is_stayer);
            let mut affected: BTreeSet<String> = BTreeSet::new();
            for tok in &r.tokens {
                let is_hit = tok == from_leaf
                    || edited_macro_names.contains(tok)
                    || (in_moved_code && stayer_idents.contains(tok))
                    || (in_staying_code && mover_idents.contains(tok))
                    || (!in_moved_code
                        && !in_staying_code
                        && (stayer_idents.contains(tok) || mover_idents.contains(tok)));
                if is_hit {
                    affected.insert(String::from_utf8_lossy(tok).into_owned());
                }
            }
            uncovered_ranges.push(UncoveredRangeRow {
                file: rel.clone(),
                lo: r.lo,
                hi: r.hi,
                cause: r.cause,
                affected_identifiers: affected.into_iter().collect(),
            });
        }
    }
    uncovered_ranges.sort_by(|a, b| {
        a.file.cmp(&b.file).then_with(|| a.lo.cmp(&b.lo)).then_with(|| a.hi.cmp(&b.hi))
    });
    let mut unread: Vec<String> =
        unread_owned_files.iter().map(|f| rel_path(f, relative_to)).collect();
    unread.sort();
    unread.dedup();

    let uncovered = UncoveredSection {
        by_dir: by_dir_acc.into_values().collect(),
        ranges: uncovered_ranges,
        unread_owned_files: unread,
    };

    // --- Section 8: strings, RTTI, symbols ---
    let mut strings_rtti = Vec::new();
    for (file, set) in &snap.strings_rtti {
        let rel = rel_path(file, relative_to);
        for e in set {
            strings_rtti.push(StringsRttiRow {
                file: rel.clone(),
                line: e.line,
                col: e.col,
                kind: e.kind,
                text: e.text.clone(),
            });
        }
    }
    strings_rtti.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.col.cmp(&b.col))
            .then_with(|| a.kind.cmp(&b.kind))
    });

    // --- Section 9: operator bridges ---
    let mut bridge_by_enum: BTreeMap<String, (bool, BTreeSet<String>)> = BTreeMap::new();
    let mut all_bridge_ops: BTreeSet<String> = BTreeSet::new();
    let mut bridge_refusals_by_dir: BTreeMap<String, u64> = BTreeMap::new();
    let mut bridge_unknown: BTreeSet<OperatorUnknownRow> = BTreeSet::new();

    for (file, u) in &snap.adl_uses {
        if !u.is_operator {
            continue;
        }
        // Callee must stay (specifically a dependency/S1 operator or staying non-member operator).
        let callee_stays =
            is_stayer(&u.callee) || snap.entities.get(&u.callee).is_some_and(|e| e.ever_dependency);
        if !callee_stays {
            continue;
        }
        // An unknown set may hold a moving enumeration: listed, never dropped (SF-c2).
        if u.assoc_unknown {
            bridge_unknown.insert(OperatorUnknownRow {
                operator: u.op_spelling.clone(),
                file: rel_path(file, relative_to),
            });
            continue;
        }
        for assoc_key in &u.assoc_entities {
            // Owned enumeration under `--from` that either moves or stayed solely due to
            // `StayReason::S4Adl` (WP-234 Ruling #3: a bridge would let an S4Adl-only enum move,
            // whereas an enum with S4Adl plus another stay reason is excluded).
            let is_enum =
                snap.entities.get(assoc_key).is_some_and(|e| e.kind == KeyKind::Enumeration)
                    || snap
                        .root_entities
                        .get(assoc_key)
                        .is_some_and(|e| e.kind == KeyKind::Enumeration);
            let held_by_adl = if is_mover(assoc_key) {
                Some(false)
            } else if is_held_only_by_adl(assoc_key) {
                Some(true)
            } else {
                None
            };
            if let (true, Some(held)) = (is_enum, held_by_adl) {
                let enum_name = name_of(assoc_key);
                let entry =
                    bridge_by_enum.entry(enum_name).or_insert_with(|| (held, BTreeSet::new()));
                entry.0 = held;
                entry.1.insert(u.op_spelling.clone());
                all_bridge_ops.insert(u.op_spelling.clone());
                if !held {
                    let rel = rel_path(file, relative_to);
                    *bridge_refusals_by_dir.entry(dir_of(&rel)).or_default() += 1;
                }
            }
        }
    }

    let bridge_enums: Vec<OperatorBridgeRow> = bridge_by_enum
        .into_iter()
        .map(|(enum_name, (held_by_adl, ops))| OperatorBridgeRow {
            enum_name,
            operators: ops.into_iter().collect(),
            held_by_adl,
        })
        .collect();
    let suggested_bridge_lines = if all_bridge_ops.is_empty() {
        Vec::new()
    } else {
        let mut lines = Vec::with_capacity(all_bridge_ops.len() + 2);
        lines.push(format!("namespace {to_path} {{"));
        for op in &all_bridge_ops {
            lines.push(format!("using {from_path}::{op};"));
        }
        lines.push("}".to_owned());
        lines
    };
    let operator_bridges = OperatorBridgesSection {
        enums: bridge_enums,
        suggested_bridge_lines,
        unknown: bridge_unknown.into_iter().collect(),
    };

    // --- Section 12: estimate ---
    let mut est_dirs: BTreeMap<String, EstimateDirRow> = BTreeMap::new();

    // Attribute movers and stayers to the primary directory of their first declaring file.
    for re in snap.root_entities.values() {
        if re.key != re.unit {
            continue;
        }
        let dir = re
            .files
            .iter()
            .next()
            .map_or_else(|| ".".to_owned(), |f| dir_of(&rel_path(f, relative_to)));
        let row = touch_dir(&mut est_dirs, &dir);
        if is_stayer(&re.unit) {
            row.stayers += 1;
        } else if is_mover(&re.unit) {
            row.movers += 1;
        }
    }
    // Count expected edits and block refusals from `FileBasisPart`.
    for (file, fp) in &fold_out.file_parts {
        let dir = dir_of(&rel_path(file, relative_to));
        let row = touch_dir(&mut est_dirs, &dir);
        for b in &fp.blocks {
            match b.disposition {
                BlockDisposition::AllMovers => row.edits_expected += 1,
                BlockDisposition::Mixed => {
                    row.edits_expected += 1 + (b.runs.len() as u64) * 2;
                }
                BlockDisposition::AllStayers => {}
            }
            row.refusals_expected += b.refusals.len() as u64;
        }
    }
    for (file, &n) in &snap.directives_per_file {
        let dir = dir_of(&rel_path(file, relative_to));
        touch_dir(&mut est_dirs, &dir).edits_expected += n;
    }
    for (file, &n) in &snap.aliases_per_file {
        let dir = dir_of(&rel_path(file, relative_to));
        touch_dir(&mut est_dirs, &dir).edits_expected += n;
    }
    for (dir, &n) in &closure_refusal_count_by_dir {
        touch_dir(&mut est_dirs, dir).refusals_expected += n;
    }
    for (dir, &n) in &crossing_refusals_by_dir {
        touch_dir(&mut est_dirs, dir).refusals_expected += n;
    }
    for (dir, &n) in &bridge_refusals_by_dir {
        touch_dir(&mut est_dirs, dir).refusals_expected += n;
    }

    let mut total_movers = 0u64;
    let mut total_stayers = 0u64;
    let mut total_edits_expected = 0u64;
    let mut total_refusals_expected = 0u64;
    let by_dir: Vec<EstimateDirRow> = est_dirs
        .into_values()
        .inspect(|r| {
            total_movers += r.movers;
            total_stayers += r.stayers;
            total_edits_expected += r.edits_expected;
            total_refusals_expected += r.refusals_expected;
        })
        .collect();
    let estimate = EstimateSection {
        by_dir,
        total_movers,
        total_stayers,
        total_edits_expected,
        total_refusals_expected,
    };

    SurveyReport {
        rule: rule.clone(),
        basis: fold_out.root_digest,
        observers: fold_out.basis.observers.len() as u64,
        closure,
        stay_set,
        declared_never_defined,
        collisions_pending: "pending M4-R1b",
        macro_audit,
        generated,
        generated_held,
        unlisted_root_files,
        uncovered,
        strings_rtti,
        operator_bridges,
        adl_watch_list_pending: "pending WP-196",
        census,
        estimate,
        policy_bindings: fold_out.bindings.clone(),
        notes: survey_notes(fold_out, relative_to),
    }
}

/// How many tied using-directives the survey's note names (`spec/migrate.md` §10).
const TIES_NAMED: usize = 5;

/// The report's notes: the fold's notes, then one line for the using-directives with
/// copies on both sides, if any (`spec/migrate.md` §2.2): how many, how many copies a tie
/// holds, and the first [`TIES_NAMED`] by unit. Round 0 ties them when it refuses no
/// block (`FoldOutput::directive_ties`); when it does, its sides are provisional and the
/// note says so (`FoldOutput::provisional_ties`).
fn survey_notes(fold_out: &FoldOutput, relative_to: Option<&[u8]>) -> Vec<String> {
    let mut notes = fold_out.notes.clone();
    let at = |(file, offset): &(Vec<u8>, u64)| format!("{}@{offset}", rel_path(file, relative_to));
    for (all, head) in [
        (&fold_out.directive_ties, "directive_tie"),
        (&fold_out.provisional_ties, "directive_tie provisional"),
    ] {
        if all.is_empty() {
            continue;
        }
        let held: usize = all.iter().map(|t| t.held.len()).sum();
        let named: Vec<String> = all
            .iter()
            .take(TIES_NAMED)
            .map(|t: &DirectiveTie| {
                let first = t.held.first().map(at).unwrap_or_default();
                format!("unit {} stays at {} and would move at {first}", t.id, at(&t.staying))
            })
            .collect();
        let mut line = format!(
            "{head}: {} using-directive(s) with copies on both sides, {held} moving cop(ies) \
             held{}: {}",
            all.len(),
            if head == "directive_tie" { "" } else { " if the refused round's sides last" },
            named.join("; ")
        );
        let more = all.len() - named.len();
        if more > 0 {
            let _ = write!(line, "; and {more} more");
        }
        notes.push(line);
    }
    notes
}

impl SurveyReport {
    /// Renders the deterministic human-readable text report (`09` §11.1).
    #[allow(clippy::too_many_lines, reason = "renders all 12 fixed sections in order")]
    pub fn render_text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "basis {}", self.basis);
        let _ = writeln!(s, "observers {}", self.observers);

        // 1. closure
        let _ = writeln!(s, "## 1. closure");
        if self.closure.readonly_users.is_empty() {
            let _ = writeln!(s, "readonly users of movers: none");
        } else {
            let files: BTreeSet<&str> = self
                .closure
                .readonly_users
                .iter()
                .flat_map(|g| g.sites.iter().map(|(f, _, _)| f.as_str()))
                .collect();
            let _ = writeln!(
                s,
                "readonly users of movers: {} entities in {} files",
                self.closure.readonly_users.len(),
                files.len()
            );
            for g in &self.closure.readonly_users {
                let sites: Vec<String> =
                    g.sites.iter().map(|(f, l, c)| format!("{f}:{l}:{c}")).collect();
                let _ = writeln!(s, "  entity {}: {}", g.entity, sites.join(", "));
            }
        }
        if self.closure.owned_only_via_readonly.is_empty() {
            let _ = writeln!(s, "owned files entered only through readonly: none");
        } else {
            let _ = writeln!(
                s,
                "owned files entered only through readonly: {}",
                self.closure.owned_only_via_readonly.len()
            );
            for f in &self.closure.owned_only_via_readonly {
                let _ = writeln!(s, "  {f}");
            }
        }

        // 2. stay set
        let _ = writeln!(s, "## 2. stay set");
        let _ = writeln!(s, "S1 dependency: {}", self.stay_set.s1_count);
        let _ = writeln!(s, "S1g generated: {}", self.stay_set.s1g_count);
        let _ = writeln!(s, "S2 declared_only: {}", self.stay_set.s2_count);
        let _ = writeln!(s, "S3 policy: {}", self.stay_set.s3_count);
        match &self.stay_set.s4_list {
            None => {
                let _ = writeln!(s, "S4 adl: pending M4-R2");
            }
            Some(list) => {
                let _ = writeln!(s, "S4 adl: {}", list.len());
            }
        }
        match &self.stay_set.s5_list {
            None => {
                let _ = writeln!(s, "S5 collision: pending WP-196");
            }
            Some(list) => {
                let _ = writeln!(s, "S5 collision: {}", list.len());
            }
        }
        let _ = writeln!(s, "S6 pin: {}", self.stay_set.s6_count);
        let _ = writeln!(s, "S7 primary: {}", self.stay_set.s7_count);
        let _ = writeln!(s, "list S2:");
        if self.stay_set.s2_list.is_empty() {
            let _ = writeln!(s, "  (none)");
        } else {
            for e in &self.stay_set.s2_list {
                let _ = writeln!(s, "  {e}");
            }
        }
        match &self.stay_set.s4_list {
            None => {
                let _ = writeln!(s, "list S4: pending M4-R2");
            }
            Some(list) => {
                let _ = writeln!(s, "list S4:");
                for e in list {
                    let _ = writeln!(s, "  {e}");
                }
            }
        }
        match &self.stay_set.s5_list {
            None => {
                let _ = writeln!(s, "list S5: pending WP-196");
            }
            Some(list) => {
                let _ = writeln!(s, "list S5:");
                for e in list {
                    let _ = writeln!(s, "  {e}");
                }
            }
        }
        let _ = writeln!(s, "list S7:");
        if self.stay_set.s7_list.is_empty() {
            let _ = writeln!(s, "  (none)");
        } else {
            for e in &self.stay_set.s7_list {
                let _ = writeln!(s, "  {e}");
            }
        }
        if self.stay_set.physical_friend_count > 0 {
            let _ = writeln!(s, "PhysicalFriend: {}", self.stay_set.physical_friend_count);
            for name in &self.stay_set.physical_friend_list {
                let _ = writeln!(s, "  {name}");
            }
        }
        if self.stay_set.s8_count > 0 {
            let _ = writeln!(s, "S8Frozen: {}", self.stay_set.s8_count);
        }
        if !self.policy_bindings.is_empty() {
            let _ = writeln!(s, "policy bindings:");
            for b in &self.policy_bindings {
                let form = policy_target_form_name(b.form);
                let labels = unit_ref::short_labels(&b.units);
                let ids: Vec<String> = b
                    .units
                    .iter()
                    .map(|u| {
                        format!("@{}", labels.get(u).map_or_else(|| u.to_string(), String::clone))
                    })
                    .collect();
                let _ = writeln!(s, "  {} ({form}): {}", b.entry, ids.join(", "));
            }
        }
        if !self.notes.is_empty() {
            let _ = writeln!(s, "notes:");
            for note in &self.notes {
                let _ = writeln!(s, "  {note}");
            }
        }

        // 3. declared, never defined
        let _ = writeln!(s, "## 3. declared, never defined");
        let _ = writeln!(
            s,
            "functions and variables (S2): {}",
            self.declared_never_defined.s2_functions_and_vars.len()
        );
        for e in &self.declared_never_defined.s2_functions_and_vars {
            let _ = writeln!(s, "  {e}");
        }
        let _ = writeln!(
            s,
            "classes (information): {}",
            self.declared_never_defined.unimplemented_classes.len()
        );
        for c in &self.declared_never_defined.unimplemented_classes {
            let _ = writeln!(s, "  {c}");
        }

        // 4. collisions
        let _ = writeln!(s, "## 4. collisions");
        let _ = writeln!(s, "{}", self.collisions_pending);

        // 5. macro audit
        let _ = writeln!(s, "## 5. macro audit");
        let _ = writeln!(s, "owned macros: {}", self.macro_audit.owned.len());
        for m in &self.macro_audit.owned {
            let _ = writeln!(
                s,
                "  {}: {} (expansions {}, estimated_vote {})",
                m.file,
                m.name,
                m.expansions,
                m.vote.name()
            );
        }
        let _ = writeln!(s, "crossing macros: {}", self.macro_audit.crossing.len());
        for m in &self.macro_audit.crossing {
            let movers = if m.movers.is_empty() { "none".to_owned() } else { m.movers.join(", ") };
            let _ = writeln!(
                s,
                "  {}: {} (expansions {}, movers {})",
                m.file, m.name, m.expansions, movers
            );
        }
        let _ = writeln!(
            s,
            "readonly macros naming owned entities: {}",
            self.macro_audit.readonly_naming_owned.len()
        );
        for m in &self.macro_audit.readonly_naming_owned {
            let _ = writeln!(
                s,
                "  {}: {} (expansions {}, entities {})",
                m.file,
                m.name,
                m.expansions,
                m.owned_entities.join(", ")
            );
        }

        // 6. generated
        let _ = writeln!(s, "## 6. generated");
        if self.generated.is_empty() {
            let _ = writeln!(s, "rebuilt files: none");
        } else {
            let _ = writeln!(s, "rebuilt files: {}", self.generated.len());
            for g in &self.generated {
                let _ = writeln!(s, "  {}: {}", g.file, g.kind.name());
            }
        }
        if !self.generated_held.is_empty() {
            let _ = writeln!(s, "held until derived edits (S1g): {}", self.generated_held.len());
            for u in &self.generated_held {
                let _ = writeln!(s, "  {u}");
            }
        }
        if !self.unlisted_root_files.is_empty() {
            let _ = writeln!(
                s,
                "unlisted files declaring under {}: {}",
                MigrateRule::format_path(&self.rule.from),
                self.unlisted_root_files.len()
            );
            for f in &self.unlisted_root_files {
                let _ = writeln!(s, "  {f}");
            }
        }

        // 7. uncovered
        let _ = writeln!(s, "## 7. uncovered");
        if self.uncovered.ranges.is_empty() {
            let _ = writeln!(s, "uncovered ranges: none");
        } else {
            let _ = writeln!(s, "directories: {}", self.uncovered.by_dir.len());
            for d in &self.uncovered.by_dir {
                let _ = writeln!(
                    s,
                    "  dir {}: {} bytes ({} ranges; skipped_group={}, unsubstituted_arg={}, unexpanded_macro={})",
                    d.dir,
                    d.bytes,
                    d.ranges,
                    d.skipped_group,
                    d.unsubstituted_arg,
                    d.unexpanded_macro
                );
            }
            for r in &self.uncovered.ranges {
                let aff = if r.affected_identifiers.is_empty() {
                    "none".to_owned()
                } else {
                    r.affected_identifiers.join(", ")
                };
                let _ = writeln!(
                    s,
                    "  {}:{}..{} {} affected={}",
                    r.file,
                    r.lo,
                    r.hi,
                    r.cause.name(),
                    aff
                );
            }
        }
        let _ = writeln!(s, "files no observer reads: {}", self.uncovered.unread_owned_files.len());
        for f in &self.uncovered.unread_owned_files {
            let _ = writeln!(s, "  {f}");
        }

        // 8. strings, RTTI, symbols
        let _ = writeln!(s, "## 8. strings, RTTI, symbols");
        if self.strings_rtti.is_empty() {
            let _ = writeln!(s, "hits: none");
        } else {
            let _ = writeln!(s, "hits: {}", self.strings_rtti.len());
            for h in &self.strings_rtti {
                let _ =
                    writeln!(s, "  {}:{}:{} {} {}", h.file, h.line, h.col, h.kind.name(), h.text);
            }
        }

        // 9. operator bridges
        let _ = writeln!(s, "## 9. operator bridges");
        if self.operator_bridges.enums.is_empty() {
            let _ = writeln!(s, "bridges: none");
        } else {
            let _ = writeln!(s, "bridges: {} enums", self.operator_bridges.enums.len());
            for b in &self.operator_bridges.enums {
                if b.held_by_adl {
                    let _ = writeln!(
                        s,
                        "  enum {} (held by ADL): {}",
                        b.enum_name,
                        b.operators.join(", ")
                    );
                } else {
                    let _ = writeln!(s, "  enum {}: {}", b.enum_name, b.operators.join(", "));
                }
            }
            let _ = writeln!(s, "suggested bridge:");
            for line in &self.operator_bridges.suggested_bridge_lines {
                let _ = writeln!(s, "  {line}");
            }
        }
        if !self.operator_bridges.unknown.is_empty() {
            let _ = writeln!(s, "unknown: {} uses", self.operator_bridges.unknown.len());
            for u in &self.operator_bridges.unknown {
                let _ = writeln!(s, "  {}, {}: set unknown, check by hand", u.operator, u.file);
            }
        }

        // 10. ADL watch list
        let _ = writeln!(s, "## 10. ADL watch list");
        let _ = writeln!(s, "{}", self.adl_watch_list_pending);

        // 11. census
        let _ = writeln!(s, "## 11. census");
        for c in &self.census.causes {
            let _ =
                writeln!(s, "  cause {}: {} keys in {} observers", c.cause, c.keys, c.observers);
        }
        for t in &self.census.cause_texts {
            let _ =
                writeln!(s, "  detail {}: {} keys in {} observers", t.name, t.keys, t.observers);
        }
        let _ = writeln!(s, "{}", self.census.summary_line());
        let _ = writeln!(
            s,
            "m4.s0.fact_bytes: total={} max={}",
            self.census.total_survey_fact_bytes, self.census.max_observer_fact_bytes
        );
        let _ = writeln!(
            s,
            "m4.s0.directive_table_passes: max={}",
            self.census.max_directive_table_passes
        );

        // 12. estimate
        let _ = writeln!(s, "## 12. estimate");
        for d in &self.estimate.by_dir {
            let _ = writeln!(
                s,
                "  dir {}: movers={} stayers={} edits_expected={} refusals_expected={}",
                d.dir, d.movers, d.stayers, d.edits_expected, d.refusals_expected
            );
        }
        let _ = writeln!(
            s,
            "total: movers={} stayers={} edits_expected={} refusals_expected={}",
            self.estimate.total_movers,
            self.estimate.total_stayers,
            self.estimate.total_edits_expected,
            self.estimate.total_refusals_expected
        );

        s
    }

    /// Renders the JSON document (`--format json`, `format: "slip.survey.v1"`).
    #[allow(clippy::too_many_lines, reason = "serialises all 12 fixed sections to JSON")]
    pub fn to_json_value(&self) -> Value {
        let str_arr = |v: &[String]| Value::Array(v.iter().cloned().map(Value::Str).collect());

        let closure_val = Value::Object(vec![
            (
                "readonly_users".to_owned(),
                Value::Array(
                    self.closure
                        .readonly_users
                        .iter()
                        .map(|g| {
                            Value::Object(vec![
                                ("entity".to_owned(), Value::Str(g.entity.clone())),
                                ("key".to_owned(), Value::Str(g.key.to_string())),
                                (
                                    "sites".to_owned(),
                                    Value::Array(
                                        g.sites
                                            .iter()
                                            .map(|(f, l, c)| {
                                                Value::Object(vec![
                                                    ("file".to_owned(), Value::Str(f.clone())),
                                                    ("line".to_owned(), ju64(*l)),
                                                    ("col".to_owned(), ju64(*c)),
                                                ])
                                            })
                                            .collect(),
                                    ),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("owned_only_via_readonly".to_owned(), str_arr(&self.closure.owned_only_via_readonly)),
        ]);

        let mut stay_fields = vec![
            ("s1_dependency".to_owned(), ju64(self.stay_set.s1_count)),
            ("s1g_generated".to_owned(), ju64(self.stay_set.s1g_count)),
            ("s2_declared_only".to_owned(), ju64(self.stay_set.s2_count)),
            ("s3_policy".to_owned(), ju64(self.stay_set.s3_count)),
            (
                "s4_adl".to_owned(),
                match &self.stay_set.s4_list {
                    None => Value::Str("pending M4-R2".to_owned()),
                    Some(l) => ju64(l.len() as u64),
                },
            ),
            (
                "s5_collision".to_owned(),
                match &self.stay_set.s5_list {
                    None => Value::Str("pending WP-196".to_owned()),
                    Some(l) => ju64(l.len() as u64),
                },
            ),
            ("s6_pin".to_owned(), ju64(self.stay_set.s6_count)),
            ("s7_primary".to_owned(), ju64(self.stay_set.s7_count)),
            ("s1g_list".to_owned(), str_arr(&self.stay_set.s1g_list)),
            ("s2_list".to_owned(), str_arr(&self.stay_set.s2_list)),
            (
                "s4_list".to_owned(),
                match &self.stay_set.s4_list {
                    None => Value::Str("pending M4-R2".to_owned()),
                    Some(l) => str_arr(l),
                },
            ),
            (
                "s5_list".to_owned(),
                match &self.stay_set.s5_list {
                    None => Value::Str("pending WP-196".to_owned()),
                    Some(l) => str_arr(l),
                },
            ),
            ("s7_list".to_owned(), str_arr(&self.stay_set.s7_list)),
        ];
        if self.stay_set.physical_friend_count > 0 {
            stay_fields.extend([
                ("physical_friend".to_owned(), ju64(self.stay_set.physical_friend_count)),
                ("physical_friend_list".to_owned(), str_arr(&self.stay_set.physical_friend_list)),
            ]);
        }
        if self.stay_set.s8_count > 0 {
            stay_fields.push(("s8_frozen".to_owned(), ju64(self.stay_set.s8_count)));
        }
        let stay_val = Value::Object(stay_fields);

        let dnd_val = Value::Object(vec![
            (
                "s2_functions_and_vars".to_owned(),
                str_arr(&self.declared_never_defined.s2_functions_and_vars),
            ),
            ("classes".to_owned(), str_arr(&self.declared_never_defined.unimplemented_classes)),
        ]);

        let collisions_val = Value::Object(vec![
            ("status".to_owned(), Value::Str("pending".to_owned())),
            ("package".to_owned(), Value::Str("M4-R1b".to_owned())),
        ]);

        let macro_val = Value::Object(vec![
            (
                "owned".to_owned(),
                Value::Array(
                    self.macro_audit
                        .owned
                        .iter()
                        .map(|m| {
                            Value::Object(vec![
                                ("file".to_owned(), Value::Str(m.file.clone())),
                                ("name".to_owned(), Value::Str(m.name.clone())),
                                ("expansions".to_owned(), ju64(m.expansions)),
                                ("estimated_vote".to_owned(), Value::Str(m.vote.name().to_owned())),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "crossing".to_owned(),
                Value::Array(
                    self.macro_audit
                        .crossing
                        .iter()
                        .map(|m| {
                            Value::Object(vec![
                                ("file".to_owned(), Value::Str(m.file.clone())),
                                ("name".to_owned(), Value::Str(m.name.clone())),
                                ("expansions".to_owned(), ju64(m.expansions)),
                                ("movers".to_owned(), str_arr(&m.movers)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "readonly_naming_owned".to_owned(),
                Value::Array(
                    self.macro_audit
                        .readonly_naming_owned
                        .iter()
                        .map(|m| {
                            Value::Object(vec![
                                ("file".to_owned(), Value::Str(m.file.clone())),
                                ("name".to_owned(), Value::Str(m.name.clone())),
                                ("expansions".to_owned(), ju64(m.expansions)),
                                ("owned_entities".to_owned(), str_arr(&m.owned_entities)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]);

        let gen_val = Value::Array(
            self.generated
                .iter()
                .map(|g| {
                    Value::Object(vec![
                        ("file".to_owned(), Value::Str(g.file.clone())),
                        ("kind".to_owned(), Value::Str(g.kind.name().to_owned())),
                    ])
                })
                .collect(),
        );

        let uncovered_val = Value::Object(vec![
            (
                "by_dir".to_owned(),
                Value::Array(
                    self.uncovered
                        .by_dir
                        .iter()
                        .map(|d| {
                            Value::Object(vec![
                                ("dir".to_owned(), Value::Str(d.dir.clone())),
                                ("bytes".to_owned(), ju64(d.bytes)),
                                ("ranges".to_owned(), ju64(d.ranges)),
                                ("skipped_group".to_owned(), ju64(d.skipped_group)),
                                ("unsubstituted_arg".to_owned(), ju64(d.unsubstituted_arg)),
                                ("unexpanded_macro".to_owned(), ju64(d.unexpanded_macro)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "ranges".to_owned(),
                Value::Array(
                    self.uncovered
                        .ranges
                        .iter()
                        .map(|r| {
                            Value::Object(vec![
                                ("file".to_owned(), Value::Str(r.file.clone())),
                                ("lo".to_owned(), ju64(r.lo)),
                                ("hi".to_owned(), ju64(r.hi)),
                                ("cause".to_owned(), Value::Str(r.cause.name().to_owned())),
                                (
                                    "affected_identifiers".to_owned(),
                                    str_arr(&r.affected_identifiers),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("unread_owned_files".to_owned(), str_arr(&self.uncovered.unread_owned_files)),
        ]);

        let strings_val = Value::Array(
            self.strings_rtti
                .iter()
                .map(|h| {
                    Value::Object(vec![
                        ("file".to_owned(), Value::Str(h.file.clone())),
                        ("line".to_owned(), ju64(h.line)),
                        ("col".to_owned(), ju64(h.col)),
                        ("kind".to_owned(), Value::Str(h.kind.name().to_owned())),
                        ("text".to_owned(), Value::Str(h.text.clone())),
                    ])
                })
                .collect(),
        );

        let bridges_val = Value::Object(vec![
            (
                "enums".to_owned(),
                Value::Array(
                    self.operator_bridges
                        .enums
                        .iter()
                        .map(|b| {
                            Value::Object(vec![
                                ("enum".to_owned(), Value::Str(b.enum_name.clone())),
                                ("operators".to_owned(), str_arr(&b.operators)),
                                ("held_by_adl".to_owned(), Value::Bool(b.held_by_adl)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("suggested_bridge".to_owned(), str_arr(&self.operator_bridges.suggested_bridge_lines)),
            (
                "unknown".to_owned(),
                Value::Array(
                    self.operator_bridges
                        .unknown
                        .iter()
                        .map(|u| {
                            Value::Object(vec![
                                ("operator".to_owned(), Value::Str(u.operator.clone())),
                                ("file".to_owned(), Value::Str(u.file.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]);

        let adl_watch_val = Value::Object(vec![
            ("status".to_owned(), Value::Str("pending".to_owned())),
            ("package".to_owned(), Value::Str("WP-196".to_owned())),
        ]);

        let census_val = Value::Object(vec![
            ("clean".to_owned(), Value::Bool(self.census.is_clean())),
            ("observers".to_owned(), ju64(self.census.observers)),
            ("ok".to_owned(), ju64(self.census.ok)),
            ("unparsed".to_owned(), ju64(self.census.unparsed)),
            ("not_ok".to_owned(), ju64(self.census.not_ok)),
            ("indeterminate_keys".to_owned(), ju64(self.census.indeterminate_keys)),
            ("indeterminate_observers".to_owned(), ju64(self.census.indeterminate_observers)),
            (
                "causes".to_owned(),
                Value::Array(
                    self.census
                        .causes
                        .iter()
                        .map(|c| {
                            Value::Object(vec![
                                ("cause".to_owned(), Value::Str(c.cause.clone())),
                                ("keys".to_owned(), ju64(c.keys)),
                                ("observers".to_owned(), ju64(c.observers)),
                                ("sample_observers".to_owned(), str_arr(&c.sample_observers)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "cause_texts".to_owned(),
                Value::Array(
                    self.census
                        .cause_texts
                        .iter()
                        .map(|t| {
                            Value::Object(vec![
                                ("name".to_owned(), Value::Str(t.name.clone())),
                                ("keys".to_owned(), ju64(t.keys)),
                                ("observers".to_owned(), ju64(t.observers)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("summary".to_owned(), Value::Str(self.census.summary_line())),
            ("m4_s0_fact_bytes_total".to_owned(), ju64(self.census.total_survey_fact_bytes)),
            ("m4_s0_fact_bytes_max".to_owned(), ju64(self.census.max_observer_fact_bytes)),
            (
                "m4_s0_directive_table_passes_max".to_owned(),
                ju64(self.census.max_directive_table_passes),
            ),
        ]);

        let estimate_val = Value::Object(vec![
            (
                "by_dir".to_owned(),
                Value::Array(
                    self.estimate
                        .by_dir
                        .iter()
                        .map(|d| {
                            Value::Object(vec![
                                ("dir".to_owned(), Value::Str(d.dir.clone())),
                                ("movers".to_owned(), ju64(d.movers)),
                                ("stayers".to_owned(), ju64(d.stayers)),
                                ("edits_expected".to_owned(), ju64(d.edits_expected)),
                                ("refusals_expected".to_owned(), ju64(d.refusals_expected)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("total_movers".to_owned(), ju64(self.estimate.total_movers)),
            ("total_stayers".to_owned(), ju64(self.estimate.total_stayers)),
            ("total_edits_expected".to_owned(), ju64(self.estimate.total_edits_expected)),
            ("total_refusals_expected".to_owned(), ju64(self.estimate.total_refusals_expected)),
        ]);

        let bindings_val = Value::Array(
            self.policy_bindings
                .iter()
                .map(|b| {
                    Value::Object(vec![
                        ("entry".to_owned(), Value::Str(b.entry.to_string())),
                        ("kind".to_owned(), Value::Str(b.entry.kind.directive().to_owned())),
                        ("target".to_owned(), Value::Str(b.entry.target.clone())),
                        ("form".to_owned(), Value::Str(policy_target_form_name(b.form).to_owned())),
                        (
                            "units".to_owned(),
                            Value::Array(
                                b.units.iter().map(|u| Value::Str(u.to_string())).collect(),
                            ),
                        ),
                    ])
                })
                .collect(),
        );

        Value::Object(vec![
            ("format".to_owned(), Value::Str(SURVEY_JSON_FORMAT.to_owned())),
            ("from".to_owned(), Value::Str(MigrateRule::format_path(&self.rule.from))),
            ("to".to_owned(), Value::Str(MigrateRule::format_path(&self.rule.to))),
            ("basis".to_owned(), Value::Str(self.basis.to_string())),
            ("observers".to_owned(), ju64(self.observers)),
            ("closure".to_owned(), closure_val),
            ("stay_set".to_owned(), stay_val),
            ("declared_never_defined".to_owned(), dnd_val),
            ("collisions".to_owned(), collisions_val),
            ("macro_audit".to_owned(), macro_val),
            ("generated".to_owned(), gen_val),
            ("generated_held".to_owned(), str_arr(&self.generated_held)),
            ("unlisted_root_files".to_owned(), str_arr(&self.unlisted_root_files)),
            ("uncovered".to_owned(), uncovered_val),
            ("strings_rtti_symbols".to_owned(), strings_val),
            ("operator_bridges".to_owned(), bridges_val),
            ("adl_watch_list".to_owned(), adl_watch_val),
            ("census".to_owned(), census_val),
            ("estimate".to_owned(), estimate_val),
            ("policy_bindings".to_owned(), bindings_val),
            ("notes".to_owned(), str_arr(&self.notes)),
        ])
    }

    /// Renders pretty-printed JSON text.
    pub fn render_json(&self) -> Result<String, String> {
        let mut s = json::write_pretty(&self.to_json_value()).map_err(|e| e.to_string())?;
        if !s.ends_with('\n') {
            s.push('\n');
        }
        Ok(s)
    }
}

const fn policy_target_form_name(form: PolicyTargetForm) -> &'static str {
    match form {
        PolicyTargetForm::Key => "key",
        PolicyTargetForm::Wildcard => "wildcard",
        PolicyTargetForm::Name => "name",
        PolicyTargetForm::Label => "label",
    }
}

fn ju64(v: u64) -> Value {
    Value::Int(i128::from(v))
}

fn rel_path(path: &[u8], relative_to: Option<&[u8]>) -> String {
    if let Some(root) = relative_to {
        let trimmed = root.strip_suffix(b"/").unwrap_or(root);
        if let Some(rest) = path.strip_prefix(trimmed).and_then(|r| r.strip_prefix(b"/")) {
            return String::from_utf8_lossy(rest).into_owned();
        }
    }
    String::from_utf8_lossy(path).into_owned()
}

fn dir_of(rel: &str) -> String {
    match rel.rsplit_once('/') {
        Some((parent, _)) if !parent.is_empty() => parent.to_owned(),
        _ => ".".to_owned(),
    }
}
