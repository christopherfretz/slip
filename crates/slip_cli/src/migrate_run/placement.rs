//! Closes Kiln's placement assumptions (A5, A6, A7) over an entire migration plan.
//! Provisional maps discover names, paste products, and arms. They are never
//! reduced to an edit set.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_kiln::Unit;
use slip_kiln::observed_arms::{self, Arm, ArmKind};
use slip_kiln::openings::{
    AssumedPasteProducts, ExternalMacroNeutrality, MacroNameStatus, PlacementAssumptions,
    PlacementOptions,
};
use slip_kiln::placement_checks::{Allowlist, Check, Checks, Policy};
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Observer};

use crate::commands::Failure;

#[derive(Clone, Debug)]
pub(crate) enum Pass {
    Discover,
    Rediscover {
        names: BTreeSet<String>,
        paste_names: BTreeSet<String>,
    },
    Check {
        names: BTreeSet<String>,
        paste_names: BTreeSet<String>,
        arms: BTreeSet<Arm>,
        cut_files: BTreeSet<String>,
    },
    Plan {
        names: BTreeSet<String>,
        paste_names: BTreeSet<String>,
        cuts: Allowlist,
        a7_used: bool,
    },
}

impl Pass {
    pub(crate) fn options(&self) -> PlacementOptions {
        match self {
            Self::Discover => PlacementOptions::with_a5_discover_all()
                .with_a6_observed_configurations(true)
                .with_a7_discover_all(),
            Self::Rediscover { names, paste_names } => {
                PlacementOptions::with_a5_allowlist(names.iter().cloned())
                    .with_a6_observed_configurations(true)
                    .with_a7_allowlist(paste_names.iter().cloned())
            }
            Self::Check { .. } => PlacementOptions::off(),
            Self::Plan { names, paste_names, cuts, a7_used } => {
                let opts = PlacementOptions::with_a5_allowlist(names.iter().cloned())
                    .with_a6_observed_configurations(!cuts.is_empty());
                if *a7_used || !paste_names.is_empty() {
                    opts.with_a7_allowlist(paste_names.iter().cloned())
                } else {
                    opts
                }
            }
        }
    }

    pub(crate) fn policy(&self) -> Option<Policy<'_>> {
        match self {
            Self::Discover | Self::Rediscover { .. } => Some(Policy::Discover),
            Self::Plan { cuts, .. } if !cuts.is_empty() => Some(Policy::Checked(cuts)),
            Self::Check { .. } | Self::Plan { .. } => None,
        }
    }

    pub(crate) fn discovering(&self) -> bool {
        matches!(self, Self::Discover | Self::Rediscover { .. })
    }

    fn write(&self, dir: &Path) -> Result<(), Failure> {
        let mut enc = Encoder::new();
        match self {
            Self::Discover => {
                enc.u8(0);
            }
            Self::Rediscover { names, paste_names } => {
                enc.u8(3);
                encode_names(&mut enc, names);
                encode_names(&mut enc, paste_names);
            }
            Self::Check { names, paste_names, arms, cut_files } => {
                enc.u8(1);
                encode_names(&mut enc, names);
                encode_names(&mut enc, paste_names);
                encode_arms(&mut enc, arms);
                encode_names(&mut enc, cut_files);
            }
            Self::Plan { names, paste_names, cuts, a7_used } => {
                enc.u8(2);
                encode_names(&mut enc, names);
                encode_names(&mut enc, paste_names);
                enc.bool(*a7_used);
                enc.count(cuts.len());
                for (key, arms) in cuts {
                    enc.digest(key);
                    encode_arms(&mut enc, arms);
                }
            }
        }
        let path = dir.join("placement-request");
        fs::write(&path, enc.into_bytes())
            .map_err(|err| Failure::Input(format!("{}: {err}", path.display())))?;
        Ok(())
    }

    pub(crate) fn read(dir: &Path) -> Result<Option<Self>, String> {
        let path = dir.join("placement-request");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(format!("{}: {err}", path.display())),
        };
        let mut dec = Decoder::new(&bytes);
        let pass = match dec.u8().map_err(|err| err.to_string())? {
            0 => Self::Discover,
            1 => Self::Check {
                names: decode_names(&mut dec)?,
                paste_names: decode_names(&mut dec)?,
                arms: decode_arms(&mut dec)?,
                cut_files: decode_names(&mut dec)?,
            },
            2 => {
                let names = decode_names(&mut dec)?;
                let paste_names = decode_names(&mut dec)?;
                let a7_used = decode(dec.bool())?;
                let mut cuts = BTreeMap::new();
                for _ in 0..decode(dec.count())? {
                    let key = decode(dec.digest())?;
                    if cuts.insert(key, decode_arms(&mut dec)?).is_some() {
                        return Err("duplicate placement check".to_owned());
                    }
                }
                Self::Plan { names, paste_names, cuts, a7_used }
            }
            3 => Self::Rediscover {
                names: decode_names(&mut dec)?,
                paste_names: decode_names(&mut dec)?,
            },
            _ => return Err("invalid placement pass".to_owned()),
        };
        dec.finish().map_err(|err| err.to_string())?;
        Ok(Some(pass))
    }

    pub(crate) fn evidence(&self, unit: &Unit<'_>) -> Evidence {
        let input = input_digest(unit.inputs());
        match self {
            Self::Discover | Self::Rediscover { .. } => {
                let discovery = unit.take_placement_discovery();
                Evidence {
                    names: discovery.names,
                    paste_names: discovery.paste_names,
                    a7_used: discovery.a7_used,
                    unknown: discovery.unknown,
                    checks: discovery.checks,
                    input,
                    ..Evidence::default()
                }
            }
            Self::Check { names, paste_names, arms, cut_files } => {
                let mut evidence = Evidence {
                    names: names.clone(),
                    paste_names: paste_names.clone(),
                    input,
                    inactive: observed_arms::inactive(unit, arms),
                    absent_files: observed_arms::absent_files(unit, cut_files),
                    ..Evidence::default()
                };
                let opts = PlacementOptions::off()
                    .with_a6_observed_configurations(true)
                    .with_a7_discover_all();
                check_macro_neutrality(unit, names, &opts, &mut evidence);
                check_paste_absence(unit, paste_names, &mut evidence);
                evidence
            }
            Self::Plan { names, paste_names, a7_used, .. } => {
                let mut evidence = Evidence {
                    names: names.clone(),
                    paste_names: paste_names.clone(),
                    a7_used: *a7_used,
                    input,
                    ..Evidence::default()
                };
                let opts = PlacementOptions::off().with_a6_observed_configurations(true);
                let opts = if *a7_used || !paste_names.is_empty() {
                    opts.with_a7_allowlist(paste_names.iter().cloned())
                } else {
                    opts
                };
                check_macro_neutrality(unit, names, &opts, &mut evidence);
                check_paste_absence(unit, paste_names, &mut evidence);
                evidence
            }
        }
    }
}

