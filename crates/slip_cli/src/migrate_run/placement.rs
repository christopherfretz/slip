//! Closes Kiln's placement assumptions over an entire migration plan.
//! Provisional maps discover names. They are never reduced to an edit set.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_kiln::Unit;
use slip_kiln::observed_arms::{self, Arm, ArmKind};
use slip_kiln::openings::{ExternalMacroNeutrality, PlacementAssumptions, PlacementOptions};
use slip_kiln::placement_checks::{Allowlist, Check, Checks, Policy};
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Observer};

use crate::commands::Failure;

#[derive(Clone, Debug)]
pub(crate) enum Pass {
    Discover,
    Rediscover(BTreeSet<String>),
    Check(BTreeSet<String>, BTreeSet<Arm>),
    Plan(BTreeSet<String>, Allowlist),
}

impl Pass {
    pub(crate) fn options(&self) -> PlacementOptions {
        match self {
            Self::Discover => {
                PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true)
            }
            Self::Rediscover(names) => PlacementOptions::with_a5_allowlist(names.iter().cloned())
                .with_a6_observed_configurations(true),
            Self::Check(..) => PlacementOptions::off(),
            Self::Plan(names, cuts) => PlacementOptions::with_a5_allowlist(names.iter().cloned())
                .with_a6_observed_configurations(!cuts.is_empty()),
        }
    }

    pub(crate) fn policy(&self) -> Option<Policy<'_>> {
        match self {
            Self::Discover | Self::Rediscover(_) => Some(Policy::Discover),
            Self::Plan(_, cuts) if !cuts.is_empty() => Some(Policy::Checked(cuts)),
            Self::Check(..) | Self::Plan(..) => None,
        }
    }

    pub(crate) fn discovering(&self) -> bool {
        matches!(self, Self::Discover | Self::Rediscover(_))
    }

    fn write(&self, dir: &Path) -> Result<(), Failure> {
        let mut enc = Encoder::new();
        match self {
            Self::Discover => {
                enc.u8(0);
            }
            Self::Rediscover(names) => {
                enc.u8(3);
                encode_names(&mut enc, names);
            }
            Self::Check(names, arms) => {
                enc.u8(1);
                encode_names(&mut enc, names);
                encode_arms(&mut enc, arms);
            }
            Self::Plan(names, cuts) => {
                enc.u8(2);
                encode_names(&mut enc, names);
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
            1 => Self::Check(decode_names(&mut dec)?, decode_arms(&mut dec)?),
            2 => {
                let names = decode_names(&mut dec)?;
                let mut cuts = BTreeMap::new();
                for _ in 0..decode(dec.count())? {
                    let key = decode(dec.digest())?;
                    if cuts.insert(key, decode_arms(&mut dec)?).is_some() {
                        return Err("duplicate placement check".to_owned());
                    }
                }
                Self::Plan(names, cuts)
            }
            3 => Self::Rediscover(decode_names(&mut dec)?),
            _ => return Err("invalid placement pass".to_owned()),
        };
        dec.finish().map_err(|err| err.to_string())?;
        Ok(Some(pass))
    }

    pub(crate) fn evidence(&self, unit: &Unit<'_>) -> Evidence {
        let input = input_digest(unit.inputs());
        match self {
            Self::Discover | Self::Rediscover(_) => {
                let discovery = unit.take_placement_discovery();
                Evidence {
                    names: discovery.names,
                    unknown: discovery.unknown,
                    checks: discovery.checks,
                    input,
                    ..Evidence::default()
                }
            }
            Self::Check(names, _) | Self::Plan(names, _) => {
                let mut evidence = Evidence { names: names.clone(), input, ..Evidence::default() };
                if let Self::Check(_, arms) = self {
                    evidence.inactive = observed_arms::inactive(unit, arms);
                }
                for name in names {
                    let answer = unit.external_macro_neutrality_with_a6(name);
                    let refusal = match answer.verdict {
                        ExternalMacroNeutrality::HeadNeutral => {
                            let uses_a6 = answer
                                .assumptions
                                .contains(PlacementAssumptions::A6_OBSERVED_CONFIGURATIONS);
                            match observed_arms::canonical(unit, &answer.assumed_observed_arms) {
                                Some(arms) if arms.is_empty() && !uses_a6 => continue,
                                Some(arms) if !arms.is_empty() && uses_a6 => {
                                    evidence.macro_waivers.insert(name.clone(), arms);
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
                evidence
            }
        }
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
    unknown: u64,
    refused: BTreeMap<String, String>,
    checks: Checks,
    inactive: BTreeSet<Arm>,
    macro_waivers: BTreeMap<String, BTreeSet<Arm>>,
    input: [u8; 32],
}

impl Evidence {
    pub(crate) fn publish(&self, dir: &Path, observer: &Digest) -> Result<(), String> {
        let mut enc = Encoder::new();
        encode_names(&mut enc, &self.names);
        enc.uv(self.unknown);
        enc.count(self.refused.len());
        for (name, reason) in &self.refused {
            enc.str(name);
            enc.str(reason);
        }
        enc.digest(&Digest(self.input));
        encode_arms(&mut enc, &self.inactive);
        enc.count(self.macro_waivers.len());
        for (name, arms) in &self.macro_waivers {
            enc.str(name);
            encode_arms(&mut enc, arms);
        }
        enc.count(self.checks.len());
        for (key, check) in &self.checks {
            enc.digest(key);
            encode_names(&mut enc, &check.names);
            encode_arms(&mut enc, &check.arms);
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
        let decode = || -> Result<Self, String> {
            let mut dec = Decoder::new(&bytes);
            let names = decode_names(&mut dec)?;
            let unknown = dec.uv().map_err(|err| err.to_string())?;
            let mut refused = BTreeMap::new();
            for _ in 0..dec.count().map_err(|err| err.to_string())? {
                let name = dec.str().map_err(|err| err.to_string())?;
                let reason = dec.str().map_err(|err| err.to_string())?;
                if !names.contains(name)
                    || refused.insert(name.to_owned(), reason.to_owned()).is_some()
                {
                    return Err("invalid refused placement name".to_owned());
                }
            }
            let input = decode(dec.digest())?.0;
            let inactive = decode_arms(&mut dec)?;
            let mut macro_waivers = BTreeMap::new();
            for _ in 0..decode(dec.count())? {
                let name = decode(dec.str())?;
                let arms = decode_arms(&mut dec)?;
                if !names.contains(name)
                    || refused.contains_key(name)
                    || arms.is_empty()
                    || macro_waivers.insert(name.to_owned(), arms).is_some()
                {
                    return Err("invalid macro neutrality waiver".to_owned());
                }
            }
            let mut checks = Checks::new();
            for _ in 0..decode(dec.count())? {
                let key = decode(dec.digest())?;
                let names = decode_names(&mut dec)?;
                let arms = decode_arms(&mut dec)?;
                let incomplete = decode(dec.bool())?;
                if checks.insert(key, Check { names, arms, incomplete }).is_some() {
                    return Err("duplicate placement observation".to_owned());
                }
            }
            decode(dec.finish())?;
            Ok(Self { names, unknown, refused, checks, inactive, macro_waivers, input })
        };
        decode().map(Some).map_err(|err| Failure::Input(format!("{}: {err}", path.display())))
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
    for _ in 0..dec.count().map_err(|err| err.to_string())? {
        let name = dec.str().map_err(|err| err.to_string())?;
        if name.is_empty() || !names.insert(name.to_owned()) {
            return Err("invalid placement name set".to_owned());
        }
    }
    Ok(names)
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
    macro_waivers: MacroWaivers,
    cuts: Allowlist,
    inputs: BTreeMap<Digest, [u8; 32]>,
}

type MacroWaivers = BTreeMap<String, BTreeSet<(Arm, Digest)>>;

fn closed_macro_waivers(
    checked: &BTreeMap<Digest, Evidence>,
    allowed_names: &BTreeSet<String>,
) -> MacroWaivers {
    let mut waivers = MacroWaivers::new();
    for (&observer, evidence) in checked {
        for (name, arms) in &evidence.macro_waivers {
            if allowed_names.contains(name) {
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
        !self.names.is_empty() || !self.cuts.is_empty()
    }

    pub(super) fn write_for_map(&self, sites: &Path) -> Result<(), Failure> {
        create(&sites.join("placement-facts"), &Pass::Plan(self.names.clone(), self.cuts.clone()))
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
    closed_arms: BTreeSet<Arm>,
    macro_waivers: MacroWaivers,
    refused_arms: BTreeMap<Arm, Digest>,
    closed_cuts: BTreeSet<Digest>,
    refused_cuts: BTreeSet<Digest>,
    incomplete_cuts: u64,
}

impl Report {
    pub(super) fn new(requested: bool, complete_population: bool) -> Self {
        Self { requested, enabled: requested && complete_population, ..Self::default() }
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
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
            round.checked_mul(4).filter(|n| *n < 1 << 62).map(|n| n | (1 << 62)).ok_or_else(
                || Failure::Input("migrate run: placement round limit exceeded".into()),
            )?;
        let discover = sites.join("placement-discover");
        let check = sites.join("placement-check");
        create(&discover, &Pass::Discover)?;
        run(probe_round, &discover, observers)?;
        let mut discovered = read_evidence(&discover, observers)?;
        let mut names = BTreeSet::new();
        let mut arms = BTreeSet::new();
        for proof in discovered.values() {
            names.extend(proof.names.iter().cloned());
            self.unknown_dependencies += proof.unknown;
            for decision in proof.checks.values() {
                arms.extend(decision.arms.iter().cloned());
                self.incomplete_cuts += u64::from(decision.incomplete);
            }
        }
        if names.is_empty() && arms.is_empty() && discovered.values().all(|ev| ev.unknown == 0) {
            return Ok(Prepared::default());
        }
        create(&check, &Pass::Check(names.clone(), arms.clone()))?;
        run(probe_round + 1, &check, observers)?;
        let mut checked = read_evidence(&check, observers)?;
        checked
            .retain(|id, proof| discovered.get(id).is_some_and(|seen| proof.input == seen.input));
        let names = self.close_names(&checked, observers, &names);
        // DiscoverAll may have used Unknown A5 where the frozen allowlist
        // makes Kiln choose an A6 alternative. Only revisit commands whose
        // original name dependencies did not all close.
        let retry: Vec<_> = observers
            .iter()
            .filter(|ob| {
                discovered
                    .get(&ob.id)
                    .is_some_and(|ev| ev.unknown != 0 || !ev.names.is_subset(&names))
            })
            .cloned()
            .collect();
        if !retry.is_empty() {
            let dir = sites.join("placement-rediscover");
            create(&dir, &Pass::Rediscover(names.clone()))?;
            run(probe_round + 2, &dir, &retry)?;
            let mut extra = BTreeSet::new();
            for observer in &retry {
                let proof = matched_evidence(&dir, observer, &checked)?;
                for decision in proof.checks.values() {
                    extra.extend(decision.arms.difference(&arms).cloned());
                }
                // Replace the provisional answers, including missing cuts.
                // Combining alternatives could certify a cut Kiln now refused.
                discovered.insert(observer.id, proof);
            }
            if !extra.is_empty() {
                let dir = sites.join("placement-recheck");
                create(&dir, &Pass::Check(BTreeSet::new(), extra))?;
                run(probe_round + 3, &dir, observers)?;
                for observer in observers {
                    let proof = matched_evidence(&dir, observer, &checked)?;
                    if let Some(original) = checked.get_mut(&observer.id) {
                        original.inactive.extend(proof.inactive);
                    }
                }
            }
        }
        let cuts = self.close_arms(&discovered, &checked, observers, &names);
        if names.is_empty() && cuts.is_empty() {
            return Ok(Prepared::default());
        }
        Pass::Plan(names.clone(), cuts.clone()).write(sites)?;
        let macro_waivers = closed_macro_waivers(&checked, &names);
        let inputs = checked.into_iter().map(|(id, proof)| (id, proof.input)).collect();
        Ok(Prepared { names, macro_waivers, cuts, inputs })
    }

    pub(super) fn validate_plan(
        &mut self,
        sites: &Path,
        observers: &[Observer],
        prepared: &Prepared,
    ) -> Result<(), Failure> {
        if prepared.names.is_empty() && prepared.cuts.is_empty() {
            return Ok(());
        }
        let checked = read_evidence(sites, observers)?;
        let unchanged = observers.iter().all(|observer| {
            checked
                .get(&observer.id)
                .is_some_and(|proof| prepared.inputs.get(&observer.id) == Some(&proof.input))
        });
        if !unchanged
            || self.close_names(&checked, observers, &prepared.names) != prepared.names
            || closed_macro_waivers(&checked, &prepared.names) != prepared.macro_waivers
        {
            return Err(Failure::Input(
                "migrate run: placement evidence changed during planning; rerun on stable inputs"
                    .to_owned(),
            ));
        }
        self.allowed.extend(prepared.names.iter().cloned());
        for (name, arms) in &prepared.macro_waivers {
            self.macro_waivers.entry(name.clone()).or_default().extend(arms.iter().cloned());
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
    ) -> Allowlist {
        let mut groups = Allowlist::new();
        for proof in discovered.values() {
            for (key, check) in &proof.checks {
                if !check.arms.is_empty() {
                    groups.entry(*key).or_default().extend(check.arms.iter().cloned());
                }
            }
        }
        groups.retain(|key, arms| {
            let mut closed = true;
            for arm in arms.iter() {
                let blocker = observers.iter().find(|observer| {
                    let id = observer.id;
                    !checked.get(&id).is_some_and(|evidence| {
                        evidence.inactive.contains(arm)
                            || discovered.get(&id).and_then(|p| p.checks.get(key)).is_some_and(
                                |check| !check.incomplete && check.names.is_subset(allowed_names),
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

    /// Every requested name needs evidence from each command, including unrelated TUs.
    fn close_names(
        &mut self,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        names: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        let mut allowed = names.clone();
        for observer in observers {
            let evidence = checked.get(&observer.id).filter(|ev| ev.names == *names);
            for name in names {
                let refusal = match evidence {
                    Some(ev) => ev.refused.get(name).map(String::as_str),
                    None => Some("no complete observer answer"),
                };
                if let Some(reason) = refusal {
                    allowed.remove(name);
                    self.refused
                        .entry(name.clone())
                        .or_insert_with(|| (observer.id, reason.to_owned()));
                }
            }
        }
        allowed
    }

    pub(super) fn json(&self) -> Value {
        use super::{json_obj, json_u64};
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
                    (
                        "refused",
                        Value::Array(
                            self.refused
                                .iter()
                                .map(|(name, (observer, reason))| {
                                    json_obj(vec![
                                        ("name", Value::Str(name.clone())),
                                        ("observer", Value::Str(observer.to_string())),
                                        ("reason", Value::Str(reason.clone())),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                    ("unknown_dependencies", json_u64(self.unknown_dependencies)),
                ]),
            ),
            (
                "a6",
                json_obj(vec![
                    ("requested", Value::Bool(self.requested)),
                    ("enabled", Value::Bool(self.enabled)),
                    (
                        "macro_neutrality",
                        Value::Array(
                            self.macro_waivers
                                .iter()
                                .map(|(name, arms)| {
                                    json_obj(vec![
                                        ("name", Value::Str(name.clone())),
                                        (
                                            "waived_sites",
                                            Value::Array(
                                                arms.iter()
                                                    .map(|(arm, id)| arm_json(arm, Some(*id)))
                                                    .collect(),
                                            ),
                                        ),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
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

        // Case 1: ob1 sees the arm inactive and requests it; ob2 reads the arm
        // (not in `inactive`) and certified the cut only under a refused name.
        let mut discovered = BTreeMap::new();
        let mut ev1 = Evidence::default();
        ev1.checks.insert(
            cut,
            Check {
                names: BTreeSet::new(),
                arms: BTreeSet::from([arm.clone()]),
                incomplete: false,
            },
        );
        discovered.insert(ob1.id, ev1);
        let mut ev2 = Evidence::default();
        ev2.checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["REFUSED_NAME".to_owned()]),
                arms: BTreeSet::new(),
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
        let closed = report.close_arms(&discovered, &checked, &observers, &allowed_names);
        assert!(closed.is_empty(), "refused A5 name on active reader must block arm: {closed:?}");
        assert_eq!(report.refused_arms.get(&arm), Some(&ob2.id));
        assert!(report.refused_cuts.contains(&cut));

        // Case 2: ob2's own cut check has `incomplete = true` (Unknown deps).
        discovered.get_mut(&ob2.id).unwrap().checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["OK_NAME".to_owned()]),
                arms: BTreeSet::new(),
                incomplete: true,
            },
        );
        let mut report2 = Report::new(true, true);
        let closed2 = report2.close_arms(&discovered, &checked, &observers, &allowed_names);
        assert!(
            closed2.is_empty(),
            "incomplete check on active reader must block arm: {closed2:?}"
        );
        assert_eq!(report2.refused_arms.get(&arm), Some(&ob2.id));

        // Control: ob2 has a complete check whose names are a subset of allowed_names -> closes.
        discovered.get_mut(&ob2.id).unwrap().checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["OK_NAME".to_owned()]),
                arms: BTreeSet::new(),
                incomplete: false,
            },
        );
        let mut report3 = Report::new(true, true);
        let closed3 = report3.close_arms(&discovered, &checked, &observers, &allowed_names);
        assert_eq!(closed3.get(&cut), Some(&BTreeSet::from([arm])));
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

        let mut checked = BTreeMap::new();
        checked.insert(ob1.id, Evidence { names: names.clone(), ..Evidence::default() });
        // ob2 intentionally omitted (missing Check shard).

        let mut report = Report::new(true, true);
        let allowed = report.close_names(&checked, &observers, &names);
        assert!(allowed.is_empty(), "missing Check shard must refuse name: {allowed:?}");
        assert_eq!(
            report.refused.get("UINT64_MAX"),
            Some(&(ob2.id, "no complete observer answer".to_owned()))
        );

        // Also when ob2's shard exists but checked a different name set -> refused.
        checked.insert(ob2.id, Evidence::default());
        let mut report2 = Report::new(true, true);
        let allowed2 = report2.close_names(&checked, &observers, &names);
        assert!(allowed2.is_empty(), "incomplete Check shard must refuse name: {allowed2:?}");
        assert_eq!(
            report2.refused.get("UINT64_MAX"),
            Some(&(ob2.id, "no complete observer answer".to_owned()))
        );
    }
}
