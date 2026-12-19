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
use slip_kiln::placement_checks::{
    Allowlist, Check, Checks, Closed, Cut, Group, Hazards, Liveness, Policy, Witness,
    WitnessOpening,
};
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Observer};

use crate::args::MigratePlacement;
use crate::commands::Failure;

#[derive(Clone, Debug)]
pub(crate) enum Pass {
    /// `a7`: also collect Kiln's A7 paste-product receipts.
    Discover {
        a7: bool,
    },
    Rediscover(Names),
    /// The A5 names, A7 products, A6 arms and A8 cuts every command answers for.
    Check(Names, BTreeSet<Arm>, BTreeSet<Cut>),
    Plan(Names, Closed),
}

/// The A5 external-macro names and, when A7 is requested, the A7 paste
/// products of a pass. `products: None` keeps Kiln's A7 policy off;
/// `Some` (even empty) passes it as the allowlist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

    fn is_empty(&self) -> bool {
        self.external.is_empty() && self.products.is_none()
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
            Self::Rediscover(names) => names.options_with_products(
                PlacementOptions::with_a5_allowlist(names.external.iter().cloned())
                    .with_a6_observed_configurations(true),
            ),
            Self::Check(..) => PlacementOptions::off(),
            Self::Plan(names, closed) => names.options_with_products(
                PlacementOptions::with_a5_allowlist(names.external.iter().cloned())
                    .with_a6_observed_configurations(!closed.arms.is_empty()),
            ),
        }
    }

    pub(crate) fn policy(&self) -> Option<Policy<'_>> {
        match self {
            Self::Discover { .. } | Self::Rediscover(_) => Some(Policy::Discover),
            // A policy also turns on Kiln's observed-unit answers (A8) for
            // direct cuts. They stay out of `options`, which requalification
            // sessions receive too: a session must not certify on A8 before
            // the database closes what it observed.
            Self::Plan(_, closed) if !closed.is_empty() => Some(Policy::Checked(closed)),
            Self::Check(..) | Self::Plan(..) => None,
        }
    }

    pub(crate) fn discovering(&self) -> bool {
        matches!(self, Self::Discover { .. } | Self::Rediscover(_))
    }

    fn write(&self, dir: &Path) -> Result<(), Failure> {
        let mut enc = Encoder::new();
        match self {
            Self::Discover { a7 } => {
                enc.u8(0);
                enc.bool(*a7);
            }
            Self::Rediscover(names) => {
                enc.u8(3);
                names.encode(&mut enc);
            }
            Self::Check(names, arms, cuts) => {
                enc.u8(1);
                names.encode(&mut enc);
                encode_arms(&mut enc, arms);
                enc.count(cuts.len());
                for cut in cuts {
                    encode_cut(&mut enc, cut);
                }
            }
            Self::Plan(names, closed) => {
                enc.u8(2);
                names.encode(&mut enc);
                enc.count(closed.arms.len());
                for (key, arms) in &closed.arms {
                    enc.digest(key);
                    encode_arms(&mut enc, arms);
                }
                enc.count(closed.observed.len());
                for (key, witness) in &closed.observed {
                    enc.digest(key);
                    encode_witness(&mut enc, witness);
                }
                encode_groups(&mut enc, &closed.groups);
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
            1 => {
                let names = Names::decode(&mut dec)?;
                let arms = decode_arms(&mut dec)?;
                let mut cuts = BTreeSet::new();
                for _ in 0..decode(dec.count())? {
                    if !cuts.insert(decode_cut(&mut dec)?) {
                        return Err("duplicate placement cut".to_owned());
                    }
                }
                Self::Check(names, arms, cuts)
            }
            2 => {
                let names = Names::decode(&mut dec)?;
                let mut closed = Closed::default();
                for _ in 0..decode(dec.count())? {
                    let key = decode(dec.digest())?;
                    if closed.arms.insert(key, decode_arms(&mut dec)?).is_some() {
                        return Err("duplicate placement check".to_owned());
                    }
                }
                for _ in 0..decode(dec.count())? {
                    let key = decode(dec.digest())?;
                    if closed.observed.insert(key, decode_witness(&mut dec)?).is_some() {
                        return Err("duplicate observed placement".to_owned());
                    }
                }
                closed.groups = decode_groups(&mut dec)?;
                Self::Plan(names, closed)
            }
            3 => Self::Rediscover(Names::decode(&mut dec)?),
            _ => return Err("invalid placement pass".to_owned()),
        };
        dec.finish().map_err(|err| err.to_string())?;
        Ok(Some(pass))
    }

    pub(crate) fn evidence(&self, unit: &Unit<'_>) -> Evidence {
        let input = input_digest(unit.inputs());
        match self {
            Self::Discover { .. } | Self::Rediscover(_) => {
                let discovery = unit.take_placement_discovery();
                Evidence {
                    names: discovery.names,
                    products: discovery.paste_products,
                    unknown: discovery.unknown,
                    checks: discovery.checks,
                    groups: discovery.groups,
                    input,
                    ..Evidence::default()
                }
            }
            Self::Check(names, _, _) | Self::Plan(names, _) => {
                let mut evidence = Evidence {
                    names: names.external.clone(),
                    products: names.products.clone().unwrap_or_default(),
                    input,
                    ..Evidence::default()
                };
                if let Self::Check(_, arms, cuts) = self {
                    evidence.inactive = observed_arms::inactive(unit, arms);
                    evidence.liveness = cuts
                        .iter()
                        .map(|cut| (cut.clone(), slip_kiln::placement_checks::liveness(unit, cut)))
                        .collect();
                } else {
                    evidence.hazards = unit.take_placement_discovery().hazards;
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
                                // Read only on a head-neutral answer: the
                                // products it rests on join the A7 closure.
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

/// Keeps a waiver whose arms agree with Kiln's A6 receipt bit: no arms and
/// no A6, or arms under A6. Anything else is an incomplete waiver.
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
    /// Discovery: Kiln's A7 receipts. Check and plan: the products asked.
    products: BTreeSet<String>,
    unknown: u64,
    refused: BTreeMap<String, String>,
    checks: Checks,
    inactive: BTreeSet<Arm>,
    macro_waivers: BTreeMap<String, BTreeSet<Arm>>,
    /// Products this command's `macro_name_status` did not prove absent.
    product_refusals: BTreeMap<String, String>,
    /// Products proved absent under A6, with the include sites waived.
    product_waivers: BTreeMap<String, BTreeSet<Arm>>,
    /// The A7 products each head-neutral A5 answer rests on.
    neutrality_products: BTreeMap<String, BTreeSet<String>>,
    input: [u8; 32],
    /// Discovery: the multi-cut edits (rule C5).
    groups: BTreeSet<Group>,
    /// Check: Kiln's liveness of each requested A8 cut.
    liveness: BTreeMap<Cut, Liveness>,
    /// Plan: the waived step-7 findings of admitted A8 answers, by the keys
    /// that carry them, with this command's instances. Published in a shard
    /// of its own (`{observer}.hazards`) that the report reads one command
    /// at a time, never with the rest of the evidence.
    hazards: Hazards,
}

impl Evidence {
    /// Kiln's command-local absence proof for each requested product. A
    /// product is closed only by `Absent` in every command
    /// ([`Report::close_products`]).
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
            enc.bool(check.fleet);
            enc.bool(check.cut.is_some());
            if let Some(cut) = &check.cut {
                encode_cut(&mut enc, cut);
            }
            enc.count(check.witnesses.len());
            for witness in &check.witnesses {
                encode_witness(&mut enc, witness);
            }
        }
        encode_groups(&mut enc, &self.groups);
        enc.count(self.liveness.len());
        for (cut, live) in &self.liveness {
            encode_cut(&mut enc, cut);
            encode_liveness(&mut enc, live);
        }
        publish_file(dir, &format!("{observer}.placement"), enc.into_bytes())?;
        if self.hazards.is_empty() {
            return Ok(());
        }
        let mut enc = Encoder::new();
        enc.count(self.hazards.len());
        for (record, (keys, instances)) in &self.hazards {
            enc.str(record);
            enc.count(keys.len());
            for key in keys {
                enc.digest(key);
            }
            enc.count(instances.len());
            for instance in instances {
                enc.str(instance);
            }
        }
        publish_file(dir, &format!("{observer}.hazards"), enc.into_bytes())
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
                let fleet = decode(dec.bool())?;
                let cut = if decode(dec.bool())? { Some(decode_cut(&mut dec)?) } else { None };
                if cut.as_ref().is_some_and(|cut| cut.key() != key) {
                    return Err("placement cut does not match its key".to_owned());
                }
                let mut witnesses = BTreeSet::new();
                for _ in 0..decode(dec.count())? {
                    witnesses.insert(decode_witness(&mut dec)?);
                }
                let check =
                    Check { names, paste_products, arms, incomplete, fleet, cut, witnesses };
                if checks.insert(key, check).is_some() {
                    return Err("duplicate placement observation".to_owned());
                }
            }
            let groups = decode_groups(&mut dec)?;
            let mut liveness = BTreeMap::new();
            for _ in 0..decode(dec.count())? {
                let cut = decode_cut(&mut dec)?;
                let live = decode_liveness(&mut dec)?;
                if liveness.insert(cut, live).is_some() {
                    return Err("duplicate placement liveness".to_owned());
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
                groups,
                liveness,
                hazards: Hazards::new(),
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

/// Entries keyed by names of `names`, each at most once.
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

fn encode_cut(enc: &mut Encoder, cut: &Cut) {
    enc.bytes(&cut.path);
    enc.digest(&cut.content);
    enc.uv(u64::from(cut.offset));
}

fn encode_liveness(enc: &mut Encoder, live: &Liveness) {
    match live {
        Liveness::Unread => {
            enc.u8(0);
        }
        Liveness::Read { len, hash, live } => {
            enc.u8(1);
            enc.uv(u64::from(*len));
            enc.uv(*hash);
            enc.count(live.len());
            for &instance in live {
                enc.u8(u8::from(instance));
            }
        }
        Liveness::Unknown(why) => {
            enc.u8(2);
            enc.str(why);
        }
    }
}

fn decode_liveness(dec: &mut Decoder<'_>) -> Result<Liveness, String> {
    Ok(match decode(dec.u8())? {
        0 => Liveness::Unread,
        1 => Liveness::Read {
            len: decode(u32::try_from(decode(dec.uv())?))?,
            hash: decode(dec.uv())?,
            live: (0..decode(dec.count())?)
                .map(|_| match decode(dec.u8())? {
                    0 => Ok(false),
                    1 => Ok(true),
                    _ => Err("invalid placement instance liveness".to_owned()),
                })
                .collect::<Result<_, _>>()?,
        },
        2 => Liveness::Unknown(decode(dec.str())?.to_owned()),
        _ => return Err("invalid placement liveness".to_owned()),
    })
}

fn decode_cut(dec: &mut Decoder<'_>) -> Result<Cut, String> {
    let path = decode(dec.bytes())?.to_vec();
    let content = decode(dec.digest())?;
    let offset = decode(u32::try_from(decode(dec.uv())?))?;
    if path.is_empty() {
        return Err("invalid placement cut".to_owned());
    }
    Ok(Cut { path, content, offset })
}

fn encode_witness(enc: &mut Encoder, witness: &Witness) {
    enc.uv(u64::from(witness.len));
    enc.uv(witness.hash);
    enc.uv(u64::from(witness.offset));
    enc.count(witness.openings.len());
    for opening in &witness.openings {
        enc.uv(u64::from(opening.head));
        enc.uv(u64::from(opening.brace));
        enc.bool(opening.name.is_some());
        if let Some(name) = &opening.name {
            enc.str(name);
        }
        enc.bool(opening.inline);
    }
}

fn decode_witness(dec: &mut Decoder<'_>) -> Result<Witness, String> {
    let u32_of = |dec: &mut Decoder<'_>| decode(u32::try_from(decode(dec.uv())?));
    let len = u32_of(dec)?;
    let hash = decode(dec.uv())?;
    let offset = u32_of(dec)?;
    let mut openings = Vec::new();
    for _ in 0..decode(dec.count())? {
        let head = u32_of(dec)?;
        let brace = u32_of(dec)?;
        let name = if decode(dec.bool())? { Some(decode(dec.str())?.to_owned()) } else { None };
        let inline = decode(dec.bool())?;
        openings.push(WitnessOpening { head, brace, name, inline });
    }
    Ok(Witness { len, hash, offset, openings })
}

fn encode_groups(enc: &mut Encoder, groups: &BTreeSet<Group>) {
    enc.count(groups.len());
    for group in groups {
        enc.count(group.len());
        for key in group {
            enc.digest(key);
        }
    }
}

fn decode_groups(dec: &mut Decoder<'_>) -> Result<BTreeSet<Group>, String> {
    let mut groups = BTreeSet::new();
    for _ in 0..decode(dec.count())? {
        let mut group = Group::new();
        for _ in 0..decode(dec.count())? {
            group.insert(decode(dec.digest())?);
        }
        if group.is_empty() || !groups.insert(group) {
            return Err("invalid placement cut groups".to_owned());
        }
    }
    Ok(groups)
}

fn create(dir: &Path, pass: &Pass) -> Result<(), Failure> {
    fs::create_dir(dir).map_err(|err| Failure::Input(format!("{}: {err}", dir.display())))?;
    pass.write(dir)
}

fn publish_file(dir: &Path, name: &str, bytes: Vec<u8>) -> Result<(), String> {
    let path = dir.join(name);
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    fs::write(&tmp, bytes).map_err(|err| format!("{}: {err}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|err| format!("{}: {err}", path.display()))
}

/// One command's waived findings (`Evidence::hazards`); none without a
/// shard.
fn read_hazards(dir: &Path, observer: &Digest) -> Result<Hazards, Failure> {
    let path = dir.join(format!("{observer}.hazards"));
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Hazards::new()),
        Err(err) => return Err(Failure::Input(format!("{}: {err}", path.display()))),
    };
    let decode = || -> Result<Hazards, String> {
        let mut dec = Decoder::new(&bytes);
        let mut hazards = Hazards::new();
        for _ in 0..decode(dec.count())? {
            let record = decode(dec.str())?.to_owned();
            let mut keys = BTreeSet::new();
            for _ in 0..decode(dec.count())? {
                keys.insert(decode(dec.digest())?);
            }
            let mut instances = BTreeSet::new();
            for _ in 0..decode(dec.count())? {
                instances.insert(decode(dec.str())?.to_owned());
            }
            if keys.is_empty() || hazards.insert(record, (keys, instances)).is_some() {
                return Err("invalid placement hazard records".to_owned());
            }
        }
        decode(dec.finish())?;
        Ok(hazards)
    };
    decode().map_err(|err| Failure::Input(format!("{}: {err}", path.display())))
}

/// A waived finding over the database: the cuts that carry it, and the
/// number of commands and of their instances that read it. Its size does
/// not grow with the commands.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct HazardTotal {
    cuts: BTreeSet<Digest>,
    commands: u64,
    instances: u64,
}

/// The records the summary lists; the rest are counted (`records_omitted`)
/// and are in the store's `placement-hazards.N`.
const SUMMARY_HAZARDS: usize = 64;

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

/// The cuts the database closes under A8: every key some command admitted
/// on an A8 answer and either could not admit on a fleet answer or admitted
/// on one that rests on A5, A6 or A7 assumptions; and every other cut of an edit
/// (rule C5) that holds such a key. A cut every command admits on a fleet
/// answer without assumptions needs no closure.
fn observed_candidates(discovered: &BTreeMap<Digest, Evidence>) -> BTreeMap<Digest, Cut> {
    let mut cuts = BTreeMap::new();
    let mut needed = BTreeSet::new();
    for proof in discovered.values() {
        for (key, check) in &proof.checks {
            if let Some(cut) = &check.cut {
                cuts.insert(*key, cut.clone());
            }
            let assumed = check.incomplete
                || !check.arms.is_empty()
                || !check.names.is_empty()
                || !check.paste_products.is_empty();
            if !check.witnesses.is_empty() && (!check.fleet || assumed) {
                needed.insert(*key);
            }
        }
    }
    for proof in discovered.values() {
        for group in &proof.groups {
            if group.iter().any(|key| needed.contains(key)) {
                needed.extend(group.iter().copied());
            }
        }
    }
    cuts.retain(|key, _| needed.contains(key));
    cuts
}

#[derive(Default)]
pub(super) struct Prepared {
    names: Names,
    macro_waivers: MacroWaivers,
    product_waivers: MacroWaivers,
    closed: Closed,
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
        !self.names.is_empty() || !self.closed.is_empty()
    }

    pub(super) fn write_for_map(&self, sites: &Path) -> Result<(), Failure> {
        create(&sites.join("placement-facts"), &Pass::Plan(self.names.clone(), self.closed.clone()))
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
    /// A7: requested with `--placement-paste-products`.
    a7_requested: bool,
    /// A7: Kiln's receipts, with the commands whose answers carried each.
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
    /// A8: cuts closed by the agreement rule, over the run.
    observed_closed: BTreeSet<Digest>,
    /// A8: refused cuts, with the first command that blocked and why.
    observed_refused: BTreeMap<Cut, (Option<Digest>, String)>,
    groups_closed: BTreeSet<Group>,
    groups_refused: BTreeMap<Group, String>,
    /// A8: the waived step-7 findings of admitted answers, over the run:
    /// the keys and the commands that carry each.
    hazards: BTreeMap<String, HazardTotal>,
    /// The same for the last checked plan only (`placement-hazards.N`).
    plan_hazards: BTreeMap<String, HazardTotal>,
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
        create(&discover, &Pass::Discover { a7: self.a7_requested })?;
        run(probe_round, &discover, observers)?;
        let mut discovered = read_evidence(&discover, observers)?;
        let (names, arms) = self.requested(&discovered);
        let cuts = observed_candidates(&discovered);
        if names.is_empty()
            && arms.is_empty()
            && cuts.is_empty()
            && discovered.values().all(|ev| ev.unknown == 0)
        {
            return Ok(Prepared::default());
        }
        let cut_set = cuts.values().cloned().collect::<BTreeSet<_>>();
        create(&check, &Pass::Check(names.clone(), arms.clone(), cut_set.clone()))?;
        run(probe_round + 1, &check, observers)?;
        let mut checked = read_evidence(&check, observers)?;
        checked
            .retain(|id, proof| discovered.get(id).is_some_and(|seen| proof.input == seen.input));
        // A product closes only on an answer from every command.
        let products = names.products.as_ref().and_then(|requested| {
            let closed = self.close_products(&checked, observers, requested);
            (checked.len() == observers.len()).then_some(closed)
        });
        let external = self.close_names(&checked, observers, &names.external, products.as_ref());
        let names = Names { external, products };
        // DiscoverAll may have used Unknown A5, or an A7 product that did
        // not close, where the frozen allowlists make Kiln choose an A6
        // alternative. Only revisit commands whose original name or product
        // dependencies did not all close.
        let retry: Vec<_> = observers
            .iter()
            .filter(|ob| {
                discovered.get(&ob.id).is_some_and(|ev| {
                    ev.unknown != 0
                        || !ev.names.is_subset(&names.external)
                        || !names
                            .products
                            .as_ref()
                            .map_or(ev.products.is_empty(), |closed| ev.products.is_subset(closed))
                })
            })
            .cloned()
            .collect();
        let mut extra = BTreeSet::new();
        if !retry.is_empty() {
            let dir = sites.join("placement-rediscover");
            create(&dir, &Pass::Rediscover(names.clone()))?;
            run(probe_round + 2, &dir, &retry)?;
            for observer in &retry {
                let proof = matched_evidence(&dir, observer, &checked)?;
                for decision in proof.checks.values() {
                    extra.extend(decision.arms.difference(&arms).cloned());
                }
                // Replace the provisional answers, including missing cuts.
                // Combining alternatives could certify a cut Kiln now refused.
                discovered.insert(observer.id, proof);
            }
        }
        // Rediscovery can ask for A8 cuts the first check did not cover.
        let cuts = observed_candidates(&discovered);
        let extra_cuts: BTreeSet<Cut> =
            cuts.values().filter(|cut| !cut_set.contains(*cut)).cloned().collect();
        if !extra.is_empty() || !extra_cuts.is_empty() {
            let dir = sites.join("placement-recheck");
            create(&dir, &Pass::Check(Names::default(), extra, extra_cuts))?;
            run(probe_round + 3, &dir, observers)?;
            for observer in observers {
                let proof = matched_evidence(&dir, observer, &checked)?;
                if let Some(original) = checked.get_mut(&observer.id) {
                    original.inactive.extend(proof.inactive);
                    original.liveness.extend(proof.liveness);
                }
            }
        }
        let arm_cuts = self.close_arms(&discovered, &checked, observers, &names);
        let observed = self.close_observed(&discovered, &checked, observers, &cuts);
        let groups = self.close_groups(&discovered, &checked, observers, &cuts, &observed);
        let closed = Closed { arms: arm_cuts, observed, groups };
        if names.is_empty() && closed.is_empty() {
            return Ok(Prepared::default());
        }
        Pass::Plan(names.clone(), closed.clone()).write(sites)?;
        let macro_waivers = closed_waivers(&checked, &names.external, |ev| &ev.macro_waivers);
        let product_waivers = names.products.as_ref().map_or_else(MacroWaivers::new, |names| {
            closed_waivers(&checked, names, |ev| &ev.product_waivers)
        });
        let inputs = checked.into_iter().map(|(id, proof)| (id, proof.input)).collect();
        Ok(Prepared { names, macro_waivers, product_waivers, closed, inputs })
    }

    /// The A5 names, A7 products (when requested) and A6 arms the
    /// discovering commands relied on, which every command then answers for.
    fn requested(&mut self, discovered: &BTreeMap<Digest, Evidence>) -> (Names, BTreeSet<Arm>) {
        let mut names =
            Names { products: self.a7_requested.then(BTreeSet::new), ..Names::default() };
        let mut arms = BTreeSet::new();
        for (&observer, proof) in discovered {
            names.external.extend(proof.names.iter().cloned());
            if let Some(products) = &mut names.products {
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
        (names, arms)
    }

    pub(super) fn validate_plan(
        &mut self,
        sites: &Path,
        observers: &[Observer],
        prepared: &Prepared,
    ) -> Result<(), Failure> {
        self.plan_hazards.clear();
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
        self.closed_arms.extend(prepared.closed.arms.values().flatten().cloned());
        self.closed_cuts.extend(prepared.closed.arms.keys().copied());
        self.observed_closed.extend(prepared.closed.observed.keys().copied());
        drop(checked);
        self.total_plan_hazards(sites, observers)
    }

    /// Totals the commands' waived findings one command's shard at a time:
    /// what is held grows with the findings, not with the commands that read
    /// them (a finding is one entry however many commands read it).
    fn total_plan_hazards(&mut self, sites: &Path, observers: &[Observer]) -> Result<(), Failure> {
        for observer in observers {
            for (record, (keys, instances)) in read_hazards(sites, &observer.id)? {
                let total = self.plan_hazards.entry(record).or_default();
                total.cuts.extend(keys);
                total.commands += 1;
                total.instances += instances.len() as u64;
            }
        }
        for (record, round) in &self.plan_hazards {
            let total = self.hazards.entry(record.clone()).or_default();
            total.cuts.extend(round.cuts.iter().copied());
            total.commands = total.commands.max(round.commands);
            total.instances = total.instances.max(round.instances);
        }
        Ok(())
    }

    /// Writes the last checked plan's waived step-7 findings
    /// (`placement-hazards.N`): one line per finding with the number of cuts,
    /// commands and instances that carry it, then each command's instances
    /// in its findings, streamed from its shard (`record=` is the finding's
    /// line number above).
    pub(super) fn write_plan_hazards(
        &self,
        sites: &Path,
        observers: &[Observer],
        out: &mut dyn std::io::Write,
    ) -> Result<(), Failure> {
        let io = |err: std::io::Error| Failure::Input(format!("placement-hazards: {err}"));
        let mut line = BTreeMap::new();
        for (n, (record, total)) in self.plan_hazards.iter().enumerate() {
            line.insert(record.as_str(), n + 1);
            writeln!(
                out,
                "cuts={} commands={} instances={} {record}",
                total.cuts.len(),
                total.commands,
                total.instances
            )
            .map_err(io)?;
        }
        if self.plan_hazards.is_empty() {
            return Ok(());
        }
        writeln!(out, "# instances").map_err(io)?;
        for observer in observers {
            for (record, (_, instances)) in read_hazards(sites, &observer.id)? {
                let Some(n) = line.get(record.as_str()) else { continue };
                for instance in instances {
                    writeln!(out, "command={} record={n} {instance}", observer.id).map_err(io)?;
                }
            }
        }
        Ok(())
    }

    /// Rule AG over the whole database for each A8 candidate cut (Kiln
    /// design 1.3): C2, every command answered Kiln's liveness; C3, that
    /// answer alone decides whether the command carries an obligation; C4,
    /// every command in which the position is live admitted it with the one
    /// witness, and its file's content identity is the witness's. C1 is the
    /// population check that enables this report.
    fn close_observed(
        &mut self,
        discovered: &BTreeMap<Digest, Evidence>,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        cuts: &BTreeMap<Digest, Cut>,
    ) -> BTreeMap<Digest, Witness> {
        let mut closed = BTreeMap::new();
        for (key, cut) in cuts {
            let witnesses: BTreeSet<&Witness> = discovered
                .values()
                .filter_map(|proof| proof.checks.get(key))
                .flat_map(|check| &check.witnesses)
                .collect();
            let mut refusal = match witnesses.len() {
                0 => Some((None, "no_witness".to_owned())),
                1 => None,
                _ => Some((None, "witness_mismatch".to_owned())),
            };
            let reference = witnesses.first().copied();
            for observer in observers {
                if refusal.is_some() {
                    break;
                }
                let Some(reference) = reference else { break };
                let id = observer.id;
                let own = discovered
                    .get(&id)
                    .and_then(|proof| proof.checks.get(key))
                    .map(|check| &check.witnesses);
                let admitted = own.is_some_and(|set| !set.is_empty());
                let reason = match checked.get(&id).and_then(|proof| proof.liveness.get(cut)) {
                    None => Some("no_answer".to_owned()),
                    Some(Liveness::Unknown(why)) => Some(format!("no_answer:{why}")),
                    Some(Liveness::Read { len, hash, .. })
                        if (*len, *hash) != (reference.len, reference.hash) =>
                    {
                        Some("content_mismatch".to_owned())
                    }
                    Some(live) => match (live.live(), admitted) {
                        (Some(true), true) if own.is_some_and(|set| set.len() == 1) => None,
                        (Some(true), true) => Some("witness_mismatch".to_owned()),
                        (Some(true), false) => Some("refused_live".to_owned()),
                        (_, true) => Some("admitted_not_live".to_owned()),
                        (_, false) => None,
                    },
                };
                refusal = reason.map(|reason| (Some(id), reason));
            }
            match (refusal, reference) {
                (None, Some(witness)) => {
                    closed.insert(*key, witness.clone());
                }
                (Some(refusal), _) => {
                    self.observed_refused.insert(cut.clone(), refusal);
                }
                (None, None) => {}
            }
        }
        closed
    }

    /// Rule C5: an edit with several cuts closes when every cut closed and,
    /// in every entered instance of the file in every command, all of them
    /// are live or none.
    fn close_groups(
        &mut self,
        discovered: &BTreeMap<Digest, Evidence>,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        cuts: &BTreeMap<Digest, Cut>,
        observed: &BTreeMap<Digest, Witness>,
    ) -> BTreeSet<Group> {
        let mut closed = BTreeSet::new();
        let groups: BTreeSet<&Group> =
            discovered.values().flat_map(|proof| &proof.groups).collect();
        for group in groups {
            if !group.iter().any(|key| cuts.contains_key(key)) {
                continue;
            }
            let refusal = if group.iter().any(|key| !observed.contains_key(key)) {
                Some("cut_not_closed")
            } else if observers.iter().any(|observer| {
                let lives: BTreeSet<Option<&[bool]>> = group
                    .iter()
                    .map(|key| {
                        let cut = cuts.get(key)?;
                        checked.get(&observer.id)?.liveness.get(cut)?.instances()
                    })
                    .collect();
                lives.len() != 1 || lives.contains(&None)
            }) {
                Some("half_live")
            } else {
                None
            };
            match refusal {
                None => {
                    closed.insert(group.clone());
                }
                Some(why) => {
                    self.groups_refused.insert(group.clone(), why.to_owned());
                }
            }
        }
        self.groups_closed.extend(closed.iter().cloned());
        closed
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
                if check.fleet && !check.arms.is_empty() {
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
                                    check.fleet
                                        && !check.incomplete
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

    /// Every requested name needs evidence from each command, including
    /// unrelated TUs. A head-neutral answer that rests on A7 products closes
    /// only when they are all on the closed product allowlist.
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

    /// A7 closure: a product is allowed only when Kiln's `macro_name_status`
    /// answered `Absent` in every command, including commands that never
    /// enter the cut's file. One command without that answer (a definition,
    /// an undefinition, a test, a command-line or platform name, or no
    /// complete answer) refuses it for the whole database.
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
        let mut fields = vec![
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
            ("a8", self.a8_json()),
        ];
        // Without A7 the summary keeps its earlier shape.
        if self.a7_requested {
            fields.push(("a7", self.a7_json()));
        }
        json_obj(fields)
    }

    /// The summary's `assumptions.a7`: Kiln's paste-product receipts and
    /// their closure over the database.
    fn a7_json(&self) -> Value {
        use super::json_obj;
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
                Value::Array(self.allowed_products.iter().cloned().map(Value::Str).collect()),
            ),
            ("refused", refusals_json(&self.refused_products)),
            ("absence_waivers", waivers_json(&self.product_waivers)),
        ])
    }

    /// The summary's `assumptions.a8`: the closure of Kiln's observed-unit
    /// scope over the database.
    fn a8_json(&self) -> Value {
        use super::{json_obj, json_u64};
        json_obj(vec![
            ("requested", Value::Bool(self.requested)),
            ("enabled", Value::Bool(self.enabled)),
            ("closed_cuts", json_u64(self.observed_closed.len() as u64)),
            (
                "refused",
                Value::Array(
                    self.observed_refused
                        .iter()
                        .map(|(cut, (observer, reason))| {
                            json_obj(vec![
                                (
                                    "file",
                                    Value::Str(String::from_utf8_lossy(&cut.path).into_owned()),
                                ),
                                ("offset", json_u64(u64::from(cut.offset))),
                                (
                                    "observer",
                                    observer.map_or(Value::Null, |id| Value::Str(id.to_string())),
                                ),
                                ("reason", Value::Str(reason.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("closed_groups", json_u64(self.groups_closed.len() as u64)),
            (
                "refused_groups",
                Value::Array(
                    self.groups_refused.values().map(|reason| Value::Str(reason.clone())).collect(),
                ),
            ),
            ("records", json_u64(self.hazards.len() as u64)),
            ("record_bytes", json_u64(self.hazards.keys().map(|record| record.len() as u64).sum())),
            (
                "records_omitted",
                json_u64(self.hazards.len().saturating_sub(SUMMARY_HAZARDS) as u64),
            ),
            ("hazards", Value::Array(self.summary_hazards())),
        ])
    }

    /// At most [`SUMMARY_HAZARDS`] records, those read by the most commands
    /// first; the store's `placement-hazards.N` has them all.
    fn summary_hazards(&self) -> Vec<Value> {
        use super::{json_obj, json_u64};
        let mut listed: Vec<_> = self.hazards.iter().collect();
        listed.sort_by(|(a, x), (b, y)| {
            (y.commands, y.cuts.len()).cmp(&(x.commands, x.cuts.len())).then_with(|| a.cmp(b))
        });
        listed
            .into_iter()
            .take(SUMMARY_HAZARDS)
            .map(|(record, total)| {
                json_obj(vec![
                    ("record", Value::Str(record.clone())),
                    ("cuts", json_u64(total.cuts.len() as u64)),
                    ("commands", json_u64(total.commands)),
                    ("instances", json_u64(total.instances)),
                ])
            })
            .collect()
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

    /// One finding read by many commands is one record: the records, their
    /// bytes and the summary grow with the findings, not with the commands
    /// (only the instance lines of the store file name each command).
    #[test]
    fn hazard_records_grow_with_findings_not_commands() {
        let dir = crate::case_scratch::Scratch::in_test_root_or_temp("wp256-hazards").unwrap();
        let record = |n: usize| format!("rule{n} Reason waived=A8-observed-unit at=/src/h.h:{n}");
        let totals = |commands: u8, findings: usize| {
            let observers: Vec<_> = (1..=commands).map(dummy_observer).collect();
            for observer in &observers {
                let mut evidence = Evidence::default();
                for n in 0..findings {
                    evidence.hazards.insert(
                        record(n),
                        (
                            BTreeSet::from([Digest([u8::try_from(n).unwrap(); 32])]),
                            BTreeSet::from([format!("raised=/src/u{}.cpp#0", observer.id)]),
                        ),
                    );
                }
                evidence.publish(&dir, &observer.id).unwrap();
            }
            let mut report = Report::default();
            report.total_plan_hazards(&dir, &observers).unwrap();
            let mut file = Vec::new();
            report.write_plan_hazards(&dir, &observers, &mut file).unwrap();
            let file = String::from_utf8(file).unwrap();
            let (records, instances) = file.split_once("# instances\n").unwrap();
            (report, records.to_owned(), instances.lines().count())
        };
        let (one, one_records, one_instances) = totals(1, 3);
        let (many, many_records, many_instances) = totals(40, 3);
        assert_eq!(one.plan_hazards.len(), 3);
        assert_eq!(many.plan_hazards.len(), 3);
        assert_eq!(
            one.plan_hazards.keys().collect::<Vec<_>>(),
            many.plan_hazards.keys().collect::<Vec<_>>()
        );
        assert!(
            many.plan_hazards.values().all(|total| total.commands == 40
                && total.instances == 40
                && total.cuts.len() == 1)
        );
        assert_eq!(one_records.lines().count(), many_records.lines().count());
        assert_eq!(
            one_records.replace("commands=1 instances=1", ""),
            many_records.replace("commands=40 instances=40", "")
        );
        assert_eq!((one_instances, many_instances), (3, 120));
        // The summary differs only in the counts' digits ("40" for "1", in
        // `commands` and `instances` of each of the 3 findings).
        let summary =
            |report: &Report| slip_model::json::write_pretty(&report.a8_json()).unwrap().len();
        assert_eq!(summary(&many) - summary(&one), 2 * 3);
        // The summary lists a bounded number of findings and counts the rest.
        let (wide, _, _) = totals(2, 200);
        let field = |key: &str| match wide.a8_json() {
            Value::Object(fields) => fields.into_iter().find(|(k, _)| k == key).unwrap().1,
            other => panic!("{other:?}"),
        };
        assert!(
            matches!(field("hazards"), Value::Array(listed) if listed.len() == SUMMARY_HAZARDS)
        );
        assert_eq!(field("records"), Value::Int(200));
        assert_eq!(field("records_omitted"), Value::Int(200 - 64));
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
        let allowed_names =
            Names { external: BTreeSet::from(["OK_NAME".to_owned()]), products: None };

        // Case 1: ob1 sees the arm inactive and requests it; ob2 reads the arm
        // (not in `inactive`) and certified the cut only under a refused name.
        let mut discovered = BTreeMap::new();
        let mut ev1 = Evidence::default();
        ev1.checks.insert(
            cut,
            Check {
                names: BTreeSet::new(),
                arms: BTreeSet::from([arm.clone()]),
                fleet: true,
                ..Check::default()
            },
        );
        discovered.insert(ob1.id, ev1);
        let mut ev2 = Evidence::default();
        ev2.checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["REFUSED_NAME".to_owned()]),
                fleet: true,
                ..Check::default()
            },
        );
        discovered.insert(ob2.id, ev2);

        let mut checked = BTreeMap::new();
        let mut chk1 = Evidence::default();
        chk1.inactive.insert(arm.clone());
        checked.insert(ob1.id, chk1);
        checked.insert(ob2.id, Evidence::default());

        let mut report = Report::new(MigratePlacement::MacroAndArms, true);
        let closed = report.close_arms(&discovered, &checked, &observers, &allowed_names);
        assert!(closed.is_empty(), "refused A5 name on active reader must block arm: {closed:?}");
        assert_eq!(report.refused_arms.get(&arm), Some(&ob2.id));
        assert!(report.refused_cuts.contains(&cut));

        // Case 2: ob2's own cut check has `incomplete = true` (Unknown deps).
        discovered.get_mut(&ob2.id).unwrap().checks.insert(
            cut,
            Check {
                names: BTreeSet::from(["OK_NAME".to_owned()]),
                incomplete: true,
                fleet: true,
                ..Check::default()
            },
        );
        let mut report2 = Report::new(MigratePlacement::MacroAndArms, true);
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
                fleet: true,
                ..Check::default()
            },
        );
        let mut report3 = Report::new(MigratePlacement::MacroAndArms, true);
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

        let mut report = Report::new(MigratePlacement::MacroAndArms, true);
        let allowed = report.close_names(&checked, &observers, &names, None);
        assert!(allowed.is_empty(), "missing Check shard must refuse name: {allowed:?}");
        assert_eq!(
            report.refused.get("UINT64_MAX"),
            Some(&(ob2.id, "no complete observer answer".to_owned()))
        );

        // Also when ob2's shard exists but checked a different name set -> refused.
        checked.insert(ob2.id, Evidence::default());
        let mut report2 = Report::new(MigratePlacement::MacroAndArms, true);
        let allowed2 = report2.close_names(&checked, &observers, &names, None);
        assert!(allowed2.is_empty(), "incomplete Check shard must refuse name: {allowed2:?}");
        assert_eq!(
            report2.refused.get("UINT64_MAX"),
            Some(&(ob2.id, "no complete observer answer".to_owned()))
        );
    }

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|&name| name.to_owned()).collect()
    }

    /// The check-pass evidence of a command that answered for `asked`, with
    /// Kiln's non-`Absent` answers in `refused`.
    fn product_answer(asked: &[&str], refused: &[(&str, &str)]) -> Evidence {
        Evidence {
            products: names(asked),
            product_refusals: refused
                .iter()
                .map(|&(name, reason)| (name.to_owned(), reason.to_owned()))
                .collect(),
            ..Evidence::default()
        }
    }

    /// WP-224 (a): an A7 product certifies only when every command of the
    /// database answered `Absent` for it, commands that never read the cut
    /// included. A command without an answer for the full product set (no
    /// check shard, or one that answered for other products) refuses it.
    #[test]
    fn a7_product_certifies_only_when_absent_in_every_command() {
        let observers: Vec<_> = (1..=3).map(dummy_observer).collect();
        let asked = names(&["K_PASTED", "TEST_PASTED"]);
        let mut checked: BTreeMap<_, _> = observers
            .iter()
            .map(|ob| (ob.id, product_answer(&["K_PASTED", "TEST_PASTED"], &[])))
            .collect();
        let mut report = Report::new(MigratePlacement::PasteProducts, true);
        assert_eq!(report.close_products(&checked, &observers, &asked), asked);
        assert!(report.refused_products.is_empty());

        // The third command (one that never enters the cut's file) has no
        // answer: nothing closes, and the refusal names it.
        checked.remove(&observers[2].id);
        let mut report = Report::new(MigratePlacement::PasteProducts, true);
        assert!(report.close_products(&checked, &observers, &asked).is_empty());
        assert_eq!(
            report.refused_products.get("K_PASTED"),
            Some(&(observers[2].id, "no complete observer answer".to_owned()))
        );

        // An answer for another product set is not an answer for this one.
        checked.insert(observers[2].id, product_answer(&["K_PASTED"], &[]));
        let mut report = Report::new(MigratePlacement::PasteProducts, true);
        assert!(report.close_products(&checked, &observers, &asked).is_empty());
        assert_eq!(report.refused_products.len(), 2);
    }

    /// WP-224 (b): one command whose `macro_name_status` is not `Absent`
    /// (here a definition) vetoes the product for the whole database: it
    /// leaves the allowlist, a reader's A6 cut check that rests on it does
    /// not close, and an A5 neutrality proof that rests on it is refused.
    /// The other product still closes.
    #[test]
    fn a7_one_defining_command_vetoes_the_product_database_wide() {
        let observers: Vec<_> = (1..=3).map(dummy_observer).collect();
        let asked = names(&["K_PASTED", "TEST_PASTED"]);
        let defined = "present: /src/u2.cpp:4: Defined";
        let checked: BTreeMap<_, _> = observers
            .iter()
            .map(|ob| {
                let refused: &[(&str, &str)] =
                    if ob.id == observers[1].id { &[("K_PASTED", defined)] } else { &[] };
                (ob.id, product_answer(&["K_PASTED", "TEST_PASTED"], refused))
            })
            .collect();
        let mut report = Report::new(MigratePlacement::PasteProducts, true);
        let closed = report.close_products(&checked, &observers, &asked);
        assert_eq!(closed, names(&["TEST_PASTED"]));
        assert_eq!(
            report.refused_products.get("K_PASTED"),
            Some(&(observers[1].id, defined.to_owned()))
        );

        // A reader whose cut check rests on the vetoed product does not
        // close the waived arm; one resting on the closed product does.
        let allowed = Names { external: BTreeSet::new(), products: Some(closed.clone()) };
        let arm = dummy_arm();
        let key = Digest([0x42; 32]);
        for (product, closes) in [("K_PASTED", false), ("TEST_PASTED", true)] {
            let mut discovered = BTreeMap::new();
            for ob in &observers {
                let mut ev = Evidence::default();
                ev.checks.insert(
                    key,
                    Check {
                        paste_products: names(&[product]),
                        arms: BTreeSet::from([arm.clone()]),
                        fleet: true,
                        ..Check::default()
                    },
                );
                discovered.insert(ob.id, ev);
            }
            let arm_checked: BTreeMap<_, _> =
                observers.iter().map(|ob| (ob.id, Evidence::default())).collect();
            let mut report = Report::new(MigratePlacement::PasteProducts, true);
            let cuts = report.close_arms(&discovered, &arm_checked, &observers, &allowed);
            assert_eq!(cuts.contains_key(&key), closes, "{product}");
        }

        // A head-neutral A5 answer that rests on the vetoed product.
        let external = names(&["EXPORT_MACRO"]);
        let neutral: BTreeMap<_, _> = observers
            .iter()
            .map(|ob| {
                let mut ev = Evidence { names: external.clone(), ..Evidence::default() };
                ev.neutrality_products.insert("EXPORT_MACRO".to_owned(), names(&["K_PASTED"]));
                (ob.id, ev)
            })
            .collect();
        let mut report = Report::new(MigratePlacement::PasteProducts, true);
        assert!(report.close_names(&neutral, &observers, &external, Some(&closed)).is_empty());
        let mut report = Report::new(MigratePlacement::PasteProducts, true);
        let all = names(&["K_PASTED", "TEST_PASTED"]);
        assert_eq!(report.close_names(&neutral, &observers, &external, Some(&all)), external);
    }

    /// WP-224 (c): without `--placement-paste-products` every pass asks Kiln
    /// with exactly the options it used before A7 (policy `Off`), the plan's
    /// request carries no product allowlist, and the summary has no `a7`
    /// section.
    #[test]
    fn a7_off_keeps_the_earlier_options_and_summary() {
        let external = names(&["UINT64_MAX"]);
        let off = Names { external: external.clone(), products: None };
        let a5 = || PlacementOptions::with_a5_allowlist(external.iter().cloned());
        assert_eq!(
            Pass::Discover { a7: false }.options(),
            PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true)
        );
        assert_eq!(
            Pass::Rediscover(off.clone()).options(),
            a5().with_a6_observed_configurations(true)
        );
        assert_eq!(
            Pass::Plan(off.clone(), Closed::default()).options(),
            a5().with_a6_observed_configurations(false)
        );
        assert_eq!(
            Pass::Check(off.clone(), BTreeSet::new(), BTreeSet::new()).options(),
            PlacementOptions::off()
        );
        assert_ne!(Pass::Discover { a7: true }.options(), Pass::Discover { a7: false }.options());
        assert_ne!(
            Pass::Plan(Names { products: Some(BTreeSet::new()), ..off.clone() }, Closed::default())
                .options(),
            Pass::Plan(off, Closed::default()).options()
        );

        let keys = |mode| match Report::new(mode, true).json() {
            Value::Object(fields) => fields.into_iter().map(|(key, _)| key).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        assert_eq!(keys(MigratePlacement::Strict), ["a5", "a6", "a8"]);
        assert_eq!(keys(MigratePlacement::MacroAndArms), ["a5", "a6", "a8"]);
        assert_eq!(keys(MigratePlacement::PasteProducts), ["a5", "a6", "a8", "a7"]);
    }

    fn witness(names: &[&str]) -> Witness {
        Witness {
            len: 100,
            hash: 7,
            offset: 40,
            openings: names
                .iter()
                .enumerate()
                .map(|(i, name)| WitnessOpening {
                    head: u32::try_from(i).unwrap() * 10,
                    brace: u32::try_from(i).unwrap() * 10 + 8,
                    name: Some((*name).to_owned()),
                    inline: false,
                })
                .collect(),
        }
    }

    fn cut(offset: u32) -> Cut {
        Cut { path: b"/src/h.h".to_vec(), content: Digest([1; 32]), offset }
    }

    /// Kiln's answer for a file entered once, live there when `live`.
    fn read(live: u32) -> Liveness {
        Liveness::Read { len: 100, hash: 7, live: vec![live != 0] }
    }

    /// One A8 candidate cut, two commands. `admitted[i]` is the witness
    /// command `i` admitted the cut with in discovery, `liveness[i]` its
    /// Kiln liveness answer in the check pass (`None`: no check shard).
    fn close_one(
        admitted: [Option<Witness>; 2],
        liveness: [Option<Liveness>; 2],
    ) -> (BTreeMap<Digest, Witness>, Report) {
        let observers = [dummy_observer(1), dummy_observer(2)];
        let at = cut(40);
        let key = at.key();
        let mut discovered = BTreeMap::new();
        let mut checked = BTreeMap::new();
        for ((observer, witness), live) in observers.iter().zip(admitted).zip(liveness) {
            let mut proof = Evidence::default();
            proof.checks.insert(
                key,
                Check {
                    cut: Some(at.clone()),
                    witnesses: witness.into_iter().collect(),
                    ..Check::default()
                },
            );
            discovered.insert(observer.id, proof);
            if let Some(live) = live {
                let mut proof = Evidence::default();
                proof.liveness.insert(at.clone(), live);
                checked.insert(observer.id, proof);
            }
        }
        let cuts = BTreeMap::from([(key, at)]);
        let mut report = Report::new(MigratePlacement::MacroAndArms, true);
        let closed = report.close_observed(&discovered, &checked, &observers, &cuts);
        (closed, report)
    }

    fn refusal(report: &Report) -> Option<&str> {
        report.observed_refused.get(&cut(40)).map(|(_, why)| why.as_str())
    }

    /// The main gain: the command that did not admit the cut has the
    /// position dead, so it carries no obligation (C3), and the cut closes
    /// on the live command's witness.
    #[test]
    fn close_observed_skips_a_command_with_the_position_dead() {
        let w = witness(&["legacy"]);
        let (closed, report) = close_one([Some(w.clone()), None], [Some(read(1)), Some(read(0))]);
        assert_eq!(closed.get(&cut(40).key()), Some(&w), "{:?}", report.observed_refused);
        let (closed, _) =
            close_one([Some(w.clone()), None], [Some(read(1)), Some(Liveness::Unread)]);
        assert_eq!(closed.get(&cut(40).key()), Some(&w));
    }

    /// C2: a missing or failed liveness answer never counts as "not live".
    #[test]
    fn close_observed_refuses_without_every_answer() {
        let w = witness(&["legacy"]);
        let (closed, report) = close_one([Some(w.clone()), None], [Some(read(1)), None]);
        assert!(closed.is_empty());
        assert_eq!(refusal(&report), Some("no_answer"));
        let unknown = Liveness::Unknown("record_gap".to_owned());
        let (closed, report) = close_one([Some(w), None], [Some(read(1)), Some(unknown)]);
        assert!(closed.is_empty());
        assert_eq!(refusal(&report), Some("no_answer:record_gap"));
    }

    /// C4: every live command admits, with one witness and the witness's
    /// file content.
    #[test]
    fn close_observed_refuses_unequal_or_missing_live_admissions() {
        let w = witness(&["legacy"]);
        let other = witness(&["outer", "legacy"]);
        let (closed, report) =
            close_one([Some(w.clone()), Some(other)], [Some(read(1)), Some(read(1))]);
        assert!(closed.is_empty());
        assert_eq!(refusal(&report), Some("witness_mismatch"));
        let (closed, report) = close_one([Some(w.clone()), None], [Some(read(1)), Some(read(1))]);
        assert!(closed.is_empty());
        assert_eq!(refusal(&report), Some("refused_live"));
        let changed = Liveness::Read { len: 100, hash: 8, live: vec![false] };
        let (closed, report) = close_one([Some(w.clone()), None], [Some(read(1)), Some(changed)]);
        assert!(closed.is_empty());
        assert_eq!(refusal(&report), Some("content_mismatch"));
        let (closed, report) =
            close_one([Some(w.clone()), Some(w)], [Some(read(1)), Some(read(0))]);
        assert!(closed.is_empty());
        assert_eq!(refusal(&report), Some("admitted_not_live"));
    }

    /// C5: a wrap's cuts close together, and only when every command has all
    /// of them live or none.
    #[test]
    fn close_groups_refuses_a_half_live_wrap() {
        let observers = [dummy_observer(1), dummy_observer(2)];
        let (lo, hi) = (cut(40), cut(80));
        let group = Group::from([lo.key(), hi.key()]);
        let cuts = BTreeMap::from([(lo.key(), lo.clone()), (hi.key(), hi.clone())]);
        let mut first = Evidence::default();
        first.groups.insert(group.clone());
        let discovered = BTreeMap::from([(observers[0].id, first)]);
        let observed =
            BTreeMap::from([(lo.key(), witness(&["legacy"])), (hi.key(), witness(&["legacy"]))]);
        let checked_with = |second: [Liveness; 2]| {
            let mut one = Evidence::default();
            one.liveness.insert(lo.clone(), read(1));
            one.liveness.insert(hi.clone(), read(1));
            let mut two = Evidence::default();
            let [a, b] = second;
            two.liveness.insert(lo.clone(), a);
            two.liveness.insert(hi.clone(), b);
            BTreeMap::from([(observers[0].id, one), (observers[1].id, two)])
        };

        let mut report = Report::new(MigratePlacement::MacroAndArms, true);
        let checked = checked_with([read(0), read(0)]);
        let closed = report.close_groups(&discovered, &checked, &observers, &cuts, &observed);
        assert!(closed.contains(&group), "{:?}", report.groups_refused);

        let mut report = Report::new(MigratePlacement::MacroAndArms, true);
        let checked = checked_with([read(1), read(0)]);
        let closed = report.close_groups(&discovered, &checked, &observers, &cuts, &observed);
        assert!(closed.is_empty());
        assert_eq!(report.groups_refused.get(&group).map(String::as_str), Some("half_live"));

        // The file is entered twice: each cut is live in one entry. A count
        // of live entries cannot tell this from a whole wrap live in both.
        let mut report = Report::new(MigratePlacement::MacroAndArms, true);
        let twice = |live: [bool; 2]| Liveness::Read { len: 100, hash: 7, live: live.to_vec() };
        let checked = checked_with([twice([true, false]), twice([false, true])]);
        let closed = report.close_groups(&discovered, &checked, &observers, &cuts, &observed);
        assert!(closed.is_empty());
        assert_eq!(report.groups_refused.get(&group).map(String::as_str), Some("half_live"));

        let mut report = Report::new(MigratePlacement::MacroAndArms, true);
        let partial = BTreeMap::from([(lo.key(), witness(&["legacy"]))]);
        let checked = checked_with([read(1), read(1)]);
        let closed = report.close_groups(&discovered, &checked, &observers, &cuts, &partial);
        assert!(closed.is_empty());
        assert_eq!(report.groups_refused.get(&group).map(String::as_str), Some("cut_not_closed"));
    }
}