fn check_macro_neutrality(
    unit: &Unit<'_>,
    names: &BTreeSet<String>,
    options: &PlacementOptions,
    evidence: &mut Evidence,
) {
    for name in names {
        let answer = unit.external_macro_neutrality_with_options(name, options);
        let refusal = match answer.verdict {
            ExternalMacroNeutrality::HeadNeutral => {
                let uses_a6 =
                    answer.assumptions.contains(PlacementAssumptions::A6_OBSERVED_CONFIGURATIONS);
                if answer.assumptions.contains(PlacementAssumptions::A7_PASTE_PRODUCTS) {
                    evidence.a7_used = true;
                }
                match observed_arms::canonical(unit, &answer.assumed_observed_arms) {
                    Some(arms) if arms.is_empty() && !uses_a6 => {
                        if let AssumedPasteProducts::Known(prods) = answer.assumed_paste_products
                            && !prods.is_empty()
                        {
                            evidence.a7_used = true;
                            evidence.macro_paste_names.insert(name.clone(), prods);
                        }
                        continue;
                    }
                    Some(arms) if !arms.is_empty() && uses_a6 => {
                        evidence.macro_waivers.insert(name.clone(), arms);
                        if let AssumedPasteProducts::Known(prods) = answer.assumed_paste_products
                            && !prods.is_empty()
                        {
                            evidence.a7_used = true;
                            evidence.macro_paste_names.insert(name.clone(), prods);
                        }
                        continue;
                    }
                    _ => "unknown: incomplete macro neutrality waiver".to_owned(),
                }
            }
            ExternalMacroNeutrality::Unknown(reason) => format!("unknown: {reason:?}"),
            ExternalMacroNeutrality::NonNeutral(at) => {
                format!("non-neutral: {}:{}: {:?}", at.file, at.line, at.reason)
            }
        };
        evidence.refused.insert(name.clone(), refusal);
    }
}

fn check_paste_absence(unit: &Unit<'_>, paste_names: &BTreeSet<String>, evidence: &mut Evidence) {
    if paste_names.is_empty() {
        return;
    }
    let refs: Vec<&str> = paste_names.iter().map(String::as_str).collect();
    let answers = unit.macro_name_status_with_a6(&refs);
    for (name, answer) in paste_names.iter().zip(answers) {
        let refusal = match answer.verdict {
            MacroNameStatus::Absent => {
                let uses_a6 =
                    answer.assumptions.contains(PlacementAssumptions::A6_OBSERVED_CONFIGURATIONS);
                match observed_arms::canonical(unit, &answer.assumed_observed_arms) {
                    Some(arms) if arms.is_empty() && !uses_a6 => continue,
                    Some(arms) if !arms.is_empty() && uses_a6 => {
                        evidence.paste_waivers.insert(name.clone(), arms);
                        continue;
                    }
                    _ => "unknown: incomplete paste absence waiver".to_owned(),
                }
            }
            MacroNameStatus::Unknown(reason) => format!("unknown: {reason:?}"),
            MacroNameStatus::Present(at) => {
                format!("present: {}:{}: {:?}", at.file, at.line, at.kind)
            }
        };
        evidence.refused_paste.insert(name.clone(), refusal);
    }
}

fn input_digest(inputs: &[FileRef]) -> [u8; 32] {
    let mut enc = Encoder::new();
    enc.count(inputs.len());
    for file in inputs {
        enc.bytes(&file.path);
        enc.digest(&file.content);
    }
    content_digest(&enc.into_bytes()).0
}

#[derive(Debug, Default)]
pub(crate) struct Evidence {
    names: BTreeSet<String>,
    paste_names: BTreeSet<String>,
    a7_used: bool,
    unknown: u64,
    refused: BTreeMap<String, String>,
    refused_paste: BTreeMap<String, String>,
    checks: Checks,
    inactive: BTreeSet<Arm>,
    absent_files: BTreeSet<String>,
    macro_waivers: BTreeMap<String, BTreeSet<Arm>>,
    macro_paste_names: BTreeMap<String, BTreeSet<String>>,
    paste_waivers: BTreeMap<String, BTreeSet<Arm>>,
    input: [u8; 32],
}

impl Evidence {
    pub(crate) fn publish(&self, dir: &Path, observer: &Digest) -> Result<(), String> {
        let mut enc = Encoder::new();
        encode_names(&mut enc, &self.names);
        encode_names(&mut enc, &self.paste_names);
        enc.bool(self.a7_used);
        enc.uv(self.unknown);
        encode_refusals(&mut enc, &self.refused);
        encode_refusals(&mut enc, &self.refused_paste);
        enc.digest(&Digest(self.input));
        encode_arms(&mut enc, &self.inactive);
        encode_names(&mut enc, &self.absent_files);
        encode_waivers(&mut enc, &self.macro_waivers);
        encode_name_sets(&mut enc, &self.macro_paste_names);
        encode_waivers(&mut enc, &self.paste_waivers);
        enc.count(self.checks.len());
        for (key, check) in &self.checks {
            enc.digest(key);
            encode_names(&mut enc, &check.names);
            encode_names(&mut enc, &check.paste_names);
            encode_arms(&mut enc, &check.arms);
            encode_names(&mut enc, &check.files);
            enc.bool(check.incomplete);
        }
        let path = dir.join(format!("{observer}.placement"));
        let tmp = dir.join(format!(".{observer}.placement.{}.tmp", std::process::id()));
        fs::write(&tmp, enc.into_bytes()).map_err(|err| format!("{}: {err}", tmp.display()))?;
        fs::rename(&tmp, &path).map_err(|err| format!("{}: {err}", path.display()))
    }

