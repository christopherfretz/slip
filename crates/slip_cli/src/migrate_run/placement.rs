//! Closes Kiln's placement assumptions over an entire migration plan.
//! Provisional maps discover names. They are never reduced to an edit set.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_kiln::Unit;
use slip_kiln::observed_arms::{self, Arm, ArmKind};
use slip_kiln::openings::{
    ExternalMacroNeutrality, MacroNameStatus, PlacementAssumptions, PlacementOptions,
};
use slip_kiln::placement_checks::{Allowlist, Check, Checks, Policy};
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Observer};

use crate::args::MigratePlacement;
use crate::commands::Failure;

#[derive(Clone, Debug)]
pub(crate) enum Pass {
    Discover { a7: bool },
    Check(Names, BTreeSet<Arm>),
    Plan(Names, Allowlist),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Names {
    external: BTreeSet<String>,
    products: Option<BTreeSet<String>>,
}

impl Names {
    fn options_with_products(&self, options: PlacementOptions) -> PlacementOptions {
        match &self.products {
            Some(names) => options.with_a7_allowlist(names.iter().cloned()),
            None => options,
        }
    }

    fn encode(&self, enc: &mut Encoder) {
        encode_names(enc, &self.external);
        enc.bool(self.products.is_some());
        if let Some(products) = &self.products {
            encode_names(enc, products);
        }
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, String> {
        let external = decode_names(dec)?;
        let products = decode(dec.bool())?.then(|| decode_names(dec)).transpose()?;
        Ok(Self { external, products })
    }
}

impl Pass {
    pub(crate) fn options(&self) -> PlacementOptions {
        match self {
            Self::Discover { a7 } => {
                let options =
                    PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true);
                if *a7 { options.with_a7_discover_all() } else { options }
            }
            Self::Check(..) => PlacementOptions::off(),
            Self::Plan(names, cuts) => names.options_with_products(
                PlacementOptions::with_a5_allowlist(names.external.iter().cloned())
                    .with_a6_observed_configurations(!cuts.is_empty()),
            ),
        }
    }

    pub(crate) fn policy(&self) -> Option<Policy<'_>> {
        match self {
            Self::Discover { .. } => Some(Policy::Discover),
            Self::Plan(_, cuts) if !cuts.is_empty() => Some(Policy::Checked(cuts)),
            Self::Check(..) | Self::Plan(..) => None,
        }
    }

