//! Closes Kiln's placement assumptions over an entire migration plan.
//! Provisional maps discover names. They are never reduced to an edit set.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use slip_exec::progress;
use slip_kiln::Unit;
use slip_kiln::observed_arms::{self, Arm, ArmKind};
use slip_kiln::openings::{ExternalMacroNeutrality, PlacementAssumptions, PlacementOptions};
use slip_kiln::placement_checks::{
    Allowlist, Check, Checks, Closed, Cut, Group, Hazards, Liveness, Policy, Witness,
    WitnessOpening,
};
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Digest, FileRef, Observer};

use crate::commands::Failure;

pub(crate) mod excluded;

#[derive(Clone, Debug)]
pub(crate) enum Pass {
    Preprocess,
    Discover,
    Rediscover(BTreeSet<String>),
    /// The A5 names, A6 arms and A8 cuts every command answers for.
    Check(BTreeSet<String>, BTreeSet<Arm>, BTreeSet<Cut>),
    Plan(BTreeSet<String>, Closed),
}

impl Pass {
    pub(crate) fn options(&self) -> PlacementOptions {
        match self {
            Self::Discover => {
                PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true)
            }
            Self::Rediscover(names) => PlacementOptions::with_a5_allowlist(names.iter().cloned())
                .with_a6_observed_configurations(true),
            Self::Check(..) | Self::Preprocess => PlacementOptions::off(),
            Self::Plan(names, closed) => PlacementOptions::with_a5_allowlist(names.iter().cloned())
                .with_a6_observed_configurations(!closed.arms.is_empty()),
        }
    }

    pub(crate) fn policy(&self) -> Option<Policy<'_>> {
        match self {
            Self::Discover | Self::Rediscover(_) => Some(Policy::Discover),
            // A policy also turns on Kiln's observed-unit answers (A8) for
            // direct cuts. They stay out of `options`, which requalification
            // sessions receive too: a session must not certify on A8 before
            // the database closes what it observed.
            Self::Plan(_, closed) if !closed.is_empty() || !closed.withheld_files.is_empty() => {
                Some(Policy::Checked(closed))
            }
            Self::Check(..) | Self::Plan(..) | Self::Preprocess => None,
        }
    }

    pub(crate) fn discovering(&self) -> bool {
        matches!(self, Self::Discover | Self::Rediscover(_))
    }

    fn write(&self, dir: &Path) -> Result<(), Failure> {
        let mut enc = Encoder::new();
        match self {
            Self::Preprocess => {
                enc.u8(4);
            }
            Self::Discover => {
                enc.u8(0);
            }
            Self::Rediscover(names) => {
                enc.u8(3);
                encode_names(&mut enc, names);
            }
            Self::Check(names, arms, cuts) => {
                enc.u8(1);
                encode_names(&mut enc, names);
                encode_arms(&mut enc, arms);
                enc.count(cuts.len());
                for cut in cuts {
                    encode_cut(&mut enc, cut);
                }
            }
            Self::Plan(names, closed) => {
                enc.u8(2);
                encode_names(&mut enc, names);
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
                enc.count(closed.withheld_files.len());
                for path in &closed.withheld_files {
                    enc.bytes(path);
                }
            }
        }
        publish_file(dir, "placement-request", enc.into_bytes()).map_err(Failure::Input)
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
            1 => {
                let names = decode_names(&mut dec)?;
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
                let names = decode_names(&mut dec)?;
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
                for _ in 0..decode(dec.count())? {
                    closed.withheld_files.insert(decode(dec.bytes())?.to_vec());
                }
                Self::Plan(names, closed)
            }
            3 => Self::Rediscover(decode_names(&mut dec)?),
            4 => Self::Preprocess,
            _ => return Err("invalid placement pass".to_owned()),
        };
        dec.finish().map_err(|err| err.to_string())?;
        Ok(Some(pass))
    }

    pub(crate) fn evidence(&self, unit: &Unit<'_>) -> Evidence {
        let input = input_digest(unit.inputs());
        match self {
            Self::Preprocess => unreachable!("excluded readers have no semantic evidence"),
            Self::Discover | Self::Rediscover(_) => {
                let discovery = unit.take_placement_discovery();
                Evidence {
                    names: discovery.names,
                    unknown: discovery.unknown,
                    checks: discovery.checks,
                    groups: discovery.groups,
                    input,
                    ..Evidence::default()
                }
            }
            Self::Check(names, _, _) | Self::Plan(names, _) => {
                let mut evidence = Evidence { names: names.clone(), input, ..Evidence::default() };
                if let Self::Check(_, arms, cuts) = self {
                    evidence.inactive = observed_arms::inactive(unit, arms);
                    evidence.liveness =
                        Answers::of(cuts, |cut| slip_kiln::placement_checks::liveness(unit, cut));
                } else {
                    evidence.hazards = unit.take_placement_discovery().hazards;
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
    /// Discovery: the multi-cut edits (rule C5).
    groups: BTreeSet<Group>,
    /// Check: Kiln's liveness of each requested A8 cut.
    liveness: Answers,
    /// Plan: the waived step-7 findings of admitted A8 answers, by the keys
    /// that carry them, with this command's instances. Published in a shard
    /// of its own (`{observer}.hazards`) that the report reads one command
    /// at a time, never with the rest of the evidence.
    hazards: Hazards,
}

/// The form of a `{observer}.placement` file. It is the first value in it. The
/// form before had none and began with the names: this value would be a name
/// there that is no identifier.
const EVIDENCE_FORM: &[u8] = b"slip.placement.v2";

/// One command's answers about the cuts that a check asks every command
/// about. Most commands do not read the file of most cuts, so that answer
/// ([`Liveness::Unread`]) is not kept: with `asked` cuts all answered, a cut
/// without an answer here is one whose file the command does not read.
#[derive(Debug, Default)]
struct Answers {
    /// The cuts that the command answered, the ones not read among them.
    asked: u64,
    /// Every answer but [`Liveness::Unread`].
    said: BTreeMap<Cut, Liveness>,
    /// The command answered fewer cuts than it was asked about, so a cut
    /// without an answer has none ([`Answers::expect`]).
    partial: bool,
}

impl Answers {
    fn of(cuts: &BTreeSet<Cut>, mut answer: impl FnMut(&Cut) -> Liveness) -> Self {
        let mut answers = Self::default();
        for cut in cuts {
            answers.asked += 1;
            let live = answer(cut);
            if live != Liveness::Unread {
                answers.said.insert(cut.clone(), live);
            }
        }
        answers
    }

    /// The check asked about `asked` cuts, whatever the file says.
    fn expect(&mut self, asked: usize) {
        self.partial |= self.asked != asked as u64;
    }

    /// Takes the answers of a further check, about other cuts.
    fn extend(&mut self, more: Self) {
        self.asked = self.asked.saturating_add(more.asked);
        self.said.extend(more.said);
        self.partial |= more.partial;
    }

    /// The answer about a cut that the check asked about; `None`: there is none.
    fn get(&self, cut: &Cut) -> Option<&Liveness> {
        self.said.get(cut).or((!self.partial).then_some(&Liveness::Unread))
    }

    /// About how many bytes the answers take.
    fn held_bytes(&self) -> usize {
        let one = |(cut, live): (&Cut, &Liveness)| {
            size_of::<(Cut, Liveness)>()
                + cut.path.len()
                + match live {
                    Liveness::Unread => 0,
                    Liveness::Read { live, .. } => live.len(),
                    Liveness::Unknown(why) => why.len(),
                }
        };
        self.said.iter().map(one).sum()
    }
}

/// The commands whose answers can decide a cut, as positions in the list of
/// observers. Every other command answered all cuts and does not read the
/// cut's file.
struct Readers<'a> {
    /// By file, the commands with an answer about one of its cuts, in order.
    files: BTreeMap<&'a [u8], Vec<usize>>,
    /// The commands that did not answer every cut.
    partial: Vec<usize>,
}

impl<'a> Readers<'a> {
    fn new(checked: &'a BTreeMap<Digest, Evidence>, observers: &[Observer]) -> Self {
        let mut readers = Self { files: BTreeMap::new(), partial: Vec::new() };
        for (at, observer) in observers.iter().enumerate() {
            let Some(proof) = checked.get(&observer.id) else {
                readers.partial.push(at);
                continue;
            };
            if proof.liveness.partial {
                readers.partial.push(at);
            }
            // The cuts of one file are neighbours in the map.
            let mut last = None;
            for cut in proof.liveness.said.keys() {
                if last != Some(&cut.path) {
                    last = Some(&cut.path);
                    readers.files.entry(&cut.path).or_default().push(at);
                }
            }
        }
        readers
    }

    /// The commands to ask about `cuts`, in the order of the observers.
    fn of<'c>(&self, cuts: impl Iterator<Item = &'c Cut>) -> BTreeSet<usize> {
        let mut found: BTreeSet<usize> = self.partial.iter().copied().collect();
        for cut in cuts {
            found.extend(self.files.get(cut.path.as_slice()).into_iter().flatten());
        }
        found
    }
}

impl Evidence {
    pub(crate) fn publish(&self, dir: &Path, observer: &Digest) -> Result<(), String> {
        let mut enc = Encoder::new();
        enc.bytes(EVIDENCE_FORM);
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
        // More cuts can be asked about than there are bytes left, so the
        // number is no count of what follows.
        enc.uv(self.liveness.asked);
        enc.count(self.liveness.said.len());
        for (cut, live) in &self.liveness.said {
            encode_cut(&mut enc, cut);
            encode_liveness(&mut enc, live);
        }
        publish_file(dir, &format!("{observer}.placement"), enc.into_bytes())?;
        if self.hazards.is_empty() {
            return Ok(());
        }
        publish_file(dir, &format!("{observer}.hazards"), encode_hazards(&self.hazards))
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
            if dec.bytes().ok() != Some(EVIDENCE_FORM) {
                return Err("placement evidence of another form".to_owned());
            }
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
                let fleet = decode(dec.bool())?;
                let cut = if decode(dec.bool())? { Some(decode_cut(&mut dec)?) } else { None };
                if cut.as_ref().is_some_and(|cut| cut.key() != key) {
                    return Err("placement cut does not match its key".to_owned());
                }
                let mut witnesses = BTreeSet::new();
                for _ in 0..decode(dec.count())? {
                    witnesses.insert(decode_witness(&mut dec)?);
                }
                let check = Check { names, arms, incomplete, fleet, cut, witnesses };
                if checks.insert(key, check).is_some() {
                    return Err("duplicate placement observation".to_owned());
                }
            }
            let groups = decode_groups(&mut dec)?;
            let mut liveness = Answers { asked: decode(dec.uv())?, ..Answers::default() };
            for _ in 0..decode(dec.count())? {
                let cut = decode_cut(&mut dec)?;
                let live = decode_liveness(&mut dec)?;
                if liveness.said.insert(cut, live).is_some() {
                    return Err("duplicate placement liveness".to_owned());
                }
            }
            if liveness.said.len() as u64 > liveness.asked {
                return Err("more placement answers than cuts".to_owned());
            }
            decode(dec.finish())?;
            Ok(Self {
                names,
                unknown,
                refused,
                checks,
                inactive,
                macro_waivers,
                input,
                groups,
                liveness,
                hazards: Hazards::new(),
            })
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

fn encode_cut(enc: &mut Encoder, cut: &Cut) {
    enc.bytes(&cut.path);
    enc.digest(&cut.content);
    enc.uv(u64::from(cut.offset));
}

fn encode_liveness(enc: &mut Encoder, live: &Liveness) {
    match live {
        // `Answers` counts it and holds none; the reader refuses it.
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

pub(crate) fn publish_file(dir: &Path, name: &str, bytes: Vec<u8>) -> Result<(), String> {
    let path = dir.join(name);
    // test-scratch: one case owner: the CLI test supplies a private output tree.
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    fs::write(&tmp, bytes).map_err(|err| format!("{}: {err}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|err| format!("{}: {err}", path.display()))
}

/// The first field of a `{observer}.hazards` shard, and the version of its
/// form. A shard of the form before (version 1) had neither: it began with
/// the count of its records, and wrote a record's keys out in full.
const HAZARDS_KIND: &str = "slip placement hazards";
const HAZARDS_VERSION: u64 = 2;

/// One command's waived findings: each key once, in order, then the records
/// with the positions of their keys in that table.
fn encode_hazards(hazards: &Hazards) -> Vec<u8> {
    let keys: BTreeSet<&Digest> = hazards.values().flat_map(|(keys, _)| keys).collect();
    let mut enc = Encoder::new();
    enc.str(HAZARDS_KIND);
    enc.uv(HAZARDS_VERSION);
    enc.count(keys.len());
    let mut position = BTreeMap::new();
    for (n, key) in keys.into_iter().enumerate() {
        enc.digest(key);
        position.insert(key, n as u64);
    }
    enc.count(hazards.len());
    for (record, (keys, instances)) in hazards {
        enc.str(record);
        enc.count(keys.len());
        for key in keys {
            enc.uv(position[key]);
        }
        enc.count(instances.len());
        for instance in instances {
            enc.str(instance);
        }
    }
    enc.into_bytes()
}

/// Reads a shard of [`encode_hazards`] in one pass and holds none of it:
/// `table` gets its keys, `each` every record with the positions of its keys
/// in that table (ascending, all inside it) and its instances.
fn decode_hazards<'a>(
    bytes: &'a [u8],
    table: impl FnOnce(&[Digest]) -> Result<(), String>,
    mut each: impl FnMut(&'a str, &[u32], &[&'a str]) -> Result<(), String>,
) -> Result<(), String> {
    let mut dec = Decoder::new(bytes);
    if !matches!(dec.str(), Ok(HAZARDS_KIND)) {
        return Err("not a placement hazard shard of this version of slip".to_owned());
    }
    let version = decode(dec.uv())?;
    if version != HAZARDS_VERSION {
        return Err(format!("placement hazard shard of version {version}, not {HAZARDS_VERSION}"));
    }
    let invalid = || "invalid placement hazard records".to_owned();
    let mut keys = Vec::new();
    for _ in 0..decode(dec.count())? {
        let key = decode(dec.digest())?;
        if keys.last().is_some_and(|last| *last >= key) {
            return Err(invalid());
        }
        keys.push(key);
    }
    table(&keys)?;
    let mut before: Option<&str> = None;
    let (mut positions, mut instances) = (Vec::new(), Vec::new());
    for _ in 0..decode(dec.count())? {
        let record = decode(dec.str())?;
        positions.clear();
        for _ in 0..decode(dec.count())? {
            let position = decode(dec.uv())?;
            let known = u32::try_from(position).ok().filter(|n| (*n as usize) < keys.len());
            let Some(n) = known else {
                return Err(format!(
                    "placement hazard key {position} is outside the table of {}",
                    keys.len()
                ));
            };
            if positions.last().is_some_and(|last| *last >= n) {
                return Err(invalid());
            }
            positions.push(n);
        }
        instances.clear();
        for _ in 0..decode(dec.count())? {
            let instance = decode(dec.str())?;
            if instances.last().is_some_and(|last| *last >= instance) {
                return Err(invalid());
            }
            instances.push(instance);
        }
        if positions.is_empty() || before.is_some_and(|before| before >= record) {
            return Err(invalid());
        }
        before = Some(record);
        each(record, &positions, &instances)?;
    }
    decode(dec.finish())
}

/// A waived finding over the database: the cuts that carry it, as ascending
/// numbers of [`Report::hazard_keys`], and the number of commands and of
/// their instances that read it. Its size does not grow with the commands.
/// A copy of the report (a proposed plan keeps one) shares the cuts.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct HazardTotal {
    cuts: Arc<[u32]>,
    commands: u64,
    instances: u64,
}

impl HazardTotal {
    /// Adds the cuts of `more`, which ascends.
    fn carry(&mut self, more: &[u32]) {
        let mut held = self.cuts.iter().peekable();
        let missing = more
            .iter()
            .filter(|cut| {
                while held.next_if(|have| have < cut).is_some() {}
                held.peek() != Some(cut)
            })
            .count();
        if missing == 0 {
            return;
        }
        let mut joined = Vec::with_capacity(self.cuts.len() + missing);
        let (mut a, mut b) = (&*self.cuts, more);
        while let ([x, ..], [y, ..]) = (a, b) {
            joined.push(*x.min(y));
            a = &a[usize::from(x <= y)..];
            b = &b[usize::from(y <= x)..];
        }
        joined.extend_from_slice(a);
        joined.extend_from_slice(b);
        self.cuts = joined.into();
    }
}

/// A finding of the last checked plan: the counts of its line in
/// `placement-hazards.N`, and the number its instances have in the round's
/// [`INSTANCES`] file.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct PlanHazard {
    number: u32,
    cuts: u64,
    commands: u64,
    instances: u64,
}

/// Every command's instances in its waived findings, in the order of the
/// commands and of the records, kept beside the shards while they are read:
/// the line of a finding is known only after the last shard. One frame for
/// each command: its length, then the command, and for each finding its
/// number and the instances.
const INSTANCES: &str = "placement-instances";

/// What reading a round's shards took (the line of the run's log).
#[derive(Debug, Default, Clone)]
struct HazardCost {
    shards: u64,
    bytes: u64,
    /// The cuts of the round's findings, one for each finding that has it.
    carried: u64,
    /// The different ones among them.
    distinct: u64,
    time: Duration,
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

/// Says in the log how many answers the check gave and how many are held
/// (`spec/landed/migrate/WP-1026.md`). For the harness only.
fn note_answers(cuts: usize, checked: &BTreeMap<Digest, Evidence>, closing: Duration) {
    if slip_refactor::relocate::harness::require_harness_gate().is_err() {
        return;
    }
    progress::note(|| answers_line(cuts, checked, closing));
}

/// The text of [`note_answers`].
fn answers_line(cuts: usize, checked: &BTreeMap<Digest, Evidence>, closing: Duration) -> String {
    let answers = || checked.values().map(|proof| &proof.liveness);
    let received = answers().fold(0u64, |sum, of| sum.saturating_add(of.asked));
    let held: u64 = answers().map(|of| of.said.len() as u64).sum();
    format!(
        "check: {cuts} cuts asked, {} units, {received} answers received, {held} held, \
         {} not read, {} bytes held, close_observed {:.3} s",
        checked.len(),
        received.saturating_sub(held),
        answers().map(Answers::held_bytes).sum::<usize>(),
        closing.as_secs_f64(),
    )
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
/// on one that rests on A5 or A6 assumptions; and every other cut of an edit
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
            let assumed = check.incomplete || !check.arms.is_empty() || !check.names.is_empty();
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
    names: BTreeSet<String>,
    macro_waivers: MacroWaivers,
    closed: Closed,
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

pub(crate) use excluded::ExcludedEvidence;

/// A complete reader closes the population but cannot license assumptions
/// on the files and macros it reads. An unknown reader disables them all.
pub(crate) fn excluded_entry_makes_population_incomplete(
    _entry: &slip_model::Excluded,
    evidence: &ExcludedEvidence,
) -> bool {
    match evidence {
        ExcludedEvidence::None | ExcludedEvidence::Incomplete(_) | ExcludedEvidence::Refused(_) => {
            true
        }
        ExcludedEvidence::Complete { .. } => false,
    }
}

/// One cause that disabled requested placement assumptions (`spec/migrate.md`
/// §9.2, WP-481).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DisabledCause {
    pub(crate) kind: &'static str,
    pub(crate) path: String,
    pub(crate) reason: String,
}

/// Result of checking whether a run's placement population is complete
/// (`spec/migrate.md` §9.2, WP-481).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PopulationCheck {
    pub(crate) complete: bool,
    pub(crate) excluded_count: usize,
    pub(crate) unselected_count: usize,
    pub(crate) failed_count: usize,
    pub(crate) not_closed_world: bool,
    pub(crate) no_observers: bool,
    pub(crate) disabled_by: Vec<DisabledCause>,
    entries: Vec<(String, ExcludedEvidence)>,
    withheld_files: BTreeSet<Vec<u8>>,
    withheld_macros: BTreeSet<String>,
}

/// Evaluates whether the placement population is complete and collects every
/// disabling cause by name (`spec/migrate.md` §9.2, WP-481).
///
/// This is the single caller of [`excluded_entry_makes_population_incomplete`].
pub(crate) fn evaluate_population(
    plan: &slip_model::Plan,
    selected_count: usize,
    round0_statuses: &[(&[u8], slip_model::Status)],
    evidence_for: impl Fn(&slip_model::Excluded) -> ExcludedEvidence,
) -> PopulationCheck {
    let mut check = PopulationCheck::default();
    if !plan.closed_world {
        check.not_closed_world = true;
        check.disabled_by.push(DisabledCause {
            kind: "not_closed_world",
            path: String::new(),
            reason: "plan is not closed-world".to_owned(),
        });
    }
    if plan.observers.is_empty() {
        check.no_observers = true;
        check.disabled_by.push(DisabledCause {
            kind: "no_observers",
            path: String::new(),
            reason: "plan has no observers".to_owned(),
        });
    }
    for entry in &plan.excluded {
        let evidence = evidence_for(entry);
        if let ExcludedEvidence::Complete { files, macros, .. } = &evidence {
            check.withheld_files.extend(files.iter().cloned());
            check.withheld_macros.extend(macros.iter().map(|(name, _)| name.clone()));
        }
        check.entries.push((String::from_utf8_lossy(&entry.file).into_owned(), evidence.clone()));
        if excluded_entry_makes_population_incomplete(entry, &evidence) {
            check.excluded_count += 1;
            check.disabled_by.push(DisabledCause {
                kind: "excluded",
                path: String::from_utf8_lossy(&entry.file).into_owned(),
                reason: format_excluded_reason(entry),
            });
        }
    }
    if selected_count < plan.observers.len() {
        let unselected = plan.observers.len() - selected_count;
        check.unselected_count = unselected;
        check.disabled_by.push(DisabledCause {
            kind: "unselected",
            path: String::new(),
            reason: format!("{unselected} observer(s) not selected"),
        });
    }
    for &(main_path, status) in round0_statuses {
        if status != slip_model::Status::Ok {
            check.failed_count += 1;
            check.disabled_by.push(DisabledCause {
                kind: "round0_failed",
                path: String::from_utf8_lossy(main_path).into_owned(),
                reason: format!("round-0 survey {}", status.name()),
            });
        }
    }
    check.entries.sort();
    check
        .disabled_by
        .sort_by(|a, b| (&a.kind, &a.path, &a.reason).cmp(&(&b.kind, &b.path, &b.reason)));
    check.complete = check.disabled_by.is_empty();
    check
}

fn format_excluded_reason(entry: &slip_model::Excluded) -> String {
    let label = match entry.reason {
        slip_model::Reason::NotACompile => "not_a_compile",
        slip_model::Reason::MalformedEntry => "malformed_entry",
        slip_model::Reason::UnsupportedCompiler => "unsupported_compiler",
        slip_model::Reason::UnsupportedLanguage => "unsupported_language",
        slip_model::Reason::UnsupportedFlag => "unsupported_flag",
        slip_model::Reason::MissingFile => "missing_file",
    };
    if entry.detail.is_empty() { label.to_owned() } else { format!("{label}: {}", entry.detail) }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Report {
    requested: bool,
    enabled: bool,
    population: PopulationCheck,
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
    hazards: BTreeMap<Arc<str>, HazardTotal>,
    /// The counts for the last checked plan only (`placement-hazards.N`).
    plan_hazards: BTreeMap<Arc<str>, PlanHazard>,
    /// The keys of the cuts in `hazards`, each once, with its number there.
    hazard_keys: BTreeMap<Digest, u32>,
    hazard_cost: HazardCost,
    /// The cuts that the last check asked every command about, those of the
    /// second check included (the count line of `note_answers`).
    cuts_asked: usize,
}

impl Report {
    pub(super) fn write_excluded(&self, out: &mut dyn std::io::Write) {
        for (path, evidence) in &self.population.entries {
            evidence.write(path, out);
        }
    }

    pub(super) fn new(requested: bool, population: PopulationCheck) -> Self {
        let enabled = requested && population.complete;
        Self { requested, enabled, population, ..Self::default() }
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    /// Short report tag when placement assumptions were requested:
    /// count distinct withheld files and names, or the disabling causes.
    /// Returns `None` when placement assumptions were not requested.
    pub(super) fn status_tag(&self) -> Option<String> {
        if !self.requested {
            return None;
        }
        if self.enabled {
            return Some(format!(
                "assumptions=on(withheld {} files, {} macros)",
                self.population.withheld_files.len(),
                self.population.withheld_macros.len(),
            ));
        }
        let mut detail = format!(
            "{} excluded, {} unselected, {} failed",
            self.population.excluded_count,
            self.population.unselected_count,
            self.population.failed_count,
        );
        if self.population.not_closed_world {
            detail.push_str(", not_closed_world");
        }
        if self.population.no_observers {
            detail.push_str(", no_observers");
        }
        Some(format!("assumptions=off({detail})"))
    }

    /// Writes a one-time diagnostic to `err` at the point of decision whenever
    /// placement assumptions were requested and disabled. Silent when enabled
    /// or not requested.
    pub(super) fn write_disabled_notice(&self, err: &mut dyn std::io::Write) {
        if !self.requested || self.enabled {
            return;
        }
        let tag = self.status_tag().unwrap_or_else(|| "assumptions=off".to_owned());
        let _ = writeln!(
            err,
            "slip: migrate run: placement assumptions requested but disabled ({tag}):"
        );
        for cause in &self.population.disabled_by {
            if cause.path.is_empty() {
                let _ = writeln!(err, "  {}: {}", cause.kind, cause.reason);
            } else {
                let _ = writeln!(err, "  {}: {} ({})", cause.kind, cause.path, cause.reason);
            }
        }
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
        for proof in checked.values_mut() {
            proof.liveness.expect(cut_set.len());
        }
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
        let more = extra_cuts.len();
        if !extra.is_empty() || !extra_cuts.is_empty() {
            let dir = sites.join("placement-recheck");
            create(&dir, &Pass::Check(BTreeSet::new(), extra, extra_cuts))?;
            run(probe_round + 3, &dir, observers)?;
            for observer in observers {
                let mut proof = matched_evidence(&dir, observer, &checked)?;
                proof.liveness.expect(more);
                if let Some(original) = checked.get_mut(&observer.id) {
                    original.inactive.extend(proof.inactive);
                    original.liveness.extend(proof.liveness);
                }
            }
        }
        let arm_cuts = self.close_arms(&discovered, &checked, observers, &names);
        let begun = Instant::now();
        let readers = Readers::new(&checked, observers);
        let observed = self.close_observed(&discovered, &checked, observers, &cuts, &readers);
        self.cuts_asked = cut_set.len() + more;
        note_answers(self.cuts_asked, &checked, begun.elapsed());
        let groups =
            self.close_groups(&discovered, &checked, observers, &cuts, &observed, &readers);
        let closed = Closed {
            arms: arm_cuts,
            observed,
            groups,
            withheld_files: self.population.withheld_files.clone(),
        };
        if names.is_empty() && closed.is_empty() {
            return Ok(Prepared::default());
        }
        Pass::Plan(names.clone(), closed.clone()).write(sites)?;
        let macro_waivers = closed_macro_waivers(&checked, &names);
        let inputs = checked.into_iter().map(|(id, proof)| (id, proof.input)).collect();
        Ok(Prepared { names, macro_waivers, closed, inputs })
    }

    pub(super) fn validate_plan(
        &mut self,
        sites: &Path,
        observers: &[Observer],
        prepared: &Prepared,
    ) -> Result<(), Failure> {
        self.plan_hazards.clear();
        self.hazard_cost = HazardCost::default();
        if prepared.names.is_empty() && prepared.closed.is_empty() {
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
        self.closed_arms.extend(prepared.closed.arms.values().flatten().cloned());
        self.closed_cuts.extend(prepared.closed.arms.keys().copied());
        self.observed_closed.extend(prepared.closed.observed.keys().copied());
        drop(checked);
        self.total_plan_hazards(sites, observers)
    }

    /// Totals the commands' waived findings one command's shard at a time:
    /// what is held grows with the findings, not with the commands that read
    /// them (a finding is one entry however many commands read it). This is
    /// the one time in a round that a shard is read, so the instances go to
    /// [`INSTANCES`] for `write_plan_hazards`.
    fn total_plan_hazards(&mut self, sites: &Path, observers: &[Observer]) -> Result<(), Failure> {
        let start = Instant::now();
        let mut cost = HazardCost::default();
        let mut round: BTreeMap<Arc<str>, (u32, HazardTotal)> = BTreeMap::new();
        let path = sites.join(INSTANCES);
        let io = |err: std::io::Error| Failure::Input(format!("{}: {err}", path.display()));
        let mut kept = None;
        for observer in observers {
            let shard = sites.join(format!("{}.hazards", observer.id));
            let bytes = match fs::read(&shard) {
                Ok(bytes) => bytes,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => return Err(Failure::Input(format!("{}: {err}", shard.display()))),
            };
            cost.shards += 1;
            cost.bytes += bytes.len() as u64;
            let mut frame = Encoder::new();
            frame.digest(&observer.id);
            self.total_shard(&bytes, &mut round, &mut frame)
                .map_err(|err| Failure::Input(format!("{}: {err}", shard.display())))?;
            let out = match &mut kept {
                Some(out) => out,
                None => kept.insert(std::io::BufWriter::new(fs::File::create(&path).map_err(io)?)),
            };
            let frame = frame.into_bytes();
            out.write_all(&(frame.len() as u64).to_le_bytes()).map_err(io)?;
            out.write_all(&frame).map_err(io)?;
        }
        if let Some(mut out) = kept {
            out.flush().map_err(io)?;
        }
        let mut seen = vec![false; self.hazard_keys.len()];
        for (record, (number, total)) in round {
            let cuts = total.cuts.len() as u64;
            cost.carried += cuts;
            for cut in total.cuts.iter() {
                seen[*cut as usize] = true;
            }
            let HazardTotal { commands, instances, .. } = total;
            self.plan_hazards
                .insert(record.clone(), PlanHazard { number, cuts, commands, instances });
            // The first round that has a finding gives its cuts away.
            match self.hazards.entry(record) {
                Entry::Vacant(entry) => {
                    entry.insert(total);
                }
                Entry::Occupied(mut entry) => {
                    let all = entry.get_mut();
                    all.carry(&total.cuts);
                    all.commands = all.commands.max(commands);
                    all.instances = all.instances.max(instances);
                }
            }
        }
        cost.distinct = seen.into_iter().filter(|seen| *seen).count() as u64;
        cost.time = start.elapsed();
        self.hazard_cost = cost;
        Ok(())
    }

    /// Adds one command's shard to the round and its instances to `frame`.
    fn total_shard(
        &mut self,
        bytes: &[u8],
        round: &mut BTreeMap<Arc<str>, (u32, HazardTotal)>,
        frame: &mut Encoder,
    ) -> Result<(), String> {
        let (known, texts) = (&mut self.hazard_keys, &self.hazards);
        let numbers = std::cell::RefCell::new(Vec::new());
        let mut cuts = Vec::new();
        decode_hazards(
            bytes,
            |keys| {
                for key in keys {
                    let next = u32::try_from(known.len()).map_err(|err| err.to_string())?;
                    numbers.borrow_mut().push(*known.entry(*key).or_insert(next));
                }
                Ok(())
            },
            |record, positions, instances| {
                let numbers = numbers.borrow();
                cuts.clear();
                cuts.extend(positions.iter().map(|n| numbers[*n as usize]));
                cuts.sort_unstable();
                if !round.contains_key(record) {
                    let number = u32::try_from(round.len()).map_err(|err| err.to_string())?;
                    let text = texts.get_key_value(record).map(|(text, _)| text.clone());
                    let text = text.unwrap_or_else(|| Arc::from(record));
                    round.insert(text, (number, HazardTotal::default()));
                }
                if let Some((number, total)) = round.get_mut(record) {
                    total.carry(&cuts);
                    total.commands += 1;
                    total.instances += instances.len() as u64;
                    frame.uv(u64::from(*number));
                    frame.count(instances.len());
                    for instance in instances {
                        frame.str(instance);
                    }
                }
                Ok(())
            },
        )
    }

    /// Writes the last checked plan's waived step-7 findings
    /// (`placement-hazards.N`): one line per finding with the number of cuts,
    /// commands and instances that carry it, then each command's instances
    /// in its findings, streamed one command at a time from what
    /// `total_plan_hazards` kept of its shard (`record=` is the finding's
    /// line number above).
    pub(super) fn write_plan_hazards(
        &mut self,
        sites: &Path,
        out: &mut dyn std::io::Write,
    ) -> Result<(), Failure> {
        if self.plan_hazards.is_empty() {
            return Ok(());
        }
        let start = Instant::now();
        let io = |err: std::io::Error| Failure::Input(format!("placement-hazards: {err}"));
        let mut line = vec![0; self.plan_hazards.len()];
        for (n, (record, total)) in self.plan_hazards.iter().enumerate() {
            line[total.number as usize] = n + 1;
            writeln!(
                out,
                "cuts={} commands={} instances={} {record}",
                total.cuts, total.commands, total.instances
            )
            .map_err(io)?;
        }
        writeln!(out, "# instances").map_err(io)?;
        let path = sites.join(INSTANCES);
        let kept = |err: String| Failure::Input(format!("{}: {err}", path.display()));
        let mut file =
            std::io::BufReader::new(fs::File::open(&path).map_err(|err| kept(err.to_string()))?);
        let mut frame = Vec::new();
        for _ in 0..self.hazard_cost.shards {
            let mut len = [0; 8];
            file.read_exact(&mut len).map_err(|err| kept(err.to_string()))?;
            frame.clear();
            let len = u64::from_le_bytes(len);
            let read = (&mut file).take(len).read_to_end(&mut frame);
            if read.map_err(|err| kept(err.to_string()))? as u64 != len {
                return Err(kept("ends inside a command".to_owned()));
            }
            let mut dec = Decoder::new(&frame);
            let observer = decode(dec.digest()).map_err(kept)?;
            while dec.remaining() != 0 {
                let number = decode(dec.uv()).map_err(kept)?;
                let n = usize::try_from(number).ok().and_then(|number| line.get(number));
                let n = n.ok_or_else(|| kept(format!("no finding {number}")))?;
                for _ in 0..decode(dec.count()).map_err(kept)? {
                    let instance = decode(dec.str()).map_err(kept)?;
                    writeln!(out, "command={observer} record={n} {instance}").map_err(io)?;
                }
            }
        }
        self.hazard_cost.time += start.elapsed();
        Ok(())
    }

    /// The line of the run's log on the waived findings of the last checked
    /// plan; none where no command had one. `migrate run` is refused without
    /// `SLIP_HARNESS=1`, so the line is the harness's alone.
    pub(super) fn hazard_cost(&self) -> Option<String> {
        let cost = &self.hazard_cost;
        (cost.shards != 0).then(|| {
            format!(
                "slip: migrate run: waived findings: {} findings carry {} cuts, {} distinct; \
                 {} keys held; {} bytes read in {} files; {:.2} s",
                self.plan_hazards.len(),
                cost.carried,
                cost.distinct,
                self.hazard_keys.len(),
                cost.bytes,
                cost.shards,
                cost.time.as_secs_f64()
            )
        })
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
        readers: &Readers<'_>,
    ) -> BTreeMap<Digest, Witness> {
        // By cut, the witnesses of all commands, and the commands that have one.
        let mut proposed: BTreeMap<&Digest, BTreeSet<&Witness>> = BTreeMap::new();
        for (key, check) in discovered.values().flat_map(|proof| &proof.checks) {
            if cuts.contains_key(key) {
                proposed.entry(key).or_default().extend(&check.witnesses);
            }
        }
        let mut admitting: BTreeMap<&Digest, Vec<usize>> = BTreeMap::new();
        for (at, observer) in observers.iter().enumerate() {
            let proof = discovered.get(&observer.id);
            for (key, check) in proof.into_iter().flat_map(|proof| &proof.checks) {
                if !check.witnesses.is_empty() && cuts.contains_key(key) {
                    admitting.entry(key).or_default().push(at);
                }
            }
        }
        let mut closed = BTreeMap::new();
        for (key, cut) in cuts {
            let witnesses = proposed.remove(key).unwrap_or_default();
            let mut refusal = match witnesses.len() {
                0 => Some((None, "no_witness".to_owned())),
                1 => None,
                _ => Some((None, "witness_mismatch".to_owned())),
            };
            if self.population.withheld_files.contains(&cut.path) {
                refusal = Some((None, "excluded_reader".to_owned()));
            }
            let reference = witnesses.first().copied();
            // A command that is in none of the lists has all its answers, does
            // not read the file and did not admit the cut: it refuses nothing.
            let mut asked = BTreeSet::new();
            if refusal.is_none() {
                asked = readers.of(std::iter::once(cut));
                asked.extend(admitting.get(key).into_iter().flatten());
            }
            for at in asked {
                if refusal.is_some() {
                    break;
                }
                let Some(reference) = reference else { break };
                let id = observers[at].id;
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
    /// are live or none. A command that reads none of the files has none live.
    fn close_groups(
        &mut self,
        discovered: &BTreeMap<Digest, Evidence>,
        checked: &BTreeMap<Digest, Evidence>,
        observers: &[Observer],
        cuts: &BTreeMap<Digest, Cut>,
        observed: &BTreeMap<Digest, Witness>,
        readers: &Readers<'_>,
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
            } else if readers.of(group.iter().filter_map(|key| cuts.get(key))).iter().any(|&at| {
                let id = observers[at].id;
                let lives: BTreeSet<Option<&[bool]>> = group
                    .iter()
                    .map(|key| {
                        let cut = cuts.get(key)?;
                        checked.get(&id)?.liveness.get(cut)?.instances()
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
        allowed_names: &BTreeSet<String>,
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
                if self.population.withheld_files.contains(arm.file.as_bytes()) {
                    self.refused_cuts.insert(*key);
                    closed = false;
                    continue;
                }
                let blocker = observers.iter().find(|observer| {
                    let id = observer.id;
                    !checked.get(&id).is_some_and(|evidence| {
                        evidence.inactive.contains(arm)
                            || discovered.get(&id).and_then(|p| p.checks.get(key)).is_some_and(
                                |check| {
                                    check.fleet
                                        && !check.incomplete
                                        && check.names.is_subset(allowed_names)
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
    ) -> BTreeSet<String> {
        let mut allowed = names.clone();
        allowed.retain(|name| {
            !self.population.withheld_macros.contains(name)
                && !checked.values().any(|ev| {
                    ev.macro_waivers.get(name).is_some_and(|arms| {
                        arms.iter()
                            .any(|arm| self.population.withheld_files.contains(arm.file.as_bytes()))
                    })
                })
        });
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

    #[allow(
        clippy::too_many_lines,
        reason = "serializes top-level assumptions and a5/a6/a8 blocks"
    )]
    pub(super) fn json(&self) -> Value {
        use super::{json_obj, json_u64};
        let disabled_by = if self.requested && !self.enabled {
            self.population
                .disabled_by
                .iter()
                .map(|cause| {
                    json_obj(vec![
                        ("kind", Value::Str(cause.kind.to_owned())),
                        ("path", Value::Str(cause.path.clone())),
                        ("reason", Value::Str(cause.reason.clone())),
                    ])
                })
                .collect()
        } else {
            Vec::new()
        };
        json_obj(vec![
            ("requested", Value::Bool(self.requested)),
            ("enabled", Value::Bool(self.enabled)),
            ("disabled_by", Value::Array(disabled_by)),
            (
                "excluded",
                Value::Array(
                    self.population
                        .entries
                        .iter()
                        .map(|(path, evidence)| evidence.json(path))
                        .collect(),
                ),
            ),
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
            ("a8", self.a8_json()),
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
                    ("record", Value::Str(record.to_string())),
                    ("cuts", json_u64(total.cuts.len() as u64)),
                    ("commands", json_u64(total.commands)),
                    ("instances", json_u64(total.instances)),
                ])
            })
            .collect()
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
            report.write_plan_hazards(&dir, &mut file).unwrap();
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
            many.plan_hazards
                .values()
                .all(|total| total.commands == 40 && total.instances == 40 && total.cuts == 1)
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

    /// A finding of the test: the keys and the instances one command has in it.
    fn waived(keys: &[u8], instances: &[&str]) -> (BTreeSet<Digest>, BTreeSet<String>) {
        (
            keys.iter().map(|tag| Digest([*tag; 32])).collect(),
            instances.iter().map(|text| (*text).to_owned()).collect(),
        )
    }

    /// The totals as they were kept before WP-1025: every record with the
    /// keys of its cuts, joined over a round and again over the rounds.
    #[derive(Default)]
    struct Before {
        run: BTreeMap<String, (BTreeSet<Digest>, u64, u64)>,
    }

    impl Before {
        /// Joins one round and gives its `placement-hazards.N`.
        fn round(&mut self, commands: &[(Observer, Hazards)]) -> String {
            use std::fmt::Write as _;
            let mut round: BTreeMap<String, (BTreeSet<Digest>, u64, u64)> = BTreeMap::new();
            for (record, (keys, instances)) in commands.iter().flat_map(|(_, found)| found) {
                let total = round.entry(record.clone()).or_default();
                total.0.extend(keys);
                total.1 += 1;
                total.2 += instances.len() as u64;
            }
            for (record, (keys, commands, instances)) in &round {
                let total = self.run.entry(record.clone()).or_default();
                total.0.extend(keys);
                total.1 = total.1.max(*commands);
                total.2 = total.2.max(*instances);
            }
            let mut text = String::new();
            for (record, (keys, commands, instances)) in &round {
                let n = keys.len();
                writeln!(text, "cuts={n} commands={commands} instances={instances} {record}")
                    .unwrap();
            }
            if round.is_empty() {
                return text;
            }
            text += "# instances\n";
            for (observer, found) in commands {
                for (record, (_, instances)) in found {
                    let n = round.keys().position(|known| known == record).unwrap() + 1;
                    for instance in instances {
                        writeln!(text, "command={} record={n} {instance}", observer.id).unwrap();
                    }
                }
            }
            text
        }
    }

    /// Runs `rounds` through the report and through [`Before`]: the written
    /// lists and the totals over the rounds are equal after each round.
    fn rounds_as_before(name: &str, rounds: &[Vec<Hazards>]) -> Report {
        let dir = crate::case_scratch::Scratch::in_test_root_or_temp(name).unwrap();
        let (mut report, mut before) = (Report::default(), Before::default());
        for (n, round) in rounds.iter().enumerate() {
            let sites = dir.join(format!("round-{n}"));
            fs::create_dir(&sites).unwrap();
            // The commands' ids fall, so their order is not the sorted one.
            let commands: Vec<_> =
                (1..=9).rev().map(dummy_observer).zip(round.iter().cloned()).collect();
            for (observer, hazards) in &commands {
                let evidence = Evidence { hazards: hazards.clone(), ..Evidence::default() };
                evidence.publish(&sites, &observer.id).unwrap();
            }
            let observers: Vec<_> = commands.iter().map(|(ob, _)| ob.clone()).collect();
            report.plan_hazards.clear();
            report.total_plan_hazards(&sites, &observers).unwrap();
            let mut file = Vec::new();
            report.write_plan_hazards(&sites, &mut file).unwrap();
            assert_eq!(String::from_utf8(file).unwrap(), before.round(&commands), "round {n}");
            let mut number = BTreeMap::new();
            for (key, at) in &report.hazard_keys {
                assert!(number.insert(*at, *key).is_none(), "one number, one key");
            }
            let totals: BTreeMap<_, _> = report
                .hazards
                .iter()
                .map(|(record, total)| {
                    let keys: BTreeSet<_> = total.cuts.iter().map(|cut| number[cut]).collect();
                    assert_eq!(keys.len(), total.cuts.len(), "a cut is counted once");
                    (record.to_string(), (keys, total.commands, total.instances))
                })
                .collect();
            assert_eq!(totals, before.run, "after round {n}");
        }
        report
    }

    /// `spec/landed/migrate/WP-1025.md` §1, §2: a second round with the same
    /// findings changes no total, and a key is held once for all of them.
    #[test]
    fn wp1025_equal_rounds_total_as_before() {
        // `many` has 3 cuts over two commands, and shares one with `other`.
        let round = vec![
            Hazards::from([
                ("many".to_owned(), waived(&[7, 2], &["b", "a"])),
                ("other".to_owned(), waived(&[7], &["c"])),
            ]),
            Hazards::new(),
            Hazards::from([("many".to_owned(), waived(&[5, 2], &["d"]))]),
        ];
        let report = rounds_as_before("wp1025-equal", &[round.clone(), round]);
        assert_eq!(report.hazards["many"].cuts.len(), 3);
        // A proposed plan keeps a copy of the report: it shares the cuts.
        let copy = report.clone();
        assert!(Arc::ptr_eq(&copy.hazards["many"].cuts, &report.hazards["many"].cuts));
        assert_eq!(report.hazards["other"].cuts.len(), 1);
        assert_eq!(report.hazard_keys.len(), 3);
        let line = report.hazard_cost().unwrap();
        assert!(line.contains(" 2 findings carry 4 cuts, 3 distinct; 3 keys held; "), "{line}");
        assert!(line.contains(" in 2 files; "), "{line}");
    }

    /// `spec/landed/migrate/WP-1025.md` §1: a finding that a later round lost,
    /// one that it has anew, one that comes back with another cut, and a
    /// round without any.
    #[test]
    fn wp1025_changing_rounds_total_as_before() {
        let first = vec![
            Hazards::from([
                ("gone".to_owned(), waived(&[9, 4], &["a"])),
                ("kept".to_owned(), waived(&[4], &["a", "b"])),
            ]),
            Hazards::from([("kept".to_owned(), waived(&[6], &["c"]))]),
        ];
        let second = vec![
            Hazards::from([("kept".to_owned(), waived(&[1, 6], &["a"]))]),
            Hazards::from([
                ("anew".to_owned(), waived(&[3, 9], &["x"])),
                ("kept".to_owned(), waived(&[1], &[])),
            ]),
        ];
        let none = vec![Hazards::new(), Hazards::new()];
        let report = rounds_as_before(
            "wp1025-changing",
            &[first.clone(), second, none.clone(), first.clone()],
        );
        assert_eq!(report.hazards["kept"].cuts.len(), 3);
        assert_eq!(report.hazard_keys.len(), 5);
        // The line has the last round's cuts and bytes, and the keys of the run.
        let bytes: usize = first.iter().map(|found| encode_hazards(found).len()).sum();
        let line = report.hazard_cost().unwrap();
        let want = format!(" 3 distinct; 5 keys held; {bytes} bytes read in 2 files; ");
        assert!(line.contains(&want), "{line}");
        // A plan without assumptions reads no shard and has no line.
        let mut after = report.clone();
        after.validate_plan(Path::new("unused"), &[], &Prepared::default()).unwrap();
        assert_eq!(after.hazard_cost(), None);
        let report = rounds_as_before("wp1025-none", &[none]);
        assert_eq!(report.hazard_cost(), None);
    }

    /// `spec/landed/migrate/WP-1025.md` §3: a shard that is not of this form
    /// ends the run with a message, and is never read as another list.
    #[test]
    fn wp1025_a_shard_of_another_form_is_refused() {
        let dir = crate::case_scratch::Scratch::in_test_root_or_temp("wp1025-form").unwrap();
        let observer = dummy_observer(1);
        let read = |bytes: Vec<u8>| {
            publish_file(&dir, &format!("{}.hazards", observer.id), bytes).unwrap();
            let mut report = Report::default();
            let done = report.total_plan_hazards(&dir, std::slice::from_ref(&observer));
            done.map(|()| report.hazards).map_err(|failure| match failure {
                Failure::Input(message) => message,
                _ => "another failure".to_owned(),
            })
        };
        // The form before: the count, then each record with its keys in full.
        let old = |records: usize| {
            let mut enc = Encoder::new();
            enc.count(records);
            for n in 0..records {
                enc.str(&format!("rule{n:03}"));
                enc.count(1);
                enc.digest(&Digest([1; 32]));
                enc.count(1);
                enc.str("raised=/src/u.cpp#0");
            }
            enc.into_bytes()
        };
        // 22 records begin with the byte that the length of the kind has.
        for records in [1, HAZARDS_KIND.len(), 200] {
            let message = read(old(records)).unwrap_err();
            assert!(message.contains("not a placement hazard shard of this version"), "{message}");
        }
        let shard = |version: u64, keys: &[u8], positions: &[u64]| {
            let mut enc = Encoder::new();
            enc.str(HAZARDS_KIND);
            enc.uv(version);
            enc.count(keys.len());
            for key in keys {
                enc.digest(&Digest([*key; 32]));
            }
            enc.count(1);
            enc.str("rule");
            enc.count(positions.len());
            for position in positions {
                enc.uv(*position);
            }
            enc.count(1);
            enc.str("raised=/src/u.cpp#0");
            enc.into_bytes()
        };
        let good = shard(HAZARDS_VERSION, &[3, 8], &[0, 1]);
        assert_eq!(
            good,
            encode_hazards(&Hazards::from([(
                "rule".to_owned(),
                waived(&[8, 3], &["raised=/src/u.cpp#0"]),
            )]))
        );
        assert_eq!(*read(good.clone()).unwrap()["rule"].cuts, [0, 1]);
        for (bytes, why) in [
            (shard(1, &[3, 8], &[0]), "shard of version 1, not 2"),
            (shard(HAZARDS_VERSION, &[3, 8], &[2]), "key 2 is outside the table of 2"),
            (shard(HAZARDS_VERSION, &[], &[0]), "key 0 is outside the table of 0"),
            (shard(HAZARDS_VERSION, &[3], &[u64::MAX]), "is outside the table of 1"),
            (shard(HAZARDS_VERSION, &[3, 8], &[1, 0]), "invalid placement hazard records"),
            (shard(HAZARDS_VERSION, &[8, 3], &[0]), "invalid placement hazard records"),
            (shard(HAZARDS_VERSION, &[3], &[]), "invalid placement hazard records"),
        ] {
            let message = read(bytes).unwrap_err();
            assert!(message.contains(why), "{message}");
            assert!(message.contains(".hazards: "), "{message}");
        }
        // Cut short anywhere, it is refused.
        for end in 0..good.len() {
            assert!(read(good[..end].to_vec()).is_err(), "{end}");
        }
    }

    /// `spec/landed/migrate/WP-1025.md` §3: a shard with its records or a record's
    /// instances out of order, or with a byte after the last record, is refused.
    #[test]
    fn wp1025_shard_order_and_tail_are_refused() {
        let good = encode_hazards(&Hazards::from([
            ("a".to_owned(), waived(&[1], &["x", "y"])),
            ("b".to_owned(), waived(&[1], &["x"])),
        ]));
        let read = |bytes: &[u8]| decode_hazards(bytes, |_| Ok(()), |_, _, _| Ok(()));
        assert_eq!(read(&good), Ok(()));
        let swap = |from: &[u8], to: &[u8]| {
            let at = good.windows(from.len()).position(|w| w == from).unwrap();
            let mut bad = good.clone();
            bad[at..at + from.len()].copy_from_slice(to);
            bad
        };
        let invalid = Err("invalid placement hazard records".to_owned());
        assert_eq!(read(&swap(b"\x01a", b"\x01c")), invalid, "record order");
        assert_eq!(read(&swap(b"\x01a", b"\x01b")), invalid, "a record twice");
        assert_eq!(read(&swap(b"\x01x\x01y", b"\x01y\x01x")), invalid, "instance order");
        assert_eq!(read(&swap(b"\x01x\x01y", b"\x01x\x01x")), invalid, "an instance twice");
        let mut long = good.clone();
        long.push(0);
        assert!(read(&long).is_err(), "trailing byte");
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

        let mut report =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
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
        let mut report2 =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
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
        let mut report3 =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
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

        let mut report =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
        let allowed = report.close_names(&checked, &observers, &names);
        assert!(allowed.is_empty(), "missing Check shard must refuse name: {allowed:?}");
        assert_eq!(
            report.refused.get("UINT64_MAX"),
            Some(&(ob2.id, "no complete observer answer".to_owned()))
        );

        // Also when ob2's shard exists but checked a different name set -> refused.
        checked.insert(ob2.id, Evidence::default());
        let mut report2 =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
        let allowed2 = report2.close_names(&checked, &observers, &names);
        assert!(allowed2.is_empty(), "incomplete Check shard must refuse name: {allowed2:?}");
        assert_eq!(
            report2.refused.get("UINT64_MAX"),
            Some(&(ob2.id, "no complete observer answer".to_owned()))
        );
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

    #[test]
    fn a5_only_plan_checks_withheld_files() {
        let closed = Closed {
            withheld_files: BTreeSet::from([b"/src/edit.h".to_vec()]),
            ..Closed::default()
        };
        let plan = Pass::Plan(BTreeSet::from(["PATH_MAX".to_owned()]), closed.clone());
        assert_eq!(plan.policy(), Some(Policy::Checked(&closed)));
    }

    #[test]
    fn excluded_reader_withholds_its_arm_macro_waiver_and_observed_cut() {
        let ob = dummy_observer(1);
        let at = cut(40);
        let arm = dummy_arm();
        let key = at.key();
        let mut proof = Evidence::default();
        proof.names.insert("WRAP".to_owned());
        proof.macro_waivers.insert("WRAP".to_owned(), BTreeSet::from([arm.clone()]));
        proof.inactive.insert(arm.clone());
        proof.liveness = Answers::of(&BTreeSet::from([at.clone()]), |_| read(1));
        proof.checks.insert(
            key,
            Check {
                cut: Some(at.clone()),
                arms: BTreeSet::from([arm.clone()]),
                witnesses: BTreeSet::from([witness(&[])]),
                fleet: true,
                ..Check::default()
            },
        );
        let readers = [ob.clone()];
        let names = proof.names.clone();
        let evidence = BTreeMap::from([(ob.id, proof)]);
        let cuts = BTreeMap::from([(key, at.clone())]);
        for withheld in [false, true] {
            let mut population = PopulationCheck { complete: true, ..PopulationCheck::default() };
            if withheld {
                population.withheld_files.insert(at.path.clone());
                population.withheld_files.insert(arm.file.as_bytes().to_owned());
            }
            let mut report = Report::new(true, population);
            assert_eq!(report.close_names(&evidence, &readers, &names).is_empty(), withheld);
            assert_eq!(
                report.close_arms(&evidence, &evidence, &readers, &names).is_empty(),
                withheld
            );
            assert_eq!(
                report
                    .close_observed(
                        &evidence,
                        &evidence,
                        &readers,
                        &cuts,
                        &Readers::new(&evidence, &readers)
                    )
                    .is_empty(),
                withheld
            );
        }
    }

    #[test]
    fn wp499_withheld_macro_name_leaves_a5_allowlist() {
        let ob = dummy_observer(1);
        let mut proof = Evidence::default();
        proof.names.insert("PATH_MAX".to_owned());
        let readers = [ob.clone()];
        let names = proof.names.clone();
        let evidence = BTreeMap::from([(ob.id, proof)]);
        for withheld in [false, true] {
            let mut population = PopulationCheck { complete: true, ..PopulationCheck::default() };
            if withheld {
                population.withheld_macros.insert("PATH_MAX".to_owned());
            }
            let mut report = Report::new(true, population);
            assert_eq!(report.close_names(&evidence, &readers, &names).is_empty(), withheld);
        }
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
                let liveness = Answers::of(&BTreeSet::from([at.clone()]), |_| live.clone());
                let proof = Evidence { liveness, ..Evidence::default() };
                checked.insert(observer.id, proof);
            }
        }
        let cuts = BTreeMap::from([(key, at)]);
        let mut report =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
        let closed = report.close_observed(
            &discovered,
            &checked,
            &observers,
            &cuts,
            &Readers::new(&checked, &observers),
        );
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
            let both = BTreeSet::from([lo.clone(), hi.clone()]);
            one.liveness = Answers::of(&both, |_| read(1));
            let mut two = Evidence::default();
            let [a, b] = second;
            two.liveness = Answers::of(&both, |cut| if *cut == lo { a.clone() } else { b.clone() });
            BTreeMap::from([(observers[0].id, one), (observers[1].id, two)])
        };

        let mut report =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
        let checked = checked_with([read(0), read(0)]);
        let closed = report.close_groups(
            &discovered,
            &checked,
            &observers,
            &cuts,
            &observed,
            &Readers::new(&checked, &observers),
        );
        assert!(closed.contains(&group), "{:?}", report.groups_refused);

        let mut report =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
        let checked = checked_with([read(1), read(0)]);
        let closed = report.close_groups(
            &discovered,
            &checked,
            &observers,
            &cuts,
            &observed,
            &Readers::new(&checked, &observers),
        );
        assert!(closed.is_empty());
        assert_eq!(report.groups_refused.get(&group).map(String::as_str), Some("half_live"));

        // The file is entered twice: each cut is live in one entry. A count
        // of live entries cannot tell this from a whole wrap live in both.
        let mut report =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
        let twice = |live: [bool; 2]| Liveness::Read { len: 100, hash: 7, live: live.to_vec() };
        let checked = checked_with([twice([true, false]), twice([false, true])]);
        let closed = report.close_groups(
            &discovered,
            &checked,
            &observers,
            &cuts,
            &observed,
            &Readers::new(&checked, &observers),
        );
        assert!(closed.is_empty());
        assert_eq!(report.groups_refused.get(&group).map(String::as_str), Some("half_live"));

        let mut report =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
        let partial = BTreeMap::from([(lo.key(), witness(&["legacy"]))]);
        let checked = checked_with([read(1), read(1)]);
        let closed = report.close_groups(
            &discovered,
            &checked,
            &observers,
            &cuts,
            &partial,
            &Readers::new(&checked, &observers),
        );
        assert!(closed.is_empty());
        assert_eq!(report.groups_refused.get(&group).map(String::as_str), Some("cut_not_closed"));
    }

    /// C5: the cuts of a group can be in different files, and a command that
    /// reads only one of them is asked too, whichever file that is.
    #[test]
    fn wp1026_close_groups_asks_the_readers_of_every_file() {
        let observers = [dummy_observer(1), dummy_observer(2)];
        let at = |path: &[u8], offset| Cut { path: path.to_vec(), ..cut(offset) };
        let (lo, hi) = (at(b"/src/a.h", 40), at(b"/src/b.h", 80));
        let both = BTreeSet::from([lo.clone(), hi.clone()]);
        let group = Group::from([lo.key(), hi.key()]);
        let cuts = BTreeMap::from([(lo.key(), lo.clone()), (hi.key(), hi.clone())]);
        let mut first = Evidence::default();
        first.groups.insert(group.clone());
        let discovered = BTreeMap::from([(observers[0].id, first)]);
        let observed =
            BTreeMap::from([(lo.key(), witness(&["legacy"])), (hi.key(), witness(&["legacy"]))]);
        // Which key is the first of the group depends on the digests.
        for only in [&lo, &hi] {
            let one = Answers::of(&both, |_| read(1));
            let two =
                Answers::of(&both, |cut| if cut == only { read(1) } else { Liveness::Unread });
            let checked = [one, two].map(|liveness| Evidence { liveness, ..Evidence::default() });
            let checked: BTreeMap<_, _> = observers.iter().map(|ob| ob.id).zip(checked).collect();
            let mut report =
                Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
            let closed = report.close_groups(
                &discovered,
                &checked,
                &observers,
                &cuts,
                &observed,
                &Readers::new(&checked, &observers),
            );
            assert!(closed.is_empty(), "the second command reads only {only:?}");
            assert_eq!(report.groups_refused.get(&group).map(String::as_str), Some("half_live"));
        }
    }

    /// The commands of [`close_all`] and what the check asks them about.
    /// `/src/a.h` has two cuts of one edit, `/src/b.h` one cut, and
    /// `/src/own.h` one that only its proposer reads.
    fn four_cuts() -> [Cut; 4] {
        let at = |path: &str, offset| Cut {
            path: path.as_bytes().to_vec(),
            content: Digest([1; 32]),
            offset,
        };
        [at("/src/a.h", 40), at("/src/a.h", 80), at("/src/b.h", 40), at("/src/own.h", 40)]
    }

    /// What a command's check says in [`close_all`].
    enum Said {
        /// It answers every cut that it is asked about; not listed: not read.
        All(Vec<(Cut, Liveness)>),
        /// The same, but this cut has no answer in its file.
        Without(Cut, Vec<(Cut, Liveness)>),
        /// Its job failed: it leaves no file.
        Failed,
    }

    /// The evidence of one check job of a command that says `said`.
    fn check_job(asked: &BTreeSet<Cut>, said: &Said) -> Option<Evidence> {
        let (gap, said) = match said {
            Said::All(said) => (None, said),
            Said::Without(gap, said) => (Some(gap), said),
            Said::Failed => return None,
        };
        let asked = asked.iter().filter(|cut| gap != Some(*cut)).cloned().collect();
        let liveness = Answers::of(&asked, |cut| {
            let live = said.iter().find(|(of, _)| of == cut).map(|(_, live)| live.clone());
            live.unwrap_or(Liveness::Unread)
        });
        Some(Evidence { liveness, ..Evidence::default() })
    }

    /// Runs `prepare` over three commands whose files are written and read as
    /// in a run. The first proposes every cut but `late` on an A8 answer,
    /// and `late` when it is asked again; the second admits `admits`.
    /// The text has all that `prepare` leaves: what closed, what was refused
    /// and by whom, and the content of the request that the plan gets.
    fn close_all(late: Option<&Cut>, admits: &[Cut], said: &[Said; 3]) -> String {
        use std::fmt::Write as _;
        let dir = crate::case_scratch::Scratch::in_test_root_or_temp("wp1026-check").unwrap();
        let observers = [dummy_observer(1), dummy_observer(2), dummy_observer(3)];
        let cuts = four_cuts();
        let propose = |again: bool| {
            let mut proof = Evidence::default();
            for at in cuts.iter().filter(|at| again || late != Some(*at)) {
                let check = Check {
                    cut: Some(at.clone()),
                    witnesses: BTreeSet::from([witness(&["legacy"])]),
                    ..Check::default()
                };
                proof.checks.insert(at.key(), check);
            }
            proof.groups.insert(Group::from([cuts[0].key(), cuts[1].key()]));
            proof.groups.insert(Group::from([cuts[0].key(), cuts[2].key()]));
            proof.unknown = u64::from(late.is_some() && !again);
            proof
        };
        let mut report =
            Report::new(true, PopulationCheck { complete: true, ..PopulationCheck::default() });
        let prepared = report.prepare(0, &dir, &observers, |_, dir, readers| {
            for reader in readers {
                let n = observers.iter().position(|ob| ob.id == reader.id).unwrap();
                let proof = match (Pass::read(dir).unwrap().unwrap(), n) {
                    (Pass::Check(_, _, asked), _) => check_job(&asked, &said[n]),
                    (pass, 0) => Some(propose(matches!(pass, Pass::Rediscover(_)))),
                    (_, 1) => {
                        let mut proof = propose(true);
                        proof.checks.retain(|key, _| admits.iter().any(|at| at.key() == *key));
                        proof.groups.clear();
                        Some(proof)
                    }
                    _ => Some(Evidence::default()),
                };
                if let Some(proof) = proof {
                    proof.publish(dir, &reader.id).unwrap();
                }
            }
            Ok(())
        });
        if prepared.is_ok() {
            assert_eq!(report.cuts_asked, 4);
        }
        let prepared = match prepared {
            Ok(prepared) => prepared,
            Err(Failure::Input(why)) => return why,
            Err(other) => panic!("{other:?}"),
        };
        let name = |key: &Digest| cuts.iter().position(|at| at.key() == *key).unwrap();
        let mut text = String::new();
        for (key, w) in &prepared.closed.observed {
            writeln!(text, "closed {} {}", name(key), w.offset).unwrap();
        }
        for (at, (by, why)) in &report.observed_refused {
            let by = by.map(|id| id.0[0]);
            writeln!(text, "refused {} {by:?} {why}", name(&at.key())).unwrap();
        }
        let of = |group: &Group| group.iter().map(name).collect::<BTreeSet<_>>();
        for group in &prepared.closed.groups {
            writeln!(text, "group {:?}", of(group)).unwrap();
        }
        for (group, why) in &report.groups_refused {
            writeln!(text, "group refused {:?} {why}", of(group)).unwrap();
        }
        writeln!(text, "inputs {}", prepared.inputs.len()).unwrap();
        let request = fs::read(dir.join("placement-request"));
        writeln!(
            text,
            "request {}",
            request.map_or("none".into(), |b| content_digest(&b).to_string())
        )
        .unwrap();
        text
    }

    /// The expectations are what the code gave that held every answer, "not
    /// read" too, and asked every command about every cut.
    #[test]
    fn wp1026_closes_as_when_every_answer_was_held() {
        let [a, b, c, own] = four_cuts();
        let first = || Said::All(four_cuts().map(|at| (at, read(1))).to_vec());
        let none = || Said::All(Vec::new());
        let says = |live: [u32; 2], third: Liveness| {
            let [one, two] = live.map(read);
            Said::All(vec![(a.clone(), one), (b.clone(), two), (c.clone(), third)])
        };
        let gap = || Liveness::Unknown("record_gap".to_owned());
        let half_live = "closed 3 40\nclosed 2 40\nclosed 0 40\nclosed 1 40\n\
             group refused {0, 2} half_live\ngroup refused {0, 1} half_live\ninputs 3\n\
             request d81d1b5b4783ef790a4b1c0e0d530ad7fe3a8177c171b3e39d51779a6ac17a24\n";
        let refused = |why: &str| {
            format!(
                "closed 3 40\nclosed 0 40\nrefused 1 Some(2) refused_live\nrefused 2 Some(2) {why}\n\
                 group refused {{0, 2}} cut_not_closed\ngroup refused {{0, 1}} cut_not_closed\n\
                 inputs 3\n\
                 request 9e9d2bf5ebcdd27ad3aee1b2f1f22564173aa00282d21801f25e1d79d4a938a2\n"
            )
        };
        let whole = "closed 3 40\nclosed 2 40\nclosed 0 40\nclosed 1 40\n\
             group {0, 1}\ngroup refused {0, 2} half_live\ninputs 3\n\
             request 798534e130d25e040e14bc7c9c31c434610cf026930bcfcef3f47b68c93243c0\n";
        let unread = "closed 3 40\nclosed 2 40\nclosed 1 40\nrefused 0 Some(2) admitted_not_live\n\
             group refused {0, 2} cut_not_closed\ngroup refused {0, 1} cut_not_closed\ninputs 3\n\
             request eca2bf9b46f767095bd71df46f8dac4a9d1c4ef90923c89f4be1f89e5ac34772\n";
        let one = [a.clone()];
        let both = [a.clone(), b.clone()];
        // The third command reads none of the files, and only the first reads
        // that of `own`.
        for (name, late, admits, second, expected) in [
            ("dead in the second", None, &one[..], says([1, 0], read(0)), half_live.to_owned()),
            ("live in the second", None, &one[..], says([1, 1], read(1)), refused("refused_live")),
            ("unknown", None, &one[..], says([1, 1], gap()), refused("no_answer:record_gap")),
            // `own` is asked about in a second check only.
            ("late", Some(&own), &one[..], says([1, 0], read(0)), half_live.to_owned()),
            ("whole group", None, &both[..], says([1, 1], read(0)), whole.to_owned()),
            ("admitted, not read", None, &one[..], none(), unread.to_owned()),
        ] {
            assert_eq!(close_all(late, admits, &[first(), second, none()]), expected, "{name}");
        }
    }

    /// A command without a file, or with a file that answers too few cuts,
    /// has no answer about a cut that its file does not name (rule C2).
    #[test]
    fn wp1026_a_missing_answer_is_not_unread() {
        let [a, b, c, own] = four_cuts();
        let first = || Said::All(four_cuts().map(|at| (at, read(1))).to_vec());
        let second = || vec![(a.clone(), read(1)), (b.clone(), read(0)), (c.clone(), read(0))];
        let one = [a.clone()];
        let failed = close_all(None, &one, &[first(), Said::All(second()), Said::Failed]);
        assert_eq!(
            failed,
            "refused 0 Some(3) no_answer\nrefused 1 Some(3) no_answer\n\
             refused 2 Some(3) no_answer\nrefused 3 Some(3) no_answer\n\
             group refused {0, 2} cut_not_closed\ngroup refused {0, 1} cut_not_closed\n\
             inputs 0\nrequest none\n"
        );
        let late = close_all(Some(&own), &one, &[first(), Said::All(second()), Said::Failed]);
        assert!(late.contains("missing or changed placement evidence"), "{late}");
        // One answer of the third command is lost; it reads none of the files.
        let lost = Said::Without(own.clone(), Vec::new());
        let lost = close_all(None, &one, &[first(), Said::All(second()), lost]);
        assert!(lost.contains("refused 3 Some(3) no_answer\n"), "{lost}");
        // The same in the second check, which asks about that cut alone.
        let lost = Said::Without(own.clone(), Vec::new());
        let lost = close_all(Some(&own), &one, &[first(), Said::All(second()), lost]);
        assert!(lost.contains("refused 3 Some(3) no_answer\n"), "{lost}");
        // One answer of the second is lost, about a file that it reads.
        let lost = Said::Without(b.clone(), second());
        let lost = close_all(None, &one, &[first(), lost, Said::All(Vec::new())]);
        assert!(lost.contains("refused 1 Some(2) no_answer\n"), "{lost}");
    }

    #[test]
    fn wp1026_unread_answers_are_counted_not_held() {
        let dir = crate::case_scratch::Scratch::in_test_root_or_temp("wp1026-held").unwrap();
        let [a, b, c, own] = four_cuts();
        let reader = dummy_observer(1);
        let asked = BTreeSet::from(four_cuts());
        let said = Said::All(vec![(a.clone(), read(1)), (b.clone(), read(0))]);
        check_job(&asked, &said).unwrap().publish(&dir, &reader.id).unwrap();
        let mut found = Evidence::read(&dir, &reader.id).unwrap().unwrap().liveness;
        found.expect(4);
        assert_eq!((found.asked, found.said.len()), (4, 2));
        assert_eq!(found.get(&a), Some(&read(1)));
        assert_eq!(found.get(&b), Some(&read(0)));
        assert_eq!([&c, &own].map(|cut| found.get(cut)), [Some(&Liveness::Unread); 2]);
        let one = size_of::<(Cut, Liveness)>() + a.path.len() + 1;
        assert_eq!(found.held_bytes(), 2 * one);
        // The same file for a check that asked about one cut more.
        found.expect(5);
        assert_eq!((found.get(&a), found.get(&c)), (Some(&read(1)), None));
    }

    /// Three commands and four cuts: the first reads the files of all, the
    /// second that of one, the third none.
    #[test]
    fn wp1026_the_count_line_has_the_numbers_of_the_check() {
        let asked = BTreeSet::from(four_cuts());
        let all = four_cuts().map(|at| (at, read(1))).to_vec();
        let said = [Said::All(all.clone()), Said::All(all[..1].to_vec()), Said::All(Vec::new())];
        let checked: BTreeMap<_, _> = [1, 2, 3]
            .map(|tag| dummy_observer(tag).id)
            .into_iter()
            .zip(said.iter().map(|said| check_job(&asked, said).unwrap()))
            .collect();
        let paths = |answers: &[(Cut, Liveness)]| -> usize {
            answers.iter().map(|(at, _)| at.path.len()).sum()
        };
        // Each answer has one instance.
        let bytes = 5 * (size_of::<(Cut, Liveness)>() + 1) + paths(&all) + paths(&all[..1]);
        assert_eq!(
            answers_line(4, &checked, Duration::from_millis(12)),
            format!(
                "check: 4 cuts asked, 3 units, 12 answers received, 5 held, 7 not read, \
                 {bytes} bytes held, close_observed 0.012 s"
            )
        );
    }

    #[test]
    fn wp1026_an_answer_file_of_another_form_is_refused() {
        let dir = crate::case_scratch::Scratch::in_test_root_or_temp("wp1026-form").unwrap();
        let [a, ..] = four_cuts();
        let reader = dummy_observer(1);
        let name = format!("{}.placement", reader.id);
        let refusal = |bytes: Vec<u8>| {
            publish_file(&dir, &name, bytes).unwrap();
            match Evidence::read(&dir, &reader.id) {
                Err(Failure::Input(why)) => why,
                other => panic!("{:?}", other.is_ok()),
            }
        };
        // What both forms have between the names and the answers: nothing.
        let body = |enc: &mut Encoder| {
            enc.count(0).uv(0).count(0).digest(&Digest([0; 32]));
            enc.count(0).count(0).count(0).count(0);
        };
        // The form before: each cut with its answer, here one "not read".
        let mut old = Encoder::new();
        body(&mut old);
        old.count(1);
        encode_cut(&mut old, &a);
        old.u8(0);
        let why = refusal(old.into_bytes());
        assert!(why.ends_with(": placement evidence of another form"), "{why}");
        // The form of now, first with that answer written out, then with more
        // answers than cuts.
        for (asked, answer, expected) in [
            (1, &[0][..], ": invalid placement liveness"),
            (0, &[2, 0][..], ": more placement answers than cuts"),
        ] {
            let mut new = Encoder::new();
            new.bytes(EVIDENCE_FORM);
            body(&mut new);
            new.uv(asked).count(1);
            encode_cut(&mut new, &a);
            new.raw(answer);
            let why = refusal(new.into_bytes());
            assert!(why.ends_with(expected), "{why}");
        }
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "exercises all six population-predicate clauses and mutants"
    )]
    fn wp481_population_predicate_clauses_disabled_list_and_diagnostic_mutants() {
        use slip_model::{Excluded, Plan, Reason, Status};

        let make_plan =
            |closed_world: bool, observers: Vec<Observer>, excluded: Vec<Excluded>| Plan {
                closed_world,
                tool_slip: "0.0.0".to_owned(),
                tool_kiln: "1.4.0".to_owned(),
                configurations: Vec::new(),
                observers,
                excluded,
            };
        let obs1 = dummy_observer(1);
        let obs2 = dummy_observer(2);
        let ok_statuses =
            [(obs1.main.path.as_slice(), Status::Ok), (obs2.main.path.as_slice(), Status::Ok)];

        // Complete population: enabled, empty disabled_by, `assumptions=on`, silent stderr.
        let complete = evaluate_population(
            &make_plan(true, vec![obs1.clone(), obs2.clone()], Vec::new()),
            2,
            &ok_statuses,
            |_| ExcludedEvidence::None,
        );
        assert!(complete.complete);
        assert!(complete.disabled_by.is_empty());
        let rep_on = Report::new(true, complete);
        assert!(rep_on.enabled());
        assert_eq!(
            rep_on.status_tag().as_deref(),
            Some("assumptions=on(withheld 0 files, 0 macros)")
        );
        let mut err_buf = Vec::new();
        rep_on.write_disabled_notice(&mut err_buf);
        assert!(err_buf.is_empty(), "enabled run must not emit disabled notice");
        let rep_json = rep_on.json();
        assert_eq!(rep_json.get("requested"), Some(&Value::Bool(true)));
        assert_eq!(rep_json.get("enabled"), Some(&Value::Bool(true)));
        assert_eq!(rep_json.get("disabled_by"), Some(&Value::Array(Vec::new())));

        // Mutant guard on each clause of the population predicate:
        // 1) Excluded entry with no evidence disables assumptions and names path + reason.
        let excl = Excluded {
            configuration: 0,
            entry: 0,
            file: b"/src/blake3_sse2_x86-64_unix.S".to_vec(),
            reason: Reason::UnsupportedLanguage,
            detail: ".S".to_owned(),
        };
        assert!(excluded_entry_makes_population_incomplete(&excl, &ExcludedEvidence::None));
        let pop_excl = evaluate_population(
            &make_plan(true, vec![obs1.clone(), obs2.clone()], vec![excl]),
            2,
            &ok_statuses,
            |_| ExcludedEvidence::None,
        );
        assert!(!pop_excl.complete);
        assert_eq!(pop_excl.excluded_count, 1);
        assert!(!pop_excl.disabled_by.is_empty());
        let rep_excl = Report::new(true, pop_excl);
        assert!(!rep_excl.enabled());
        assert_eq!(
            rep_excl.status_tag().as_deref(),
            Some("assumptions=off(1 excluded, 0 unselected, 0 failed)")
        );
        let mut err_buf = Vec::new();
        rep_excl.write_disabled_notice(&mut err_buf);
        let err_str = String::from_utf8(err_buf).unwrap();
        assert!(
            err_str.contains("assumptions=off(1 excluded, 0 unselected, 0 failed)"),
            "{err_str}"
        );
        assert!(err_str.contains("/src/blake3_sse2_x86-64_unix.S"), "{err_str}");
        assert!(err_str.contains("unsupported_language: .S"), "{err_str}");
        let j = rep_excl.json();
        assert_eq!(j.get("requested"), Some(&Value::Bool(true)));
        assert_eq!(j.get("enabled"), Some(&Value::Bool(false)));
        let disabled_rows = j.get("disabled_by").and_then(Value::as_array).unwrap();
        assert_eq!(disabled_rows.len(), 1);
        assert_eq!(disabled_rows[0].get("kind").and_then(Value::as_str), Some("excluded"));
        assert_eq!(
            disabled_rows[0].get("path").and_then(Value::as_str),
            Some("/src/blake3_sse2_x86-64_unix.S")
        );
        assert_eq!(
            disabled_rows[0].get("reason").and_then(Value::as_str),
            Some("unsupported_language: .S")
        );

        // 2) Unselected observer clause.
        let pop_unsel = evaluate_population(
            &make_plan(true, vec![obs1.clone(), obs2.clone()], Vec::new()),
            1,
            &[(obs1.main.path.as_slice(), Status::Ok)],
            |_| ExcludedEvidence::None,
        );
        assert!(!pop_unsel.complete);
        assert_eq!(pop_unsel.unselected_count, 1);
        let rep_unsel = Report::new(true, pop_unsel);
        assert_eq!(
            rep_unsel.status_tag().as_deref(),
            Some("assumptions=off(0 excluded, 1 unselected, 0 failed)")
        );

        // 3) Round-0 failure clause.
        let pop_fail = evaluate_population(
            &make_plan(true, vec![obs1.clone(), obs2.clone()], Vec::new()),
            2,
            &[
                (obs1.main.path.as_slice(), Status::Ok),
                (obs2.main.path.as_slice(), Status::Diagnosed),
            ],
            |_| ExcludedEvidence::None,
        );
        assert!(!pop_fail.complete);
        assert_eq!(pop_fail.failed_count, 1);
        let rep_fail = Report::new(true, pop_fail);
        assert_eq!(
            rep_fail.status_tag().as_deref(),
            Some("assumptions=off(0 excluded, 0 unselected, 1 failed)")
        );

        // 4) Not closed-world clause.
        let pop_open = evaluate_population(
            &make_plan(false, vec![obs1.clone()], Vec::new()),
            1,
            &[(obs1.main.path.as_slice(), Status::Ok)],
            |_| ExcludedEvidence::None,
        );
        assert!(!pop_open.complete);
        assert!(pop_open.not_closed_world);
        assert!(!pop_open.disabled_by.is_empty());

        // 5) Empty observers clause.
        let pop_empty =
            evaluate_population(&make_plan(true, Vec::new(), Vec::new()), 0, &[], |_| {
                ExcludedEvidence::None
            });
        assert!(!pop_empty.complete);
        assert!(pop_empty.no_observers);
        assert!(!pop_empty.disabled_by.is_empty());

        // 6) Not requested: silent stderr, no status tag, empty disabled_by.
        let rep_unreq = Report::new(false, pop_empty);
        assert!(!rep_unreq.enabled());
        assert_eq!(rep_unreq.status_tag(), None);
        let mut err_buf = Vec::new();
        rep_unreq.write_disabled_notice(&mut err_buf);
        assert!(err_buf.is_empty());
        assert_eq!(rep_unreq.json().get("disabled_by"), Some(&Value::Array(Vec::new())));
    }
}