    fn read(dir: &Path, observer: &Digest) -> Result<Option<Self>, Failure> {
        let path = dir.join(format!("{observer}.placement"));
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(Failure::Input(format!("{}: {err}", path.display()))),
        };
        let decode_ev = || -> Result<Self, String> {
            let mut dec = Decoder::new(&bytes);
            let names = decode_names(&mut dec)?;
            let paste_names = decode_names(&mut dec)?;
            let a7_used = decode(dec.bool())?;
            let unknown = decode(dec.uv())?;
            let refused = decode_refusals(&mut dec, &names, "invalid refused placement name")?;
            let refused_paste =
                decode_refusals(&mut dec, &paste_names, "invalid refused paste name")?;
            let input = decode(dec.digest())?.0;
            let inactive = decode_arms(&mut dec)?;
            let absent_files = decode_names(&mut dec)?;
            let macro_waivers =
                decode_waivers(&mut dec, &names, &refused, "invalid macro neutrality waiver")?;
            let macro_paste_names = decode_name_sets(&mut dec, &names, &refused)?;
            let paste_waivers = decode_waivers(
                &mut dec,
                &paste_names,
                &refused_paste,
                "invalid paste absence waiver",
            )?;
            let mut checks = Checks::new();
            for _ in 0..decode(dec.count())? {
                let key = decode(dec.digest())?;
                let cn = decode_names(&mut dec)?;
                let cp = decode_names(&mut dec)?;
                let arms = decode_arms(&mut dec)?;
                let files = decode_names(&mut dec)?;
                let incomplete = decode(dec.bool())?;
                if checks
                    .insert(key, Check { names: cn, paste_names: cp, arms, files, incomplete })
                    .is_some()
                {
                    return Err("duplicate placement observation".to_owned());
                }
            }
            decode(dec.finish())?;
            Ok(Self {
                names,
                paste_names,
                a7_used,
                unknown,
                refused,
                refused_paste,
                checks,
                inactive,
                absent_files,
                macro_waivers,
                macro_paste_names,
                paste_waivers,
                input,
            })
        };
        decode_ev().map(Some).map_err(|err| Failure::Input(format!("{}: {err}", path.display())))
    }
}

fn encode_names(enc: &mut Encoder, names: &BTreeSet<String>) {
    enc.count(names.len());
    for name in names {
        enc.str(name);
    }
}

fn decode_names(dec: &mut Decoder<'_>) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    for _ in 0..decode(dec.count())? {
        let name = decode(dec.str())?;
        if name.is_empty() || !names.insert(name.to_owned()) {
            return Err("invalid placement name set".to_owned());
        }
    }
    Ok(names)
}

fn encode_refusals(enc: &mut Encoder, refused: &BTreeMap<String, String>) {
    enc.count(refused.len());
    for (name, reason) in refused {
        enc.str(name);
        enc.str(reason);
    }
}

fn decode_refusals(
    dec: &mut Decoder<'_>,
    known: &BTreeSet<String>,
    err_msg: &str,
) -> Result<BTreeMap<String, String>, String> {
    let mut refused = BTreeMap::new();
    for _ in 0..decode(dec.count())? {
        let name = decode(dec.str())?;
        let reason = decode(dec.str())?;
        if !known.contains(name) || refused.insert(name.to_owned(), reason.to_owned()).is_some() {
            return Err(err_msg.to_owned());
        }
    }
    Ok(refused)
}

fn encode_waivers(enc: &mut Encoder, waivers: &BTreeMap<String, BTreeSet<Arm>>) {
    enc.count(waivers.len());
    for (name, arms) in waivers {
        enc.str(name);
        encode_arms(enc, arms);
    }
}

fn decode_waivers(
    dec: &mut Decoder<'_>,
    known: &BTreeSet<String>,
    refused: &BTreeMap<String, String>,
    err_msg: &str,
) -> Result<BTreeMap<String, BTreeSet<Arm>>, String> {
    let mut waivers = BTreeMap::new();
    for _ in 0..decode(dec.count())? {
        let name = decode(dec.str())?;
        let arms = decode_arms(dec)?;
        if !known.contains(name)
            || refused.contains_key(name)
            || arms.is_empty()
            || waivers.insert(name.to_owned(), arms).is_some()
        {
            return Err(err_msg.to_owned());
        }
    }
    Ok(waivers)
}

fn encode_name_sets(enc: &mut Encoder, map: &BTreeMap<String, BTreeSet<String>>) {
    enc.count(map.len());
    for (name, set) in map {
        enc.str(name);
        encode_names(enc, set);
    }
}

fn decode_name_sets(
    dec: &mut Decoder<'_>,
    known: &BTreeSet<String>,
    refused: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut map = BTreeMap::new();
    for _ in 0..decode(dec.count())? {
        let name = decode(dec.str())?;
        let set = decode_names(dec)?;
        if !known.contains(name)
            || refused.contains_key(name)
            || set.is_empty()
            || map.insert(name.to_owned(), set).is_some()
        {
            return Err("invalid macro paste dependency".to_owned());
        }
    }
    Ok(map)
}

fn decode<T, E: std::fmt::Display>(v: Result<T, E>) -> Result<T, String> {
    v.map_err(|err| err.to_string())
}

fn encode_arms(enc: &mut Encoder, arms: &BTreeSet<Arm>) {
    enc.count(arms.len());
    for arm in arms {
        enc.str(&arm.file);
        enc.digest(&arm.content);
        for value in [arm.chain, arm.arm, arm.lo, arm.hi] {
            enc.uv(u64::from(value));
        }
        enc.u8(match arm.kind {
            ArmKind::Explicit => 0,
            ArmKind::ImplicitElse => 1,
            ArmKind::SkippedInclude => 2,
            ArmKind::SkippedDefine => 3,
            ArmKind::SkippedUndef => 4,
        });
        enc.str(&arm.text);
    }
}

fn decode_arms(dec: &mut Decoder<'_>) -> Result<BTreeSet<Arm>, String> {
    let mut arms = BTreeSet::new();
    for _ in 0..decode(dec.count())? {
        let file = decode(dec.str())?.to_owned();
        let content = decode(dec.digest())?;
        let mut next = || decode(u32::try_from(decode(dec.uv())?));
        let (chain, arm, lo, hi) = (next()?, next()?, next()?, next()?);
        let kind = match decode(dec.u8())? {
            0 => ArmKind::Explicit,
            1 => ArmKind::ImplicitElse,
            2 => ArmKind::SkippedInclude,
            3 => ArmKind::SkippedDefine,
            4 => ArmKind::SkippedUndef,
            _ => return Err("invalid placement arm kind".to_owned()),
        };
        let text = decode(dec.str())?.to_owned();
        if file.is_empty()
            || lo > hi
            || !arms.insert(Arm { file, content, chain, arm, lo, hi, kind, text })
        {
            return Err("invalid placement arms".to_owned());
        }
    }
    Ok(arms)
}

fn create(dir: &Path, pass: &Pass) -> Result<(), Failure> {
    fs::create_dir(dir).map_err(|err| Failure::Input(format!("{}: {err}", dir.display())))?;
    pass.write(dir)
}