    fn write(&self, dir: &Path) -> Result<(), Failure> {
        let mut enc = Encoder::new();
        match self {
            Self::Discover { a7 } => {
                enc.u8(0);
                enc.bool(*a7);
            }
            Self::Check(names, arms) => {
                enc.u8(1);
                names.encode(&mut enc);
                encode_arms(&mut enc, arms);
            }
            Self::Plan(names, cuts) => {
                enc.u8(2);
                names.encode(&mut enc);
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
            0 => Self::Discover { a7: decode(dec.bool())? },
            1 => Self::Check(Names::decode(&mut dec)?, decode_arms(&mut dec)?),
            2 => {
                let names = Names::decode(&mut dec)?;
                let mut cuts = BTreeMap::new();
                for _ in 0..decode(dec.count())? {
                    let key = decode(dec.digest())?;
                    if cuts.insert(key, decode_arms(&mut dec)?).is_some() {
                        return Err("duplicate placement check".to_owned());
                    }
                }
                Self::Plan(names, cuts)
            }
            _ => return Err("invalid placement pass".to_owned()),
        };
        dec.finish().map_err(|err| err.to_string())?;
        Ok(Some(pass))
    }

    pub(crate) fn evidence(&self, unit: &Unit<'_>) -> Evidence {
        let input = input_digest(unit.inputs());
        match self {
            Self::Discover { .. } => {
                let discovery = unit.take_placement_discovery();
                Evidence {
                    names: discovery.names,
                    products: discovery.paste_products,
                    unknown: discovery.unknown,
                    checks: discovery.checks,
                    input,
                    ..Evidence::default()
                }
            }
            Self::Check(names, _) | Self::Plan(names, _) => {
                let mut evidence = Evidence {
                    names: names.external.clone(),
                    products: names.products.clone().unwrap_or_default(),
                    input,
                    ..Evidence::default()
                };
                if let Self::Check(_, arms) = self {
                    evidence.inactive = observed_arms::inactive(unit, arms);
                }
                let a6 = PlacementOptions::off().with_a6_observed_configurations(true);
                evidence.check_products(unit, &a6);
                let options = names.options_with_products(a6);
                for name in &names.external {
                    let answer = unit.external_macro_neutrality(name, &options);
                    let refusal = match answer.verdict {
                        ExternalMacroNeutrality::HeadNeutral => {
                            if record_waiver(
                                &mut evidence.macro_waivers,
                                name,
                                observed_arms::canonical(unit, &answer.assumed_observed_arms),
                                answer.assumptions,
                            ) {
                                if let Some(products) = answer.assumed_paste_products.known() {
                                    evidence
                                        .neutrality_products
                                        .insert(name.clone(), products.clone());
                                }
                                continue;
                            }
                            "unknown: incomplete macro neutrality waiver".to_owned()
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

fn record_waiver(
    waivers: &mut BTreeMap<String, BTreeSet<Arm>>,
    name: &str,
    arms: Option<BTreeSet<Arm>>,
    assumptions: PlacementAssumptions,
) -> bool {
    let uses_a6 = assumptions.contains(PlacementAssumptions::A6_OBSERVED_CONFIGURATIONS);
    let Some(arms) = arms.filter(|arms| arms.is_empty() != uses_a6) else { return false };
    if !arms.is_empty() {
        waivers.insert(name.to_owned(), arms);
    }
    true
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
    products: BTreeSet<String>,
    unknown: u64,
    refused: BTreeMap<String, String>,
    checks: Checks,
    inactive: BTreeSet<Arm>,
    macro_waivers: BTreeMap<String, BTreeSet<Arm>>,
    product_refusals: BTreeMap<String, String>,
    product_waivers: BTreeMap<String, BTreeSet<Arm>>,
    neutrality_products: BTreeMap<String, BTreeSet<String>>,
    input: [u8; 32],
}

impl Evidence {
    fn check_products(&mut self, unit: &Unit<'_>, options: &PlacementOptions) {
        if self.products.is_empty() {
            return;
        }
        let names: Vec<_> = self.products.iter().map(String::as_str).collect();
        let answers = unit.macro_name_status(&names, options);
        if answers.len() != names.len() {
            self.product_refusals.extend(
                self.products
                    .iter()
                    .cloned()
                    .map(|name| (name, "no complete command answer".into())),
            );
            return;
        }
        for (name, answer) in names.into_iter().zip(answers) {
            let refusal = match answer.verdict {
                MacroNameStatus::Absent => {
                    if record_waiver(
                        &mut self.product_waivers,
                        name,
                        observed_arms::canonical(unit, &answer.assumed_observed_arms),
                        answer.assumptions,
                    ) {
                        continue;
                    }
                    "unknown: incomplete macro absence waiver".to_owned()
                }
                MacroNameStatus::Present(at) => {
                    format!("present: {}:{}: {:?}", at.file, at.line, at.kind)
                }
                MacroNameStatus::Unknown(reason) => format!("unknown: {reason:?}"),
            };
            self.product_refusals.insert(name.to_owned(), refusal);
        }
    }

    pub(crate) fn publish(&self, dir: &Path, observer: &Digest) -> Result<(), String> {
        let mut enc = Encoder::new();
        encode_names(&mut enc, &self.names);
        encode_names(&mut enc, &self.products);
        enc.uv(self.unknown);
        let encode_reason = |enc: &mut Encoder, reason: &String| {
            enc.str(reason);
        };
        encode_named(&mut enc, &self.refused, encode_reason);
        encode_named(&mut enc, &self.product_refusals, encode_reason);
        enc.digest(&Digest(self.input));
        encode_arms(&mut enc, &self.inactive);
        encode_named(&mut enc, &self.macro_waivers, encode_arms);
        encode_named(&mut enc, &self.product_waivers, encode_arms);
        encode_named(&mut enc, &self.neutrality_products, encode_names);
        enc.count(self.checks.len());
        for (key, check) in &self.checks {
            enc.digest(key);
            encode_names(&mut enc, &check.names);
            encode_names(&mut enc, &check.paste_products);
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
            let products = decode_names(&mut dec)?;
            let unknown = dec.uv().map_err(|err| err.to_string())?;
            let reason = |dec: &mut Decoder<'_>| decode(dec.str()).map(str::to_owned);
            let refused = decode_named(&mut dec, &names, reason)?;
            let product_refusals = decode_named(&mut dec, &products, reason)?;
            let input = decode(dec.digest())?.0;
            let inactive = decode_arms(&mut dec)?;
            let macro_waivers = decode_named(&mut dec, &names, decode_arms)?;
            let product_waivers = decode_named(&mut dec, &products, decode_arms)?;
            let neutrality_products = decode_named(&mut dec, &names, decode_names)?;
            if macro_waivers
                .iter()
                .any(|(name, arms)| refused.contains_key(name) || arms.is_empty())
                || product_waivers
                    .iter()
                    .any(|(name, arms)| product_refusals.contains_key(name) || arms.is_empty())
                || neutrality_products.iter().any(|(name, required)| {
                    refused.contains_key(name)
                        || required.is_empty()
                        || !required.is_subset(&products)
                })
            {
                return Err("invalid placement proof".to_owned());
            }
            let mut checks = Checks::new();
            for _ in 0..decode(dec.count())? {
                let key = decode(dec.digest())?;
                let names = decode_names(&mut dec)?;
                let paste_products = decode_names(&mut dec)?;
                let arms = decode_arms(&mut dec)?;
                let incomplete = decode(dec.bool())?;
                if checks.insert(key, Check { names, paste_products, arms, incomplete }).is_some() {
                    return Err("duplicate placement observation".to_owned());
                }
            }
            decode(dec.finish())?;
            Ok(Self {
                names,
                products,
                unknown,
                refused,
                checks,
                inactive,
                macro_waivers,
                product_refusals,
                product_waivers,
                neutrality_products,
                input,
            })
        };
        decode().map(Some).map_err(|err| Failure::Input(format!("{}: {err}", path.display())))
    }
}

fn encode_named<T>(
    enc: &mut Encoder,
    entries: &BTreeMap<String, T>,
    encode_value: impl Fn(&mut Encoder, &T),
) {
    enc.count(entries.len());
    for (name, value) in entries {
        enc.str(name);
        encode_value(enc, value);
    }
}

fn decode_named<T>(
    dec: &mut Decoder<'_>,
    names: &BTreeSet<String>,
    decode_value: impl Fn(&mut Decoder<'_>) -> Result<T, String>,
) -> Result<BTreeMap<String, T>, String> {
    let mut entries = BTreeMap::new();
    for _ in 0..decode(dec.count())? {
        let name = decode(dec.str())?.to_owned();
        if !names.contains(&name) || entries.insert(name, decode_value(dec)?).is_some() {
            return Err("invalid placement name evidence".to_owned());
        }
    }
    Ok(entries)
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

fn arm_json(arm: &Arm, observer: Option<Digest>) -> Value {
    use super::{json_obj, json_u64};
    let kind = match arm.kind {
        ArmKind::Explicit => "conditional_arm",
        ArmKind::ImplicitElse => "implicit_else",
        ArmKind::SkippedInclude => "skipped_include",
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
    names: Names,
    macro_waivers: MacroWaivers,
    product_waivers: MacroWaivers,
    cuts: Allowlist,
    inputs: BTreeMap<Digest, [u8; 32]>,
}

type MacroWaivers = BTreeMap<String, BTreeSet<(Arm, Digest)>>;

fn closed_waivers(
    checked: &BTreeMap<Digest, Evidence>,
    allowed_names: &BTreeSet<String>,
    select: impl Fn(&Evidence) -> &BTreeMap<String, BTreeSet<Arm>>,
) -> MacroWaivers {
    let mut waivers = MacroWaivers::new();
    for (&observer, evidence) in checked {
        for (name, arms) in select(evidence) {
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
        !self.names.external.is_empty() || self.names.products.is_some() || !self.cuts.is_empty()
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
    a7_requested: bool,
    discovered_products: BTreeMap<String, BTreeSet<Digest>>,
    allowed_products: BTreeSet<String>,
    refused_products: BTreeMap<String, (Digest, String)>,
    product_waivers: MacroWaivers,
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
    pub(super) fn new(mode: MigratePlacement, complete_population: bool) -> Self {
        let requested = mode != MigratePlacement::Strict;
        Self {
            requested,
            enabled: requested && complete_population,
            a7_requested: mode == MigratePlacement::PasteProducts,
            ..Self::default()
        }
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
        mut run: impl FnMut(u64, &Path) -> Result<(), Failure>,
    ) -> Result<Prepared, Failure> {
        if !self.enabled {
            return Ok(Prepared::default());
        }
        let probe_round =
            round.checked_mul(2).filter(|n| *n < 1 << 62).map(|n| n | (1 << 62)).ok_or_else(
                || Failure::Input("migrate run: placement round limit exceeded".into()),
            )?;
        let discover = sites.join("placement-discover");
        let check = sites.join("placement-check");
        create(&discover, &Pass::Discover { a7: self.a7_requested })?;
        run(probe_round, &discover)?;
        let discovered = read_evidence(&discover, observers)?;
        let mut requested =
            Names { products: self.a7_requested.then(BTreeSet::new), ..Names::default() };
        let mut arms = BTreeSet::new();
        for (&observer, proof) in &discovered {
            requested.external.extend(proof.names.iter().cloned());
            if let Some(products) = &mut requested.products {
                for product in &proof.products {
                    self.discovered_products.entry(product.clone()).or_default().insert(observer);
                    products.insert(product.clone());
                }
            }
            self.unknown_dependencies += proof.unknown;
            for decision in proof.checks.values() {
                arms.extend(decision.arms.iter().cloned());
                self.incomplete_cuts += u64::from(decision.incomplete);
            }
        }
        if requested.external.is_empty() && requested.products.is_none() && arms.is_empty() {
            return Ok(Prepared::default());
        }
        create(&check, &Pass::Check(requested.clone(), arms))?;
        run(probe_round + 1, &check)?;
        let mut checked = read_evidence(&check, observers)?;
        checked
            .retain(|id, proof| discovered.get(id).is_some_and(|seen| proof.input == seen.input));
        let products = requested.products.as_ref().and_then(|names| {
            let closed = self.close_products(&checked, observers, names);
            (checked.len() == observers.len()).then_some(closed)
        });
        let external =
            self.close_names(&checked, observers, &requested.external, products.as_ref());
        let names = Names { external, products };
        let cuts = self.close_arms(&discovered, &checked, observers, &names);
        if names.external.is_empty() && names.products.is_none() && cuts.is_empty() {
            return Ok(Prepared::default());
        }
        Pass::Plan(names.clone(), cuts.clone()).write(sites)?;
        let macro_waivers = closed_waivers(&checked, &names.external, |ev| &ev.macro_waivers);
        let product_waivers = names.products.as_ref().map_or_else(MacroWaivers::new, |names| {
            closed_waivers(&checked, names, |ev| &ev.product_waivers)
        });
        let inputs = checked.into_iter().map(|(id, proof)| (id, proof.input)).collect();
        Ok(Prepared { names, macro_waivers, product_waivers, cuts, inputs })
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
        let names = &prepared.names;
        let products_closed = names.products.as_ref().is_none_or(|products| {
            self.close_products(&checked, observers, products) == *products
                && closed_waivers(&checked, products, |ev| &ev.product_waivers)
                    == prepared.product_waivers
        });
        if !unchanged
            || !products_closed
            || self.close_names(&checked, observers, &names.external, names.products.as_ref())
                != names.external
            || closed_waivers(&checked, &names.external, |ev| &ev.macro_waivers)
                != prepared.macro_waivers
        {
            return Err(Failure::Input(
                "migrate run: placement evidence changed during planning; rerun on stable inputs"
                    .to_owned(),
            ));
        }
        self.allowed.extend(names.external.iter().cloned());
        if let Some(products) = &names.products {
            self.allowed_products.extend(products.iter().cloned());
            for (name, arms) in &prepared.product_waivers {
                self.product_waivers.entry(name.clone()).or_default().extend(arms.iter().cloned());
            }
        }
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
        allowed: &Names,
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
                                |check| {
                                    !check.incomplete
                                        && check.names.is_subset(&allowed.external)
                                        && (check.paste_products.is_empty()
                                            || allowed.products.as_ref().is_some_and(|products| {
                                                check.paste_products.is_subset(products)
                                            }))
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

    /// Every requested name needs evidence from each command, including unrelated TUs.
    fn close_names(
        &mut self,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        names: &BTreeSet<String>,
        products: Option<&BTreeSet<String>>,
    ) -> BTreeSet<String> {
        close_checked_names(
            observers,
            names,
            &mut self.refused,
            |observer| checked.get(observer).filter(|ev| ev.names == *names),
            |ev, name| {
                ev.refused.get(name).map(String::as_str).or_else(|| {
                    ev.neutrality_products.get(name).and_then(|required| {
                        (!products.is_some_and(|allowed| required.is_subset(allowed)))
                            .then_some("requires a paste product absent from the closed allowlist")
                    })
                })
            },
        )
    }

    /// Every command must return an absence proof, even if it never reads the cut.
    fn close_products(
        &mut self,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        names: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        close_checked_names(
            observers,
            names,
            &mut self.refused_products,
            |observer| checked.get(observer).filter(|ev| ev.products == *names),
            |ev, name| ev.product_refusals.get(name).map(String::as_str),
        )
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
                    ("refused", refusals_json(&self.refused)),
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
                    ("requested", Value::Bool(self.a7_requested)),
                    ("enabled", Value::Bool(self.a7_requested && self.enabled)),
                    (
                        "discovered",
                        Value::Array(
                            self.discovered_products
                                .iter()
                                .map(|(product, observers)| {
                                    json_obj(vec![
                                        ("name", Value::Str(product.clone())),
                                        (
                                            "observers",
                                            Value::Array(
                                                observers
                                                    .iter()
                                                    .map(|id| Value::Str(id.to_string()))
                                                    .collect(),
                                            ),
                                        ),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                    (
                        "allowed",
                        Value::Array(
                            self.allowed_products.iter().cloned().map(Value::Str).collect(),
                        ),
                    ),
                    ("refused", refusals_json(&self.refused_products)),
                    ("absence_waivers", waivers_json(&self.product_waivers)),
                ]),
            ),
        ])
    }
}

fn close_checked_names<'a>(
    observers: &[Observer],
    names: &BTreeSet<String>,
    refusals: &mut BTreeMap<String, (Digest, String)>,
    evidence: impl Fn(&Digest) -> Option<&'a Evidence>,
    refusal: impl Fn(&'a Evidence, &str) -> Option<&'a str>,
) -> BTreeSet<String> {
    let mut allowed = names.clone();
    for observer in observers {
        let proof = evidence(&observer.id);
        for name in names {
            let reason = match proof {
                Some(ev) => refusal(ev, name),
                None => Some("no complete observer answer"),
            };
            if let Some(reason) = reason {
                allowed.remove(name);
                refusals.entry(name.clone()).or_insert_with(|| (observer.id, reason.to_owned()));
            }
        }
    }
    allowed
}

fn refusals_json(refusals: &BTreeMap<String, (Digest, String)>) -> Value {
    Value::Array(
        refusals
            .iter()
            .map(|(name, (observer, reason))| {
                super::json_obj(vec![
                    ("name", Value::Str(name.clone())),
                    ("observer", Value::Str(observer.to_string())),
                    ("reason", Value::Str(reason.clone())),
                ])
            })
            .collect(),
    )
}

fn waivers_json(waivers: &MacroWaivers) -> Value {
    Value::Array(
        waivers
            .iter()
            .map(|(name, arms)| {
                super::json_obj(vec![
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
}