fn read_evidence(
    dir: &Path,
    observers: &[Observer],
) -> Result<BTreeMap<Digest, Evidence>, Failure> {
    let mut found = BTreeMap::new();
    for observer in observers {
        if let Some(evidence) = Evidence::read(dir, &observer.id)? {
            found.insert(observer.id, evidence);
        }
    }
    Ok(found)
}

/// A second pass can refine evidence only for the same command and bytes.
fn matched_evidence(
    dir: &Path,
    observer: &Observer,
    checked: &BTreeMap<Digest, Evidence>,
) -> Result<Evidence, Failure> {
    Evidence::read(dir, &observer.id)?
        .filter(|proof| checked.get(&observer.id).is_some_and(|old| old.input == proof.input))
        .ok_or_else(|| {
            Failure::Input(format!(
                "migrate run: missing or changed placement evidence for {} during rediscovery",
                observer.id
            ))
        })
}

fn arm_json(arm: &Arm, observer: Option<Digest>) -> Value {
    use super::{json_obj, json_u64};
    let kind = match arm.kind {
        ArmKind::Explicit => "conditional_arm",
        ArmKind::ImplicitElse => "implicit_else",
        ArmKind::SkippedInclude => "skipped_include",
        ArmKind::SkippedDefine => "skipped_define",
        ArmKind::SkippedUndef => "skipped_undef",
    };
    json_obj(vec![
        ("file", Value::Str(arm.file.clone())),
        ("content", Value::Str(arm.content.to_string())),
        ("chain", json_u64(u64::from(arm.chain))),
        ("arm", json_u64(u64::from(arm.arm))),
        ("lo", json_u64(u64::from(arm.lo))),
        ("hi", json_u64(u64::from(arm.hi))),
        ("kind", Value::Str(kind.into())),
        ("condition_text", Value::Str(arm.text.clone())),
        ("observer", observer.map_or(Value::Null, |id| Value::Str(id.to_string()))),
    ])
}

#[derive(Default)]
pub(super) struct Prepared {
    names: BTreeSet<String>,
    paste_names: BTreeSet<String>,
    a7_used: bool,
    macro_waivers: MacroWaivers,
    paste_waivers: MacroWaivers,
    cuts: Allowlist,
    inputs: BTreeMap<Digest, [u8; 32]>,
}

type MacroWaivers = BTreeMap<String, BTreeSet<(Arm, Digest)>>;

fn closed_waivers(
    checked: &BTreeMap<Digest, Evidence>,
    allowed: &BTreeSet<String>,
    select: impl Fn(&Evidence) -> &BTreeMap<String, BTreeSet<Arm>>,
) -> MacroWaivers {
    let mut waivers = MacroWaivers::new();
    for (&observer, evidence) in checked {
        for (name, arms) in select(evidence) {
            if allowed.contains(name) {
                waivers
                    .entry(name.clone())
                    .or_default()
                    .extend(arms.iter().cloned().map(|arm| (arm, observer)));
            }
        }
    }
    waivers
}

impl Prepared {
    pub(super) fn uses_assumptions(&self) -> bool {
        !self.names.is_empty()
            || !self.paste_names.is_empty()
            || !self.cuts.is_empty()
            || self.a7_used
    }

    pub(super) fn write_for_map(&self, sites: &Path) -> Result<(), Failure> {
        create(
            &sites.join("placement-facts"),
            &Pass::Plan {
                names: self.names.clone(),
                paste_names: self.paste_names.clone(),
                cuts: self.cuts.clone(),
                a7_used: self.a7_used,
            },
        )
    }

    pub(super) fn survey_inputs_match(
        &self,
        observer: &Digest,
        inputs: Option<&[FileRef]>,
    ) -> bool {
        !self.uses_assumptions()
            || inputs.is_some_and(|files| self.inputs.get(observer) == Some(&input_digest(files)))
    }
}

#[derive(Debug, Default)]
pub(super) struct Report {
    requested: bool,
    enabled: bool,
    allowed: BTreeSet<String>,
    refused: BTreeMap<String, (Digest, String)>,
    unknown_dependencies: u64,
    allowed_paste: BTreeSet<String>,
    refused_paste: BTreeMap<String, (Digest, String)>,
    paste_waivers: MacroWaivers,
    closed_arms: BTreeSet<Arm>,
    macro_waivers: MacroWaivers,
    refused_arms: BTreeMap<Arm, Digest>,
    closed_cuts: BTreeSet<Digest>,
    refused_cuts: BTreeSet<Digest>,
    incomplete_cuts: u64,
}

#[derive(Default)]
struct DiscoverySummary {
    names: BTreeSet<String>,
    paste_names: BTreeSet<String>,
    arms: BTreeSet<Arm>,
    cut_files: BTreeSet<String>,
    a7_used: bool,
}

impl Report {
    pub(super) fn new(requested: bool, complete_population: bool) -> Self {
        Self { requested, enabled: requested && complete_population, ..Self::default() }
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    fn summarize_discovery(&mut self, discovered: &BTreeMap<Digest, Evidence>) -> DiscoverySummary {
        let mut out = DiscoverySummary::default();
        for proof in discovered.values() {
            out.names.extend(proof.names.iter().cloned());
            out.paste_names.extend(proof.paste_names.iter().cloned());
            out.a7_used |= proof.a7_used;
            self.unknown_dependencies += proof.unknown;
            for decision in proof.checks.values() {
                if !decision.arms.is_empty() {
                    out.arms.extend(decision.arms.iter().cloned());
                    out.cut_files.extend(decision.files.iter().cloned());
                }
                self.incomplete_cuts += u64::from(decision.incomplete);
            }
        }
        out
    }

    /// Discovers proposals and closes them over the same physical inputs.
    pub(super) fn prepare(
        &mut self,
        round: u64,
        sites: &Path,
        observers: &[Observer],
        mut run: impl FnMut(u64, &Path, &[Observer]) -> Result<(), Failure>,
    ) -> Result<Prepared, Failure> {
        if !self.enabled {
            return Ok(Prepared::default());
        }
        let probe_round =
            round.checked_mul(8).filter(|n| *n < 1 << 62).map(|n| n | (1 << 62)).ok_or_else(
                || Failure::Input("migrate run: placement round limit exceeded".into()),
            )?;
        let discover = sites.join("placement-discover");
        create(&discover, &Pass::Discover)?;
        run(probe_round, &discover, observers)?;
        let mut discovered = read_evidence(&discover, observers)?;
        let summary = self.summarize_discovery(&discovered);
        if summary.names.is_empty()
            && summary.paste_names.is_empty()
            && summary.arms.is_empty()
            && !summary.a7_used
            && discovered.values().all(|ev| ev.unknown == 0)
        {
            return Ok(Prepared::default());
        }
        let mut checked = Self::run_initial_checks(
            probe_round,
            sites,
            observers,
            &discovered,
            &summary,
            &mut run,
        )?;
        let mut all_paste = summary.paste_names.clone();
        let mut a7_used = summary.a7_used;
        let extra_paste: BTreeSet<String> = checked
            .values()
            .flat_map(|ev| ev.macro_paste_names.values().flatten())
            .filter(|name| !all_paste.contains(*name))
            .cloned()
            .collect();
        if checked.values().any(|ev| ev.a7_used) {
            a7_used = true;
        }
        if !extra_paste.is_empty() {
            a7_used = true;
            let dir = sites.join("placement-check-paste");
            create(
                &dir,
                &Pass::Check {
                    names: BTreeSet::new(),
                    paste_names: extra_paste.clone(),
                    arms: BTreeSet::new(),
                    cut_files: BTreeSet::new(),
                },
            )?;
            run(probe_round + 2, &dir, observers)?;
            for observer in observers {
                let proof = matched_evidence(&dir, observer, &checked)?;
                if let Some(original) = checked.get_mut(&observer.id) {
                    original.paste_names.extend(proof.paste_names);
                    original.refused_paste.extend(proof.refused_paste);
                    original.paste_waivers.extend(proof.paste_waivers);
                }
            }
            all_paste.extend(extra_paste);
        }
        let paste_names = self.close_paste_names(&checked, observers, &all_paste);
        let names = self.close_names(&checked, observers, &summary.names, &paste_names);
        Self::rediscover_and_recheck(
            probe_round,
            sites,
            observers,
            &names,
            &paste_names,
            &summary.arms,
            &summary.cut_files,
            &mut discovered,
            &mut checked,
            &mut run,
        )?;
        let cuts = self.close_arms(&discovered, &checked, observers, &names, &paste_names);
        if names.is_empty() && paste_names.is_empty() && cuts.is_empty() && !a7_used {
            return Ok(Prepared::default());
        }
        Pass::Plan {
            names: names.clone(),
            paste_names: paste_names.clone(),
            cuts: cuts.clone(),
            a7_used,
        }
        .write(sites)?;
        let macro_waivers = closed_waivers(&checked, &names, |ev| &ev.macro_waivers);
        let paste_waivers = closed_waivers(&checked, &paste_names, |ev| &ev.paste_waivers);
        let inputs = checked.into_iter().map(|(id, proof)| (id, proof.input)).collect();
        Ok(Prepared { names, paste_names, a7_used, macro_waivers, paste_waivers, cuts, inputs })
    }

    fn run_initial_checks(
        probe_round: u64,
        sites: &Path,
        observers: &[Observer],
        discovered: &BTreeMap<Digest, Evidence>,
        summary: &DiscoverySummary,
        run: &mut impl FnMut(u64, &Path, &[Observer]) -> Result<(), Failure>,
    ) -> Result<BTreeMap<Digest, Evidence>, Failure> {
        let check = sites.join("placement-check");
        create(
            &check,
            &Pass::Check {
                names: summary.names.clone(),
                paste_names: summary.paste_names.clone(),
                arms: summary.arms.clone(),
                cut_files: summary.cut_files.clone(),
            },
        )?;
        run(probe_round + 1, &check, observers)?;
        let mut checked = read_evidence(&check, observers)?;
        checked
            .retain(|id, proof| discovered.get(id).is_some_and(|seen| proof.input == seen.input));
        Ok(checked)
    }

    #[allow(clippy::too_many_arguments)]
    fn rediscover_and_recheck(
        probe_round: u64,
        sites: &Path,
        observers: &[Observer],
        names: &BTreeSet<String>,
        paste_names: &BTreeSet<String>,
        known_arms: &BTreeSet<Arm>,
        known_files: &BTreeSet<String>,
        discovered: &mut BTreeMap<Digest, Evidence>,
        checked: &mut BTreeMap<Digest, Evidence>,
        run: &mut impl FnMut(u64, &Path, &[Observer]) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        // DiscoverAll may have used Unknown A5 or refused A5/A7 where the frozen
        // allowlist makes Kiln choose an A6 alternative. Only revisit commands
        // whose original dependencies did not all close.
        let retry: Vec<_> = observers
            .iter()
            .filter(|ob| {
                discovered.get(&ob.id).is_some_and(|ev| {
                    ev.unknown != 0
                        || !ev.names.is_subset(names)
                        || !ev.paste_names.is_subset(paste_names)
                })
            })
            .cloned()
            .collect();
        if retry.is_empty() {
            return Ok(());
        }
        let dir = sites.join("placement-rediscover");
        create(&dir, &Pass::Rediscover { names: names.clone(), paste_names: paste_names.clone() })?;
        run(probe_round + 3, &dir, &retry)?;
        let mut extra_arms = BTreeSet::new();
        let mut extra_files = BTreeSet::new();
        for observer in &retry {
            let proof = matched_evidence(&dir, observer, checked)?;
            for decision in proof.checks.values() {
                if !decision.arms.is_empty() {
                    extra_arms.extend(decision.arms.difference(known_arms).cloned());
                    extra_files.extend(decision.files.difference(known_files).cloned());
                }
            }
            // Replace the provisional answers, including missing cuts.
            // Combining alternatives could certify a cut Kiln now refused.
            discovered.insert(observer.id, proof);
        }
        if !extra_arms.is_empty() || !extra_files.is_empty() {
            let dir = sites.join("placement-recheck");
            create(
                &dir,
                &Pass::Check {
                    names: BTreeSet::new(),
                    paste_names: BTreeSet::new(),
                    arms: extra_arms,
                    cut_files: extra_files,
                },
            )?;
            run(probe_round + 4, &dir, observers)?;
            for observer in observers {
                let proof = matched_evidence(&dir, observer, checked)?;
                if let Some(original) = checked.get_mut(&observer.id) {
                    original.inactive.extend(proof.inactive);
                    original.absent_files.extend(proof.absent_files);
                }
            }
        }
        Ok(())
    }

    pub(super) fn validate_plan(
        &mut self,
        sites: &Path,
        observers: &[Observer],
        prepared: &Prepared,
    ) -> Result<(), Failure> {
        if !prepared.uses_assumptions() {
            return Ok(());
        }
        let checked = read_evidence(sites, observers)?;
        let unchanged = observers.iter().all(|observer| {
            checked
                .get(&observer.id)
                .is_some_and(|proof| prepared.inputs.get(&observer.id) == Some(&proof.input))
        });
        if !unchanged
            || self.close_paste_names(&checked, observers, &prepared.paste_names)
                != prepared.paste_names
            || self.close_names(&checked, observers, &prepared.names, &prepared.paste_names)
                != prepared.names
            || closed_waivers(&checked, &prepared.names, |ev| &ev.macro_waivers)
                != prepared.macro_waivers
            || closed_waivers(&checked, &prepared.paste_names, |ev| &ev.paste_waivers)
                != prepared.paste_waivers
        {
            return Err(Failure::Input(
                "migrate run: placement evidence changed during planning; rerun on stable inputs"
                    .to_owned(),
            ));
        }
        self.allowed.extend(prepared.names.iter().cloned());
        self.allowed_paste.extend(prepared.paste_names.iter().cloned());
        for (name, arms) in &prepared.macro_waivers {
            self.macro_waivers.entry(name.clone()).or_default().extend(arms.iter().cloned());
        }
        for (name, arms) in &prepared.paste_waivers {
            self.paste_waivers.entry(name.clone()).or_default().extend(arms.iter().cloned());
        }
        self.closed_arms.extend(prepared.cuts.values().flatten().cloned());
        self.closed_cuts.extend(prepared.cuts.keys().copied());
        Ok(())
    }

    fn close_arms(
        &mut self,
        discovered: &BTreeMap<Digest, Evidence>,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        allowed_names: &BTreeSet<String>,
        allowed_paste_names: &BTreeSet<String>,
    ) -> Allowlist {
        let mut groups = Allowlist::new();
        let mut cut_files: BTreeMap<Digest, BTreeSet<String>> = BTreeMap::new();
        for proof in discovered.values() {
            for (key, check) in &proof.checks {
                if !check.arms.is_empty() {
                    groups.entry(*key).or_default().extend(check.arms.iter().cloned());
                    cut_files.entry(*key).or_default().extend(check.files.iter().cloned());
                }
            }
        }
        groups.retain(|key, arms| {
            let files = cut_files.get(key);
            let mut closed = true;
            for arm in arms.iter() {
                let blocker = observers.iter().find(|observer| {
                    let id = observer.id;
                    !checked.get(&id).is_some_and(|evidence| {
                        evidence.inactive.contains(arm)
                            || files.is_some_and(|fs| {
                                !fs.is_empty()
                                    && fs.iter().all(|f| evidence.absent_files.contains(f))
                            })
                            || discovered.get(&id).and_then(|p| p.checks.get(key)).is_some_and(
                                |check| {
                                    !check.incomplete
                                        && check.names.is_subset(allowed_names)
                                        && check.paste_names.is_subset(allowed_paste_names)
                                },
                            )
                    })
                });
                if let Some(observer) = blocker {
                    self.refused_arms.entry(arm.clone()).or_insert(observer.id);
                    self.refused_cuts.insert(*key);
                    closed = false;
                }
            }
            closed
        });
        groups
    }

    /// Every requested A7 paste product must be absent across every command.
    fn close_paste_names(
        &mut self,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        paste_names: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        let mut allowed = paste_names.clone();
        for observer in observers {
            let evidence = checked.get(&observer.id).filter(|ev| ev.paste_names == *paste_names);
            for name in paste_names {
                let refusal = match evidence {
                    Some(ev) => ev.refused_paste.get(name).map(String::as_str),
                    None => Some("no complete observer answer"),
                };
                if let Some(reason) = refusal {
                    allowed.remove(name);
                    self.refused_paste
                        .entry(name.clone())
                        .or_insert_with(|| (observer.id, reason.to_owned()));
                }
            }
        }
        allowed
    }

    /// Every requested A5 name needs neutrality evidence from each command,
    /// including unrelated TUs, and every A7 paste product it relies on must
    /// be in `allowed_paste_names`.
    fn close_names(
        &mut self,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        names: &BTreeSet<String>,
        allowed_paste_names: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        let mut allowed = names.clone();
        for observer in observers {
            let evidence = checked.get(&observer.id).filter(|ev| ev.names == *names);
            for name in names {
                let refusal = match evidence {
                    Some(ev) => ev.refused.get(name).cloned().or_else(|| {
                        ev.macro_paste_names.get(name).and_then(|prods| {
                            prods
                                .iter()
                                .find(|p| !allowed_paste_names.contains(*p))
                                .map(|p| format!("refused paste product: {p}"))
                        })
                    }),
                    None => Some("no complete observer answer".to_owned()),
                };
                if let Some(reason) = refusal {
                    allowed.remove(name);
                    self.refused.entry(name.clone()).or_insert_with(|| (observer.id, reason));
                }
            }
        }
        allowed
    }

    pub(super) fn json(&self) -> Value {
        use super::{json_obj, json_u64};
        let waivers_json = |waivers: &MacroWaivers| {
            Value::Array(
                waivers
                    .iter()
                    .map(|(name, arms)| {
                        json_obj(vec![
                            ("name", Value::Str(name.clone())),
                            (
                                "waived_sites",
                                Value::Array(
                                    arms.iter().map(|(arm, id)| arm_json(arm, Some(*id))).collect(),
                                ),
                            ),
                        ])
                    })
                    .collect(),
            )
        };
        let refused_json = |refused: &BTreeMap<String, (Digest, String)>| {
            Value::Array(
                refused
                    .iter()
                    .map(|(name, (observer, reason))| {
                        json_obj(vec![
                            ("name", Value::Str(name.clone())),
                            ("observer", Value::Str(observer.to_string())),
                            ("reason", Value::Str(reason.clone())),
                        ])
                    })
                    .collect(),
            )
        };
        json_obj(vec![
            (
                "a5",
                json_obj(vec![
                    ("requested", Value::Bool(self.requested)),
                    ("enabled", Value::Bool(self.enabled)),
                    (
                        "allowed",
                        Value::Array(self.allowed.iter().cloned().map(Value::Str).collect()),
                    ),
                    ("refused", refused_json(&self.refused)),
                    ("unknown_dependencies", json_u64(self.unknown_dependencies)),
                ]),
            ),
            (
                "a6",
                json_obj(vec![
                    ("requested", Value::Bool(self.requested)),
                    ("enabled", Value::Bool(self.enabled)),
                    ("macro_neutrality", waivers_json(&self.macro_waivers)),
                    (
                        "closed",
                        Value::Array(
                            self.closed_arms.iter().map(|arm| arm_json(arm, None)).collect(),
                        ),
                    ),
                    (
                        "refused",
                        Value::Array(
                            self.refused_arms
                                .iter()
                                .map(|(arm, &id)| arm_json(arm, Some(id)))
                                .collect(),
                        ),
                    ),
                    (
                        "waived_arms",
                        json_u64(
                            self.closed_arms
                                .union(&self.refused_arms.keys().cloned().collect())
                                .count() as u64,
                        ),
                    ),
                    ("closed_cuts", json_u64(self.closed_cuts.len() as u64)),
                    ("refused_cuts", json_u64(self.refused_cuts.len() as u64)),
                    ("incomplete_cuts", json_u64(self.incomplete_cuts)),
                ]),
            ),
            (
                "a7",
                json_obj(vec![
                    ("requested", Value::Bool(self.requested)),
                    ("enabled", Value::Bool(self.enabled)),
                    (
                        "allowed",
                        Value::Array(self.allowed_paste.iter().cloned().map(Value::Str).collect()),
                    ),
                    ("refused", refused_json(&self.refused_paste)),
                    ("paste_waivers", waivers_json(&self.paste_waivers)),
                ]),
            ),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_observer(tag: u8) -> Observer {
        Observer {
            id: Digest([tag; 32]),
            command: slip_model::Command {
                directory: b"/src".to_vec(),
                argv: vec![b"clang++".to_vec()],
                env: Vec::new(),
            },
            language: slip_model::Language::Cxx,
            main: FileRef {
                path: format!("/src/u{tag}.cpp").into_bytes(),
                size: 0,
                content: Digest([tag; 32]),
            },
            cost_hint: 0,
            origins: Vec::new(),
        }
    }

    fn dummy_arm() -> Arm {
        Arm {
            file: "/src/h.h".to_owned(),
            content: Digest([1; 32]),
            chain: 0,
            arm: 0,
            lo: 0,
            hi: 10,
            kind: ArmKind::Explicit,
            text: "#ifdef ARM".to_owned(),
        }
    }

    /// F2 (i): `close_arms` rejects a waived arm if an active reader's own cut
    /// check is `incomplete` or relies on an A5 name outside `allowed_names`.
    #[test]
    fn close_arms_rejects_incomplete_or_unallowed_reader_check() {
        let ob1 = dummy_observer(1);
        let ob2 = dummy_observer(2);
        let observers = [ob1.clone(), ob2.clone()];
        let arm = dummy_arm();
        let cut = Digest([0x42; 32]);
        let allowed_names = BTreeSet::from(["OK_NAME".to_owned()]);
        let allowed_paste = BTreeSet::new();

        // Case 1: ob1 sees the arm inactive and requests it; ob2 reads the arm
        // (not in `inactive`) and certified the cut only under a refused name.
        let mut discovered = BTreeMap::new();
        let mut ev1 = Evidence::default();
        ev1.checks.insert(
            cut,
            Check {
                names: BTreeSet::new(),
                paste_names: BTreeSet::new(),
                arms: BTreeSet::from([arm.clone()]),
                files: BTreeSet::from(["/src/cut.h".to_owned()]),
                incomplete: false,
            },
        );
        discovered.insert(ob1.id, ev1);
        let mut ev2 = Evidence::default();
        ev2.checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["REFUSED_NAME".to_owned()]),
                paste_names: BTreeSet::new(),
                arms: BTreeSet::new(),
                files: BTreeSet::from(["/src/cut.h".to_owned()]),
                incomplete: false,
            },
        );
        discovered.insert(ob2.id, ev2);

        let mut checked = BTreeMap::new();
        let mut chk1 = Evidence::default();
        chk1.inactive.insert(arm.clone());
        checked.insert(ob1.id, chk1);
        checked.insert(ob2.id, Evidence::default());

        let mut report = Report::new(true, true);
        let closed =
            report.close_arms(&discovered, &checked, &observers, &allowed_names, &allowed_paste);
        assert!(closed.is_empty(), "refused A5 name on active reader must block arm: {closed:?}");
        assert_eq!(report.refused_arms.get(&arm), Some(&ob2.id));
        assert!(report.refused_cuts.contains(&cut));

        // Case 2: ob2's own cut check has `incomplete = true` (Unknown deps).
        discovered.get_mut(&ob2.id).unwrap().checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["OK_NAME".to_owned()]),
                paste_names: BTreeSet::new(),
                arms: BTreeSet::new(),
                files: BTreeSet::from(["/src/cut.h".to_owned()]),
                incomplete: true,
            },
        );
        let mut report2 = Report::new(true, true);
        let closed2 =
            report2.close_arms(&discovered, &checked, &observers, &allowed_names, &allowed_paste);
        assert!(
            closed2.is_empty(),
            "incomplete check on active reader must block arm: {closed2:?}"
        );
        assert_eq!(report2.refused_arms.get(&arm), Some(&ob2.id));

        // Case 3: ob2's own cut check relies on an unallowed A7 paste product.
        discovered.get_mut(&ob2.id).unwrap().checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["OK_NAME".to_owned()]),
                paste_names: BTreeSet::from(["REFUSED_PASTE".to_owned()]),
                arms: BTreeSet::new(),
                files: BTreeSet::from(["/src/cut.h".to_owned()]),
                incomplete: false,
            },
        );
        let mut report3 = Report::new(true, true);
        let closed3 =
            report3.close_arms(&discovered, &checked, &observers, &allowed_names, &allowed_paste);
        assert!(
            closed3.is_empty(),
            "refused A7 paste product on active reader must block arm: {closed3:?}"
        );

        // Control: ob2 has a complete check whose names are allowed -> closes.
        discovered.get_mut(&ob2.id).unwrap().checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["OK_NAME".to_owned()]),
                paste_names: BTreeSet::new(),
                arms: BTreeSet::new(),
                files: BTreeSet::from(["/src/cut.h".to_owned()]),
                incomplete: false,
            },
        );
        let mut report4 = Report::new(true, true);
        let closed4 =
            report4.close_arms(&discovered, &checked, &observers, &allowed_names, &allowed_paste);
        assert_eq!(closed4.get(&cut), Some(&BTreeSet::from([arm])));
    }

    /// WP-248: an observer with complete PP evidence proving it never reads the
    /// cut's file(s) does not block that cut's A6 arm, while an observer whose
    /// `absent_files` is empty (incomplete PP or actually reads the file) still blocks.
    #[test]
    fn close_arms_ignores_observer_that_never_reads_cut_file() {
        let ob1 = dummy_observer(1);
        let ob_unrelated = dummy_observer(2);
        let observers = [ob1.clone(), ob_unrelated.clone()];
        let arm = dummy_arm();
        let cut = Digest([0x55; 32]);
        let cut_file = "/src/cut.h".to_owned();

        let mut discovered = BTreeMap::new();
        let mut ev1 = Evidence::default();
        ev1.checks.insert(
            cut,
            Check {
                names: BTreeSet::new(),
                paste_names: BTreeSet::new(),
                arms: BTreeSet::from([arm.clone()]),
                files: BTreeSet::from([cut_file.clone()]),
                incomplete: false,
            },
        );
        discovered.insert(ob1.id, ev1);
        discovered.insert(ob_unrelated.id, Evidence::default());

        let mut checked = BTreeMap::new();
        let mut chk1 = Evidence::default();
        chk1.inactive.insert(arm.clone());
        checked.insert(ob1.id, chk1);
        // Unrelated observer has arm active (not in `inactive`) and no absent_files
        // (e.g. incomplete PP record or reads `/src/cut.h`) -> fails closed.
        checked.insert(ob_unrelated.id, Evidence::default());

        let empty = BTreeSet::new();
        let mut report_fail = Report::new(true, true);
        let closed_fail = report_fail.close_arms(&discovered, &checked, &observers, &empty, &empty);
        assert!(closed_fail.is_empty(), "without absent_files proof, observer must block");

        // Once unrelated observer proves `/src/cut.h` absent in its complete PP record -> closes.
        checked.get_mut(&ob_unrelated.id).unwrap().absent_files.insert(cut_file);
        let mut report_ok = Report::new(true, true);
        let closed_ok = report_ok.close_arms(&discovered, &checked, &observers, &empty, &empty);
        assert_eq!(closed_ok.get(&cut), Some(&BTreeSet::from([arm])));
    }

    /// F2 (iii): `close_names` refuses every requested name with
    /// `"no complete observer answer"` when any observer's Check shard is
    /// missing or does not cover the requested name set.
    #[test]
    fn close_names_refuses_when_observer_check_shard_is_missing() {
        let ob1 = dummy_observer(1);
        let ob2 = dummy_observer(2);
        let observers = [ob1.clone(), ob2.clone()];
        let names = BTreeSet::from(["UINT64_MAX".to_owned()]);
        let empty = BTreeSet::new();

        let mut checked = BTreeMap::new();
        checked.insert(ob1.id, Evidence { names: names.clone(), ..Evidence::default() });
        // ob2 intentionally omitted (missing Check shard).

        let mut report = Report::new(true, true);
        let allowed = report.close_names(&checked, &observers, &names, &empty);
        assert!(allowed.is_empty(), "missing Check shard must refuse name: {allowed:?}");
        assert_eq!(
            report.refused.get("UINT64_MAX"),
            Some(&(ob2.id, "no complete observer answer".to_owned()))
        );

        // Also when ob2's shard exists but checked a different name set -> refused.
        checked.insert(ob2.id, Evidence::default());
        let mut report2 = Report::new(true, true);
        let allowed2 = report2.close_names(&checked, &observers, &names, &empty);
        assert!(allowed2.is_empty(), "incomplete Check shard must refuse name: {allowed2:?}");
        assert_eq!(
            report2.refused.get("UINT64_MAX"),
            Some(&(ob2.id, "no complete observer answer".to_owned()))
        );
    }

    /// A5 macro relying on a refused A7 paste product is itself refused.
    #[test]
    fn close_names_refuses_a5_macro_with_refused_paste_product() {
        let ob1 = dummy_observer(1);
        let observers = [ob1.clone()];
        let names = BTreeSet::from(["GTEST_LOG_".to_owned()]);

        let mut checked = BTreeMap::new();
        let mut ev = Evidence { names: names.clone(), ..Evidence::default() };
        ev.macro_paste_names
            .insert("GTEST_LOG_".to_owned(), BTreeSet::from(["GTEST_FATAL".to_owned()]));
        checked.insert(ob1.id, ev);

        let mut report = Report::new(true, true);
        let allowed = report.close_names(&checked, &observers, &names, &BTreeSet::new());
        assert!(allowed.is_empty());
        assert_eq!(
            report.refused.get("GTEST_LOG_"),
            Some(&(ob1.id, "refused paste product: GTEST_FATAL".to_owned()))
        );

        let mut report_ok = Report::new(true, true);
        let allowed_ok = report_ok.close_names(
            &checked,
            &observers,
            &names,
            &BTreeSet::from(["GTEST_FATAL".to_owned()]),
        );
        assert_eq!(allowed_ok, names);
    }

    /// A cut that binds two physical files (e.g. a split cut's opening and
    /// split point) is released by the cut-file clause only when an observer
    /// proves NEITHER file read. Reading either file vetoes the waived arm.
    #[test]
    fn two_file_cut_is_vetoed_by_a_reader_of_either_file() {
        let editor = dummy_observer(1);
        let partial_reader = dummy_observer(2);
        let observers = [editor.clone(), partial_reader.clone()];
        let arm = Arm {
            file: "/src/cfg.h".to_owned(),
            content: Digest([1; 32]),
            chain: 0,
            arm: 0,
            lo: 0,
            hi: 10,
            kind: ArmKind::Explicit,
            text: "#ifdef ARM".to_owned(),
        };
        let cut = Digest([0x77; 32]);
        let files = BTreeSet::from(["/src/open.h".to_owned(), "/src/body.def".to_owned()]);

        let mut discovered = BTreeMap::new();
        let mut ev = Evidence::default();
        ev.checks.insert(
            cut,
            Check {
                names: BTreeSet::new(),
                paste_names: BTreeSet::new(),
                arms: BTreeSet::from([arm.clone()]),
                files,
                incomplete: false,
            },
        );
        discovered.insert(editor.id, ev);
        discovered.insert(partial_reader.id, Evidence::default());

        let mut checked = BTreeMap::new();
        let mut c1 = Evidence::default();
        c1.inactive.insert(arm.clone());
        checked.insert(editor.id, c1);
        // Second command reads body.def but not open.h, and activates the arm.
        let mut c2 = Evidence::default();
        c2.absent_files.insert("/src/open.h".to_owned());
        checked.insert(partial_reader.id, c2);

        let empty = BTreeSet::new();
        let mut report = Report::new(true, true);
        let closed = report.close_arms(&discovered, &checked, &observers, &empty, &empty);
        assert!(closed.is_empty(), "a reader of one cut file must veto: {closed:?}");

        // Control: neither file is read -> released.
        checked
            .get_mut(&partial_reader.id)
            .unwrap()
            .absent_files
            .insert("/src/body.def".to_owned());
        let mut report = Report::new(true, true);
        let closed = report.close_arms(&discovered, &checked, &observers, &empty, &empty);
        assert_eq!(closed.get(&cut), Some(&BTreeSet::from([arm])));
    }
}
