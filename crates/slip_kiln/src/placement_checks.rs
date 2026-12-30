//! Cross-command keys and receipts for Kiln's opt-in placement checks.
//!
//! Two kinds of answer are closed over a whole compile database here. A fleet
//! answer (Kiln step 7) waives A5 names and A6 arms, which the database must
//! close ([`admit`]). An observed-unit answer (A8, Kiln WP-5412) promises only
//! what this command's own preprocessing shows at the cut, with Kiln's scope
//! witness; the caller closes it by the agreement rule of Kiln's design
//! (`kiln/docs/design/placement-observed-unit-scope.md` §1.3): every command
//! in which Kiln reports the position live admits it with an equal witness,
//! and an edit with several cuts is admitted only where every cut is.

use std::cell::RefCell;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, btree_map};
use std::ops::Range;

pub use kiln_driver::WitnessOpening;
use kiln_driver::{
    AssumedExternalMacros, AssumedObservedArms, InstanceKey, ObservedObligation, ObservedPlacement,
    PlacementHazard, PlacementHazardArm, PlacementHazardCut, PlacementHazardTableId,
    PlacementHazardVariant, PlacementSite,
};
use kiln_source::fx::FxHashMap;
use kiln_source::{FileId, Loc, SourceManager};
use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::wire::Encoder;

use crate::Unit;
use crate::observed_arms::{self, Arm};

#[derive(Debug, Default)]
pub struct Check {
    pub names: BTreeSet<String>,
    pub arms: BTreeSet<Arm>,
    pub incomplete: bool,
    /// A fleet answer (step 7) was given for this key; `names`, `arms` and
    /// `incomplete` describe it. `false` when only an A8 answer admitted it.
    pub fleet: bool,
    /// The direct cut this key names (keys made by [`direct`] only).
    pub cut: Option<Cut>,
    /// The scope witnesses of the A8 answers that admitted this key. More
    /// than one is a disagreement inside the command and never closes.
    pub witnesses: BTreeSet<Witness>,
}

pub type Checks = BTreeMap<Digest, Check>;
pub type Allowlist = BTreeMap<Digest, BTreeSet<Arm>>;
/// The direct keys of one edit with several cuts (a wrap: rule C5).
pub type Group = BTreeSet<Digest>;

/// What a database closed: fleet waivers by key, A8 cuts with their witness,
/// and the edits whose every cut closed together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Closed {
    /// Placement assumptions cannot cover files read by excluded commands.
    pub withheld_files: BTreeSet<Vec<u8>>,
    pub arms: Allowlist,
    pub observed: BTreeMap<Digest, Witness>,
    pub groups: BTreeSet<Group>,
}

impl Closed {
    pub fn is_empty(&self) -> bool {
        self.arms.is_empty() && self.observed.is_empty() && self.groups.is_empty()
    }
}

/// Discovery is provisional. Final plans use only independently closed checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy<'a> {
    Discover,
    Checked(&'a Closed),
}

/// A direct cut: an offset in the bytes one input path held.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cut {
    pub path: Vec<u8>,
    pub content: Digest,
    pub offset: u32,
}

impl Cut {
    /// The cut of `file` at `offset`, when the unit read `file` as an input.
    pub fn of(unit: &Unit<'_>, file: FileId, offset: u32) -> Option<Cut> {
        let input = unit.input_for_file(file)?;
        Some(Cut { path: input.path.clone(), content: input.content, offset })
    }

    /// The key [`direct`] gives this cut in every command.
    pub fn key(&self) -> Digest {
        let mut encoder = Encoder::new();
        encoder.u8(0);
        encoder.bytes(&self.path);
        encoder.digest(&self.content);
        encoder.uv(u64::from(self.offset));
        content_digest(&encoder.into_bytes())
    }
}

/// Kiln's scope witness of an A8 answer (`ScopeWitness`), as compared across
/// commands: the file's content identity, the offset and the enclosing
/// openings as physical tokens with their AST names. The buffer name is left
/// out: the cut's key already binds the input path and its bytes, and two
/// commands may spell one header differently.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Witness {
    pub len: u32,
    pub hash: u64,
    pub offset: u32,
    pub openings: Vec<WitnessOpening>,
}

impl Witness {
    pub fn of(observed: &ObservedPlacement) -> Witness {
        let w = &observed.witness;
        Witness {
            len: w.content.len,
            hash: w.content.hash,
            offset: w.offset,
            openings: w.openings.clone(),
        }
    }
}

/// Kiln's liveness of a cut in one command (`position_liveness`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Liveness {
    /// The command read no file at the cut's path (Kiln's input records),
    /// and its record has no gap through which it could have.
    Unread,
    /// Kiln answered: the file's content identity and, for every entered
    /// instance of the file in translation-unit order, whether the position
    /// is live in it.
    Read { len: u32, hash: u64, live: Vec<bool> },
    /// No answer. Never "not live" (rule C2).
    Unknown(String),
}

impl Liveness {
    /// Whether the command carries an obligation for the cut, `None` without
    /// an answer.
    pub fn live(&self) -> Option<bool> {
        match self {
            Liveness::Unread => Some(false),
            Liveness::Read { live, .. } => Some(live.contains(&true)),
            Liveness::Unknown(_) => None,
        }
    }

    /// The position's liveness in each entered instance, `None` without an
    /// answer. Two positions of one file are live in the same instances of
    /// a command exactly when these are equal (rule C5).
    pub fn instances(&self) -> Option<&[bool]> {
        match self {
            Liveness::Unread => Some(&[]),
            Liveness::Read { live, .. } => Some(live),
            Liveness::Unknown(_) => None,
        }
    }
}

/// Kiln's liveness of `cut` in this command. Nothing here decides liveness:
/// the answer is Kiln's `position_liveness` for the one buffer the unit read
/// at the cut's path, or no answer.
pub fn liveness(unit: &Unit<'_>, cut: &Cut) -> Liveness {
    let unknown = |why: &str| Liveness::Unknown(why.to_owned());
    if unit.errors() != 0 {
        return unknown("errors");
    }
    let Some(pp) = unit.pp_record() else { return unknown("no_record") };
    let sm = unit.sm();
    let mut files = sm.file_ids().filter(|&file| unit.real_path(file) == Some(cut.path.as_slice()));
    let (Some(file), None) = (files.next(), files.next()) else {
        if unit.inputs().iter().any(|input| input.path == cut.path) {
            return unknown("ambiguous_buffer");
        }
        if !pp.gaps().is_empty() || !pp.images().is_empty() || pp.has_preprocessing_error() {
            return unknown("record_gap");
        }
        return Liveness::Unread;
    };
    if unit.input_for_file(file).is_none_or(|input| input.content != cut.content) {
        return unknown("content");
    }
    match kiln_driver::position_liveness(unit.ast(), sm, pp, file, cut.offset) {
        Err(reason) => Liveness::Unknown(format!("{reason:?}")),
        Ok(answer) if answer.precompiled => unknown("precompiled"),
        Ok(answer) => Liveness::Read {
            len: answer.content.len,
            hash: answer.content.hash,
            live: answer.instances.iter().map(|instance| instance.live).collect(),
        },
    }
}

/// Records an A8 answer during discovery.
pub(crate) fn record_observed(observed: &mut Checks, cut: Cut, witness: Witness) {
    let check = observed.entry(cut.key()).or_default();
    check.cut = Some(cut);
    check.witnesses.insert(witness);
}

/// Whether a checked plan admits an A8 answer at `key`: the database closed
/// the key with this witness.
pub(crate) fn admit_observed(policy: Option<&Policy<'_>>, key: &Digest, witness: &Witness) -> bool {
    match policy {
        Some(Policy::Discover) => true,
        Some(Policy::Checked(closed)) => closed.observed.get(key) == Some(witness),
        None => false,
    }
}

/// Whether the database closed the A8 answer at `key` for a checked plan,
/// with any witness: without that no answer can be admitted there.
pub(crate) fn closes_observed(policy: Option<&Policy<'_>>, key: &Digest) -> bool {
    matches!(policy, Some(Policy::Checked(closed)) if closed.observed.contains_key(key))
}

/// Discovery records an edit's cuts. A checked plan admits an edit that used
/// an A8 answer only when the database closed all its cuts together.
pub(crate) fn admit_group(
    policy: Option<&Policy<'_>>,
    observed: &mut Checks,
    groups: &mut BTreeSet<Group>,
    cuts: Vec<Cut>,
    used_observed: bool,
) -> bool {
    match policy {
        Some(Policy::Discover) => {
            let mut group = Group::new();
            for cut in cuts {
                let key = cut.key();
                group.insert(key);
                observed.entry(key).or_default().cut = Some(cut);
            }
            groups.insert(group);
            true
        }
        Some(Policy::Checked(closed)) => {
            !used_observed || closed.groups.contains(&cuts.iter().map(Cut::key).collect())
        }
        None => !used_observed,
    }
}

/// One step-7 finding of an admitted A8 answer, split in two so that the
/// database's records grow with its findings, not with the commands that
/// read them. `record` is the same in every command that reads the finding
/// in one configuration: the rule, the reason fleet scope gives, the
/// assumptions that waived it, the raising site, the chain opener and the
/// chain's arms, then Kiln's observed part of it (`observed={...}`: the
/// raising site's order to the cut, the obligation, and whether fleet scope
/// would refuse on it). `instance` is what names this command's entered
/// instances in it (Kiln's instance keys, whose anchored path starts in the
/// command's own files). Buffer names are replaced by input paths where the
/// unit read the buffer from exactly one. Slip derives none of it.
#[derive(Debug)]
pub(crate) struct HazardRecord {
    pub record: String,
    pub instance: String,
}

/// One command's waived findings: record -> (the keys whose admitted A8
/// answer carries it, the command's instances in it).
pub type Hazards = BTreeMap<String, (BTreeSet<Digest>, BTreeSet<String>)>;

/// The files of a unit by the name its source manager gives them, made the
/// first time a line asks and kept with the unit. A name answers a file only
/// when exactly one buffer has it.
#[derive(Debug, Default)]
pub(crate) struct FileNames {
    /// The buffers taken in so far, in [`FileId`] order.
    seen: usize,
    named: FxHashMap<String, Named>,
    /// Grows whenever a buffer made later changes what a name in `named`
    /// answers: a line written before that is not the line of now.
    changed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    /// Asked for, and no buffer had it.
    Nothing,
    One(FileId),
    Several,
}

impl FileNames {
    /// Takes in the buffers made since the last call.
    fn update(&mut self, sm: &SourceManager) {
        if sm.file_ids().count() == self.seen {
            return;
        }
        for file in sm.file_ids().skip(self.seen) {
            self.seen += 1;
            match self.named.entry(sm.file_name(file).to_owned()) {
                Entry::Vacant(entry) => {
                    entry.insert(Named::One(file));
                }
                Entry::Occupied(mut entry) => {
                    let now = match entry.get() {
                        Named::Nothing => Named::One(file),
                        Named::One(_) | Named::Several => Named::Several,
                    };
                    if entry.insert(now) != now {
                        self.changed += 1;
                    }
                }
            }
        }
    }

    /// The one file named `name`.
    fn file(&mut self, name: &str) -> Option<FileId> {
        match self.named.get(name) {
            Some(&Named::One(file)) => Some(file),
            Some(Named::Nothing | Named::Several) => None,
            None => {
                self.named.insert(name.to_owned(), Named::Nothing);
                None
            }
        }
    }

    /// The input path of the one file named `name`; `?name` when no file or
    /// more than one has the name, or the file is no input.
    fn path(&mut self, unit: &Unit<'_>, name: &str) -> String {
        self.file(name)
            .and_then(|file| unit.real_path(file))
            .map_or_else(|| format!("?{name}"), |path| String::from_utf8_lossy(path).into_owned())
    }
}

/// The waived findings of one command as they are collected. Kiln keeps the
/// findings of a unit in a table and answers a cut with ranges of its rows
/// ([`PlacementHazardCut`]); a (table, row, variant) is one finding, whichever
/// cut names it. So each is read, checked and written as a line once, a cut
/// adds its key to its ranges, and [`HazardLines::fold`] gives each line the
/// keys of the ranges that hold its row. The table ids and variants mean
/// nothing outside this process: only the lines are published.
#[derive(Debug, Default)]
pub(crate) struct HazardLines {
    rows: FxHashMap<(PlacementHazardTableId, PlacementHazardVariant), HazardRows>,
    /// Rows whose lines were written before a file name changed its answer.
    before: Vec<HazardRows>,
    /// [`FileNames::changed`] when the lines in `rows` were written.
    names: u64,
    /// The lines written, a line that is written again counted again.
    #[cfg(test)]
    written: usize,
}

/// The lines of one variant of one table's rows, and the cuts that name them.
#[derive(Debug, Default)]
struct HazardRows {
    lines: BTreeMap<usize, HazardRecord>,
    /// The rows in `lines`, as disjoint ranges: start -> end.
    known: BTreeMap<usize, usize>,
    /// A range of rows (start, end) as Kiln gave it -> the keys of its cuts.
    cuts: BTreeMap<(usize, usize), BTreeSet<Digest>>,
}

impl HazardRows {
    /// The parts of `rows` that have no line yet.
    fn unknown(&self, rows: Range<usize>) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut from = rows.start;
        // The last known range that starts at or before `rows`, then those in it.
        let first = self.known.range(..=rows.start).next_back().map_or(rows.start, |(&at, _)| at);
        for (&start, &end) in self.known.range(first..rows.end.max(first)) {
            if from < start {
                out.push(from..start);
            }
            from = from.max(end);
        }
        if from < rows.end {
            out.push(from..rows.end);
        }
        out
    }

    /// Marks `rows` as written, and joins it with the known ranges it meets.
    fn learn(&mut self, rows: Range<usize>) {
        let (mut start, mut end) = (rows.start, rows.end);
        while let Some((&at, &to)) = self.known.range(..=end).next_back().filter(|r| *r.1 >= start)
        {
            self.known.remove(&at);
            (start, end) = (start.min(at), end.max(to));
        }
        self.known.insert(start, end);
    }

    /// Adds each line with the keys of the cuts whose ranges hold its row.
    fn fold(self, hazards: &mut Hazards) {
        let mut edges: BTreeMap<usize, Vec<(bool, &BTreeSet<Digest>)>> = BTreeMap::new();
        for (&(start, end), keys) in &self.cuts {
            edges.entry(start).or_default().push((true, keys));
            edges.entry(end).or_default().push((false, keys));
        }
        // Kiln may name a row twice in one cut, so a key is counted.
        let mut open: BTreeMap<Digest, usize> = BTreeMap::new();
        let mut keys = BTreeSet::new();
        for (row, HazardRecord { record, instance }) in self.lines {
            let mut changed = false;
            while let Some(edge) = edges.first_entry().filter(|edge| *edge.key() <= row) {
                changed = true;
                for (opens, cuts) in edge.remove() {
                    for &key in cuts {
                        let count = open.entry(key).or_default();
                        *count = if opens { *count + 1 } else { count.saturating_sub(1) };
                    }
                }
            }
            if changed {
                open.retain(|_, count| *count > 0);
                keys = open.keys().copied().collect();
            }
            match hazards.entry(record) {
                btree_map::Entry::Vacant(entry) => {
                    entry.insert((keys.clone(), BTreeSet::from([instance])));
                }
                btree_map::Entry::Occupied(mut entry) => {
                    let (all, instances) = entry.get_mut();
                    all.extend(keys.iter().copied());
                    instances.insert(instance);
                }
            }
        }
    }
}

impl HazardLines {
    /// Adds the lines to `hazards`: findings with one record become one.
    pub(crate) fn fold(self, hazards: &mut Hazards) {
        for rows in self.before.into_iter().chain(self.rows.into_values()) {
            rows.fold(hazards);
        }
    }

    /// Records the waived findings of the admitted A8 answer `cut` at `key`.
    /// `false`, with nothing recorded, when the answer blocks or a finding of
    /// it has no observed record: every waived finding of an admitted A8
    /// answer carries Kiln's (P3), and one without it is not a record Slip
    /// can write.
    pub(crate) fn record(
        &mut self,
        unit: &Unit<'_>,
        cut: &PlacementHazardCut,
        key: Digest,
    ) -> bool {
        if cut.has_blocking {
            return false;
        }
        let mut names = unit.file_names();
        names.update(unit.sm());
        if self.names != names.changed {
            self.names = names.changed;
            self.before.extend(self.rows.drain().map(|(_, rows)| rows));
        }
        let table = cut.table();
        let mut fresh = Vec::new();
        for range in &cut.ranges {
            let unknown = match self.rows.get(&(table, range.variant)) {
                Some(rows) => rows.unknown(range.rows.clone()),
                None => vec![range.rows.clone()],
            };
            for row in unknown.into_iter().flatten() {
                match cut.finding(row, range.variant) {
                    Some(finding) if finding.observed.is_some() => {
                        fresh.push((range.variant, row, finding));
                    }
                    _ => return false,
                }
            }
        }
        for (variant, row, finding) in fresh {
            let line = hazard_record(unit, &mut names, &finding);
            #[cfg(test)]
            {
                self.written += 1;
            }
            self.rows.entry((table, variant)).or_default().lines.insert(row, line);
        }
        for range in &cut.ranges {
            let rows = self.rows.entry((table, range.variant)).or_default();
            rows.learn(range.rows.clone());
            rows.cuts.entry((range.rows.start, range.rows.end)).or_default().insert(key);
        }
        true
    }
}

fn hazard_record(unit: &Unit<'_>, names: &mut FileNames, hazard: &PlacementHazard) -> HazardRecord {
    let names = RefCell::new(names);
    let path = |name: &str| names.borrow_mut().path(unit, name);
    let site_of = |s: &PlacementSite| {
        format!("{}:{}@{}-{}", path(&s.file), s.line, s.byte_range.0, s.byte_range.1)
    };
    let site = |site: Option<&PlacementSite>| site.map_or_else(|| "-".to_owned(), site_of);
    let arm = |a: &PlacementHazardArm| {
        format!(
            "{}#{}.{}@{}-{}:{:?}:{:?}",
            path(&a.file),
            a.chain_id,
            a.arm_index,
            a.byte_range.0,
            a.byte_range.1,
            a.liveness,
            a.condition_text
        )
    };
    let instance = |key: &InstanceKey| {
        let mut out = path(&key.file);
        for via in &key.path {
            out.push('<');
            out.push_str(&site_of(via));
        }
        format!("{out}#{}{}", key.anchor, if key.entered { "" } else { ":unentered" })
    };
    let arms = |arms: &[PlacementHazardArm]| arms.iter().map(arm).collect::<Vec<_>>().join(" ");
    let maybe = |key: Option<&InstanceKey>| key.map_or_else(|| "-".to_owned(), instance);
    // Kiln's A8 part of the finding (P3), as Kiln states it.
    let (observed, instances) = hazard.observed.as_ref().map_or_else(
        || ("-".to_owned(), "-".to_owned()),
        |o| {
            let (obligation, of) = match &o.obligation {
                ObservedObligation::ChainState(chain) => (
                    format!(
                        "chain_state(opener={} order={:?} arms=[{}])",
                        site_of(&chain.opener),
                        chain.order,
                        arms(&chain.arms)
                    ),
                    Some(&chain.instance),
                ),
                ObservedObligation::IncludeState { instance: at, site, entered, order } => (
                    format!(
                        "include_state(site={} entered={entered} order={order:?})",
                        site_of(site)
                    ),
                    Some(at),
                ),
                ObservedObligation::Agreement => ("agreement".to_owned(), None),
            };
            (
                format!("order={:?} obligation={obligation} demoted={}", o.order, o.demoted),
                format!("raised={} obligation={}", maybe(o.instance.as_ref()), maybe(of)),
            )
        },
    );
    HazardRecord {
        record: format!(
            "{} {:?} waived={} at={} opener={} arms=[{}] observed={{{observed}}}",
            hazard.rule,
            hazard.reason,
            hazard.waived_by.tags().join("+"),
            site(hazard.raising_site.as_ref()),
            site(hazard.chain_opener.as_ref()),
            arms(&hazard.arms),
        ),
        instance: instances,
    }
}

pub fn direct(unit: &Unit<'_>, file: FileId, at: u32) -> Option<Digest> {
    Cut::of(unit, file, at).map(|cut| cut.key())
}

/// Binds one query to the original bytes and the kind of edit being certified.
pub fn location(unit: &Unit<'_>, encoder: &mut Encoder, at: Loc) -> Option<()> {
    let (file, offset) = unit.sm().offset_of(at)?;
    bind_file(unit, encoder, file)?;
    encoder.uv(u64::from(offset));
    Some(())
}

fn bind_file(unit: &Unit<'_>, enc: &mut Encoder, file: FileId) -> Option<()> {
    let input = unit.input_for_file(file)?;
    enc.bytes(&input.path);
    enc.digest(&input.content);
    Some(())
}

pub(crate) fn admit(
    unit: &Unit<'_>,
    policy: Option<&Policy<'_>>,
    observed: &mut Checks,
    keys: &[Digest],
    macros: &AssumedExternalMacros,
    arms: &AssumedObservedArms,
) -> bool {
    let Some(policy) = policy else { return arms.is_none() };
    let arms = observed_arms::canonical(unit, arms);
    match policy {
        Policy::Discover => {
            for &key in keys {
                let check = observed.entry(key).or_default();
                check.fleet = true;
                match macros {
                    AssumedExternalMacros::None => {}
                    AssumedExternalMacros::Known(names) => {
                        check.names.extend(names.iter().cloned());
                    }
                    AssumedExternalMacros::Unknown => check.incomplete = true,
                }
                if let Some(arms) = &arms {
                    check.arms.extend(arms.iter().cloned());
                } else {
                    check.incomplete = true;
                }
            }
            arms.is_some_and(|arms| arms.is_empty() || !keys.is_empty())
        }
        Policy::Checked(closed) => arms.is_some_and(|arms| {
            arms.is_empty()
                || (!keys.is_empty()
                    && keys
                        .iter()
                        .all(|key| closed.arms.get(key).is_some_and(|known| arms.is_subset(known))))
        }),
    }
}

#[cfg(test)]
mod tests {
    use kiln_driver::WaivedArmTarget;
    use slip_model::Phase;

    use super::*;
    use crate::tree::Tree;
    use crate::{ParseOptions, parse_observer_with};

    /// F2 (ii): `admit` under `Policy::Checked` rejects any waived arm outside
    /// `allowed[key]` (or for a missing key / empty key slice) and admits only
    /// when every key's allowlist covers the waived arm set.
    #[test]
    fn admit_checked_rejects_arm_outside_key_allowlist() {
        let header = "#if MODE\nint dead;\n#endif\nint ok = 1;\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-admit-checked").unwrap();
        let tree = Tree::new(
            &parent,
            "admit-checked",
            &[("h.h", header.as_bytes()), ("m.cpp", b"#define MODE 0\n#include \"h.h\"\n")],
        )
        .unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let options = ParseOptions { pp_record: true, ..Default::default() };
        let (shard, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let sm = unit.sm();
            let h_path = tree.root().join("h.h");
            let file = sm
                .file_ids()
                .find(|&f| unit.real_path(f) == Some(h_path.as_os_str().as_encoded_bytes()))
                .expect("h.h file id");
            let target = WaivedArmTarget::ConditionalArm {
                file: sm.file_name(file).to_owned(),
                chain_id: 0,
                arm_index: 0,
                byte_range: (0, 8),
                condition_text: "#if MODE".to_owned(),
            };
            let waived = AssumedObservedArms::Known(BTreeSet::from([target]));
            let canonical_arms = observed_arms::canonical(unit, &waived).expect("canonical arms");
            let key = direct(unit, file, 0).expect("cut key");
            let other_key = Digest([0xAB; 32]);
            let mut checks = Checks::new();

            // Key missing from allowlist -> refused.
            let empty_allowlist = Allowlist::new();
            assert!(!admit(
                unit,
                Some(&Policy::Checked(&Closed {
                    arms: empty_allowlist.clone(),
                    ..Closed::default()
                })),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
            ));

            // Allowlist has the arm under a different key only -> refused.
            let wrong_key = Allowlist::from([(other_key, canonical_arms.clone())]);
            assert!(!admit(
                unit,
                Some(&Policy::Checked(&Closed { arms: wrong_key.clone(), ..Closed::default() })),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
            ));

            // Allowlist has the key with an empty arm set -> refused.
            let missing_arm = Allowlist::from([(key, BTreeSet::new())]);
            assert!(!admit(
                unit,
                Some(&Policy::Checked(&Closed { arms: missing_arm.clone(), ..Closed::default() })),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
            ));

            // Allowlist covers the arm for `key` -> admitted.
            let matching = Allowlist::from([(key, canonical_arms)]);
            assert!(admit(
                unit,
                Some(&Policy::Checked(&Closed { arms: matching.clone(), ..Closed::default() })),
                &mut checks,
                &[key],
                &AssumedExternalMacros::None,
                &waived,
            ));
        })
        .unwrap();
        assert_eq!(shard.outcome.errors, 0, "{}", shard.outcome.message);
        ran.unwrap();
    }

    /// A position Kiln admits on A6 observed arms that the checked plan has not
    /// closed is Slip's refusal (`ArmsUnclosed`), never Kiln's `UnknownText`;
    /// with the arms closed for its key it is admitted.
    #[test]
    fn unclosed_arms_are_slips_refusal_not_kilns() {
        use crate::openings::{PlacementAssumptions, PlacementOptions, PlacementRefusal};
        let header = "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
                      #define WRAP }\nWRAP\n#undef WRAP\n#endif\n\
                      namespace legacy {\nint a;\nint b;\n}\n";
        let at = u32::try_from(header.find("int b;").unwrap()).unwrap();
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-arms-unclosed").unwrap();
        let tree = Tree::new(
            &parent,
            "arms-unclosed",
            &[("h.h", header.as_bytes()), ("m.cpp", b"#include \"h.h\"\n")],
        )
        .unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let a6 = PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true);
        let header_of = |unit: &Unit<'_>| {
            let h_path = tree.root().join("h.h");
            unit.sm()
                .file_ids()
                .find(|&f| unit.real_path(f) == Some(h_path.as_os_str().as_encoded_bytes()))
                .expect("h.h file id")
        };
        // Kiln admits the position on A6, waiving the arm this command skips.
        let options = ParseOptions {
            pp_record: true,
            written: true,
            placement: Some(&a6),
            ..Default::default()
        };
        let (_, arms) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let file = header_of(unit);
            let answer = kiln_driver::placement_admissible_with_options(
                unit.ast(),
                unit.sm(),
                unit.pp_record().unwrap(),
                file,
                at,
                &a6,
            )
            .expect("Kiln admits on A6");
            assert!(answer.assumptions.contains(PlacementAssumptions::A6_OBSERVED_CONFIGURATIONS));
            (
                direct(unit, file, at).unwrap(),
                observed_arms::canonical(unit, &answer.assumed_observed_arms).unwrap(),
            )
        })
        .unwrap();
        let (key, arms) = arms.unwrap();
        assert!(!arms.is_empty());
        let query = |closed: &Closed| {
            let policy = Policy::Checked(closed);
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement: Some(&a6),
                placement_checks: Some(&policy),
                ..Default::default()
            };
            let (_, answer) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                unit.placement_admissible(header_of(unit), at).map(drop)
            })
            .unwrap();
            answer.unwrap()
        };
        assert_eq!(query(&Closed::default()), Err(PlacementRefusal::ArmsUnclosed));
        let closed = Closed { arms: Allowlist::from([(key, arms)]), ..Closed::default() };
        assert_eq!(query(&closed), Ok(()));
        // Even an otherwise closed waiver cannot cover an excluded reader's cut.
        let path = tree.root().join("h.h").into_os_string().into_encoded_bytes();
        let withheld = Closed { withheld_files: BTreeSet::from([path]), ..closed };
        assert!(matches!(query(&withheld), Err(PlacementRefusal::Kiln(_))));
    }

    /// The answer of [`FileNames::path`] by a walk over every buffer.
    fn walked(unit: &Unit<'_>, name: &str) -> String {
        let sm = unit.sm();
        let mut found = sm.file_ids().filter(|&f| sm.file_name(f) == name);
        match (found.next(), found.next()) {
            (Some(file), None) => unit
                .real_path(file)
                .map_or_else(|| format!("?{name}"), |p| String::from_utf8_lossy(p).into_owned()),
            _ => format!("?{name}"),
        }
    }

    /// `spec/landed/migrate/WP-1001.md`, the name table: a name that one
    /// input has answers its path; a name of no buffer, of two, or of a
    /// buffer that is no input answers `?name`. A buffer made after the
    /// table is taken in, and `changed` grows when it alters an answer.
    #[test]
    fn a_file_name_answers_its_one_input_path() {
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-file-names").unwrap();
        let tree = Tree::new(
            &parent,
            "file-names",
            &[("h.h", b"int a;\n"), ("m.cpp", b"#include \"h.h\"\nint b;\n")],
        )
        .unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let options = ParseOptions { pp_record: true, ..Default::default() };
        let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let sm = unit.sm();
            let path = tree.root().join("h.h").to_string_lossy().into_owned();
            let header = sm
                .file_ids()
                .find(|&f| unit.real_path(f) == Some(path.as_bytes()))
                .map(|f| sm.file_name(f).to_owned())
                .expect("h.h");
            let (absent, virt) = ("nowhere.h", "<virtual>");
            let mut names = FileNames::default();
            let mut ask = |name: &str| {
                names.update(sm);
                let answer = names.path(unit, name);
                assert_eq!(answer, walked(unit, name));
                (answer, names.changed)
            };
            for file in sm.file_ids() {
                ask(sm.file_name(file));
            }
            let (one, before) = ask(&header);
            assert_eq!(one, path);
            assert_eq!(ask(absent), (format!("?{absent}"), before));

            // A buffer with a new name changes no earlier answer.
            sm.add_virtual(virt, String::new()).unwrap();
            assert_eq!(ask(virt), (format!("?{virt}"), before));
            // A second buffer of a name, and a first of one asked before, do.
            sm.add_virtual(&header, String::new()).unwrap();
            assert_eq!(ask(&header), (format!("?{header}"), before + 1));
            sm.add_virtual(absent, String::new()).unwrap();
            assert_eq!(ask(absent).1, before + 2);
            // A third changes nothing.
            sm.add_virtual(&header, String::new()).unwrap();
            assert_eq!(ask(&header), (format!("?{header}"), before + 2));
        })
        .unwrap();
        ran.unwrap();
    }

    /// `spec/landed/migrate/WP-1001.md`, the lines: a finding that several
    /// cuts carry is written once, and the folded records, keys and
    /// instances are those of writing it again for every cut, also when a
    /// buffer made in between takes a name its one file.
    #[test]
    fn a_waived_finding_is_written_once_for_all_its_cuts() {
        use crate::openings::PlacementOptions;
        // The arm that is not taken opens and closes a namespace through one
        // macro name: the observed-unit claim waives it for every cut after it.
        let header = "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
                      #define WRAP }\nWRAP\n#endif\n\
                      namespace legacy {\nint a;\nint b;\nint c;\nint d;\n}\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-hazard-lines").unwrap();
        let tree = Tree::new(
            &parent,
            "hazard-lines",
            &[("h.h", header.as_bytes()), ("m.cpp", b"#include \"h.h\"\n")],
        )
        .unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let options = ParseOptions { pp_record: true, written: true, ..Default::default() };
        let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            assert_eq!(unit.errors(), 0);
            let sm = unit.sm();
            let path = tree.root().join("h.h").into_os_string().into_encoded_bytes();
            let file = sm.file_ids().find(|&f| unit.real_path(f) == Some(path.as_slice())).unwrap();
            let a8 = PlacementOptions::off().with_observed_unit_scope();
            let record = unit.pp_record().unwrap();
            let cuts = ["int a;", "int b;", "int c;", "int d;"].map(|text| {
                let at = u32::try_from(header.find(text).unwrap()).unwrap();
                let report = kiln_driver::placement_hazards(unit.ast(), sm, record, file, at, &a8);
                assert!(report.verdict.is_ok(), "{text}: {:?}", report.verdict);
                let cut = kiln_driver::placement_hazard_cut(unit.ast(), sm, record, file, at, &a8);
                (direct(unit, file, at).unwrap(), cut, report)
            });
            let count = cuts[0].2.waived_hazards().count();
            assert!(count > 0, "the program has a waived finding");
            let (mut lines, mut again) = (HazardLines::default(), Hazards::new());
            for (n, (key, cut, report)) in cuts.iter().enumerate() {
                if n == 3 {
                    sm.add_virtual(sm.file_name(file), String::new()).unwrap();
                }
                assert_eq!(report.waived_hazards().count(), count);
                assert!(lines.record(unit, cut, *key));
                for hazard in report.waived_hazards() {
                    let mut names = FileNames::default();
                    names.update(sm);
                    let text = hazard_record(unit, &mut names, hazard);
                    let entry = again.entry(text.record).or_default();
                    entry.0.insert(*key);
                    entry.1.insert(text.instance);
                }
                // Once for the first three cuts, once more under the changed name.
                assert_eq!(lines.written, if n < 3 { count } else { 2 * count });
            }

            let mut folded = Hazards::new();
            lines.fold(&mut folded);
            assert_eq!(folded, again);
            assert!(folded.values().any(|(keys, _)| keys.len() == 3), "{folded:?}");
        })
        .unwrap();
        ran.unwrap();
    }

    /// The [`Hazards`] of `reports`, each finding of each written again: what
    /// the table's rows must give (`spec/landed/migrate/WP-1001.md`, "The
    /// table").
    fn written_again(
        unit: &Unit<'_>,
        reports: &[(Digest, kiln_driver::PlacementHazardReport)],
    ) -> Hazards {
        let mut names = FileNames::default();
        names.update(unit.sm());
        let mut out = Hazards::new();
        for (key, report) in reports {
            for hazard in report.waived_hazards() {
                let text = hazard_record(unit, &mut names, hazard);
                let entry = out.entry(text.record).or_default();
                entry.0.insert(*key);
                entry.1.insert(text.instance);
            }
        }
        out
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": what a checked plan
    /// keeps from the ranges of its cuts is what the whole report of every
    /// cut gives, for cuts inside and outside a conditional chain, after a
    /// header that is entered twice, and beside a cut that Kiln refuses. A
    /// cut asked again gets the same answer, and Kiln is not asked.
    #[test]
    fn the_rows_of_the_table_are_the_findings_of_every_cut() {
        use crate::openings::PlacementOptions;
        let hidden = "#ifdef OPTIONAL\nnamespace hidden {\n#endif\n";
        let chain = format!(
            "{hidden}namespace legacy {{\nint a;\n#ifndef MISSING\nint b;\n#ifdef MORE\n\
             namespace more {{\n#endif\nint c;\n#endif\nint d;\n}}\n"
        );
        let twice = "#include \"t.h\"\nnamespace legacy {\nint a;\n}\n#include \"t.h\"\n\
             namespace legacy {\nint b;\nint c;\n}\n"
            .to_owned();
        let refused = format!("{hidden}namespace legacy {{\nint a;\nint b;\n}}\n");
        // The program, its cuts that Kiln admits, and those that it refuses.
        let programs = [
            ("chain", &chain, &["int a;", "int b;", "int c;", "int d;"][..], &[][..]),
            ("twice", &twice, &["int a;", "int b;", "int c;"][..], &[][..]),
            ("refused", &refused, &["int a;", "int b;"][..], &["a;", "b;"][..]),
        ];
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-hazard-table").unwrap();
        for (name, source, admitted, not) in programs {
            let files = [("m.cpp", source.as_bytes()), ("t.h", hidden.as_bytes())];
            let tree = Tree::new(&parent, name, &files).unwrap();
            let observer = tree.observer("m.cpp", "c++17", &[]);
            let at = |text: &str| u32::try_from(source.find(text).unwrap()).unwrap();
            let under = |policy: &Policy<'_>, check: &mut (dyn FnMut(&Unit<'_>, FileId) + Send)| {
                let options = ParseOptions {
                    pp_record: true,
                    written: true,
                    placement_checks: Some(policy),
                    ..Default::default()
                };
                parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                    assert_eq!(unit.errors(), 0, "{name}");
                    check(unit, unit.main_file().unwrap());
                })
                .unwrap()
                .1
                .unwrap();
            };
            // What the database would close: every cut's witness. A refused
            // cut has none, so it gets that of another cut.
            let mut closed = Closed::default();
            under(&Policy::Discover, &mut |unit, file| {
                for text in admitted {
                    unit.placement_admissible_with_evidence(file, at(text)).ok();
                }
                for (key, check) in unit.take_placement_discovery().checks {
                    if let Some(witness) = check.witnesses.into_iter().next() {
                        closed.observed.insert(key, witness);
                    }
                }
                assert_eq!(closed.observed.len(), admitted.len(), "{name}");
                let any = closed.observed.values().next().unwrap().clone();
                for text in not {
                    closed.observed.insert(direct(unit, file, at(text)).unwrap(), any.clone());
                }
            });
            under(&Policy::Checked(&closed), &mut |unit, file| {
                let a8 = PlacementOptions::off().with_observed_unit_scope();
                let (ast, sm, pp) = (unit.ast(), unit.sm(), unit.pp_record().unwrap());
                let mut reports = Vec::new();
                for text in admitted {
                    let cut = kiln_driver::placement_hazard_cut(ast, sm, pp, file, at(text), &a8);
                    assert!(!cut.ranges.is_empty(), "{name}: {text} has findings");
                    let report = cut.materialize();
                    assert_eq!(
                        report,
                        kiln_driver::placement_hazards(ast, sm, pp, file, at(text), &a8)
                    );
                    reports.push((direct(unit, file, at(text)).unwrap(), report));
                }
                let asked = || crate::parse::OBSERVED_ASKED.get();
                let before = asked();
                for text in not {
                    assert!(unit.placement_admissible_with_evidence(file, at(text)).is_err());
                }
                assert_eq!(asked() - before, not.len());
                for round in 0..2 {
                    for (text, (_, report)) in admitted.iter().zip(&reports) {
                        let answer = unit.placement_admissible_with_evidence(file, at(text));
                        assert_eq!(answer.as_ref().ok(), report.verdict.as_ref().ok(), "{text}");
                        let direct = kiln_driver::placement_admissible_with_options(
                            ast,
                            sm,
                            pp,
                            file,
                            at(text),
                            &a8,
                        );
                        assert_eq!(answer.ok(), direct.ok(), "{name}: {text}");
                    }
                    assert_eq!(asked() - before, not.len() + admitted.len(), "round {round}");
                }
                let hazards = unit.take_placement_discovery().hazards;
                assert_eq!(hazards, written_again(unit, &reports), "{name}");
                assert!(hazards.values().any(|(keys, _)| keys.len() > 1), "{name}: {hazards:?}");
                if name == "twice" {
                    // The two entries of one text are two findings.
                    let instances: BTreeSet<_> =
                        hazards.values().flat_map(|(_, instances)| instances).collect();
                    assert_eq!((hazards.len(), instances.len()), (2, 2), "{hazards:#?}");
                }
            });
        }
    }


    struct Rng(u64);
    impl Rng {
        fn n(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }
    }

    fn zz_body(rng: &mut Rng, next: &mut u32, depth: u32, includes: bool, out: &mut String) {
        let items = 2 + rng.n(4);
        for _ in 0..items {
            match rng.n(if depth > 2 { 4 } else { 12 }) {
                0 | 1 => {
                    *next += 1;
                    out.push_str(&format!("int v{next};\n"));
                }
                2 => {
                    let cond = ["#ifdef OPTIONAL", "#ifndef PRESENT", "#if EXT_VAL > 1", "#if defined(EXT_FLAG)"]
                        [rng.n(4) as usize];
                    let inner = ["namespace hidden {", "}", "#include \"ext_missing.h\"", "#define namespace struct"]
                        [rng.n(2) as usize];
                    out.push_str(&format!("{cond}\n{inner}\n#endif\n"));
                }
                3 => {
                    if includes && depth < 2 {
                        out.push_str(if rng.n(3) == 0 { "#include \"h.h\"\n" } else { "#include \"t.h\"\n" });
                    }
                }
                4 => {
                    *next += 1;
                    let ns = *next;
                    out.push_str(&format!("namespace n{ns} {{\n"));
                    zz_body(rng, next, depth + 1, includes, out);
                    out.push_str("}\n");
                }
                5 => {
                    let cond = ["#ifndef MISSING", "#ifdef PRESENT", "#if EXT_VAL < 1", "#if !defined(EXT_FLAG)", "#ifdef __cplusplus", "#if 1", "#if 0"]
                        [rng.n(7) as usize];
                    out.push_str(&format!("{cond}\n"));
                    zz_body(rng, next, depth + 1, includes, out);
                    if rng.n(2) == 0 {
                        out.push_str("#else\n");
                        zz_body(rng, next, depth + 1, includes, out);
                    }
                    out.push_str("#endif\n");
                }
                6 => {
                    *next += 1;
                    let ns = *next;
                    out.push_str(&format!(
                        "#ifdef OPTIONAL\n#define OPEN{ns} namespace other {{\n#else\n#define OPEN{ns} namespace w{ns} {{\n#endif\nOPEN{ns}\n"
                    ));
                    zz_body(rng, next, depth + 1, includes, out);
                    out.push_str("}\n");
                }
                7 => {
                    out.push_str("#ifdef EXT_FLAG\n#define LAB 1\n#endif\n#ifdef LAB\n#endif\n");
                }
                _ => {
                    *next += 1;
                    out.push_str(&format!("int v{next};\n"));
                }
            }
        }
    }

    #[test]
    fn zz_table_rows_equal_reports_at_random_cuts() {
        use crate::openings::PlacementOptions;
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-zz-diff").unwrap();
        let from: u64 = std::env::var("ZZ_FROM").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
        let to: u64 = std::env::var("ZZ_TO").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
        let started = std::time::Instant::now();
        let (mut programs, mut skipped, mut recorded, mut refused, mut mixed, mut header_cuts, mut lines_total) =
            (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        for seed in from..to {
            if started.elapsed().as_secs() > 420 {
                eprintln!("zz: time stop at seed {seed}");
                break;
            }
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let mut next = 0;
            let mut main = String::new();
            if rng.n(2) == 0 {
                main.push_str("#define PRESENT 1\n");
            }
            zz_body(&mut rng, &mut next, 0, true, &mut main);
            main.push_str("#include \"t.h\"\nint last_a;\nint last_b;\n");
            let t = [
                "#ifdef OPTIONAL\nnamespace hidden {\n#endif\n",
                "#ifndef T_ONCE\n#define T_ONCE\n#ifdef OPTIONAL\n}\n#endif\n#else\n#ifdef EXT_FLAG\nnamespace x {\n#endif\n#endif\n",
                "#if EXT_VAL > 1\nnamespace hidden {\n#endif\n#ifdef OPTIONAL\n#endif\n",
            ][rng.n(3) as usize]
                .to_owned();
            let mut h = String::from("#pragma once\n");
            let mut hnext = 1000;
            zz_body(&mut rng, &mut hnext, 1, false, &mut h);
            let files = [("m.cpp", main.as_bytes()), ("t.h", t.as_bytes()), ("h.h", h.as_bytes())];
            let tree = Tree::new(&parent, &format!("s{seed}"), &files).unwrap();
            let args: &[&str] = if rng.n(2) == 0 { &[] } else { &["-DEXT_VAL=2"] };
            let observer = tree.observer("m.cpp", "c++17", args);
            let offsets = |s: &str| {
                s.match_indices("int ").map(|(i, _)| u32::try_from(i).unwrap()).collect::<Vec<_>>()
            };
            let main_cuts = offsets(&main);
            let h_cuts = offsets(&h);
            let h_path = tree.root().join("h.h");
            let files_of = |unit: &Unit<'_>| {
                let main_file = unit.main_file().unwrap();
                let mut all: Vec<(FileId, u32)> =
                    main_cuts.iter().map(|&o| (main_file, o)).collect();
                let sm = unit.sm();
                if let Some(f) = sm
                    .file_ids()
                    .find(|&f| unit.real_path(f) == Some(h_path.as_os_str().as_encoded_bytes()))
                {
                    all.extend(h_cuts.iter().map(|&o| (f, o)));
                }
                (main_file, all)
            };
            let mut closed = Closed::default();
            let mut ok_unit = false;
            {
                let options = ParseOptions {
                    pp_record: true,
                    written: true,
                    placement_checks: Some(&Policy::Discover),
                    ..Default::default()
                };
                let parsed = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                    if unit.errors() != 0 {
                        return;
                    }
                    ok_unit = true;
                    let (_, cuts) = files_of(unit);
                    for &(f, o) in &cuts {
                        unit.placement_admissible_with_evidence(f, o).ok();
                    }
                    for (key, check) in unit.take_placement_discovery().checks {
                        if let Some(w) = check.witnesses.into_iter().next() {
                            closed.observed.insert(key, w);
                        }
                    }
                    if let Some(any) = closed.observed.values().next().cloned() {
                        for &(f, o) in &cuts {
                            if let Some(key) = direct(unit, f, o) {
                                closed.observed.entry(key).or_insert_with(|| any.clone());
                            }
                        }
                    }
                });
                parsed.unwrap().1.unwrap();
            }
            if !ok_unit || closed.observed.is_empty() {
                skipped += 1;
                continue;
            }
            programs += 1;
            let policy = Policy::Checked(&closed);
            let second = PlacementOptions::with_a5_discover_all();
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(&policy),
                fact_placement: Some(crate::PlacementPolicy {
                    options: &second,
                    checks: Some(Policy::Checked(&closed)),
                }),
                ..Default::default()
            };
            let mut order: Vec<(u64, u64)> = Vec::new();
            for i in 0..(main_cuts.len() + h_cuts.len()) as u64 {
                for which in 0..2 {
                    for _ in 0..1 + rng.n(2) {
                        order.push((i, which));
                    }
                }
            }
            for i in (1..order.len()).rev() {
                let j = rng.n(i as u64 + 1) as usize;
                order.swap(i, j);
            }
            let parsed = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                let (_, cuts) = files_of(unit);
                let (ast, sm, pp) = (unit.ast(), unit.sm(), unit.pp_record().unwrap());
                let mut reports = Vec::new();
                let mut seen = BTreeSet::new();
                let mut first: BTreeMap<(u64, u64), Option<kiln_driver::PlacementEvidence>> =
                    BTreeMap::new();
                let mut used = [false; 2];
                for &(i, which) in &order {
                    let Some(&(f, o)) = cuts.get(i as usize) else { continue };
                    let answer = if which == 0 {
                        unit.placement_admissible_with_evidence(f, o)
                    } else {
                        unit.fact_placement_at(f, o)
                    };
                    let answer = answer.ok();
                    match first.get(&(i, which)) {
                        Some(before) => assert_eq!(before, &answer, "seed {seed} repeat {i} {which}"),
                        None => {
                            first.insert((i, which), answer.clone());
                        }
                    }
                    let base_opts = if which == 0 { PlacementOptions::off() } else { second.clone() };
                    let a8 = base_opts.clone().with_observed_unit_scope();
                    let Some(answer) = answer else {
                        refused += 1;
                        let fleet = kiln_driver::placement_admissible_with_options(
                            ast, sm, pp, f, o, &base_opts,
                        );
                        let observed = kiln_driver::placement_admissible_with_options(
                            ast, sm, pp, f, o, &a8,
                        );
                        if fleet.is_err() {
                            if let (Ok(ob), Some(key)) = (observed, direct(unit, f, o)) {
                                let w = ob.observed.as_ref().map(Witness::of);
                                assert_ne!(
                                    closed.observed.get(&key),
                                    w.as_ref(),
                                    "seed {seed}: refused though closed, cut {i} {which}"
                                );
                            }
                        }
                        continue;
                    };
                    if answer.observed.is_none() {
                        continue;
                    }
                    let direct_answer =
                        kiln_driver::placement_admissible_with_options(ast, sm, pp, f, o, &a8);
                    assert_eq!(direct_answer.as_ref().ok(), Some(&answer), "seed {seed} verdict");
                    let key = direct(unit, f, o).unwrap();
                    if seen.insert(key) {
                        let report = kiln_driver::placement_hazards(ast, sm, pp, f, o, &a8);
                        assert_eq!(report.verdict.as_ref().ok(), Some(&answer), "seed {seed}");
                        assert!(report.blocking_hazards().next().is_none(), "seed {seed} blocking");
                        assert!(
                            report.waived_hazards().all(|h| h.observed.is_some()),
                            "seed {seed} unobserved"
                        );
                        recorded += 1;
                        used[which as usize] = true;
                        if (i as usize) >= main_cuts.len() {
                            header_cuts += 1;
                        }
                        reports.push((key, report));
                    }
                }
                if used[0] && used[1] {
                    mixed += 1;
                }
                let hazards = unit.take_placement_discovery().hazards;
                let want = written_again(unit, &reports);
                lines_total += want.len();
                assert_eq!(hazards, want, "seed {seed}\nmain:\n{main}\nt.h:\n{t}\nh.h:\n{h}");
            });
            parsed.unwrap().1.unwrap();
        }
        eprintln!(
            "zz: programs {programs} skipped {skipped} recorded-cuts {recorded} header-cuts {header_cuts} refused-asks {refused} units-with-both-option-sets {mixed} hazard-lines {lines_total}"
        );
        assert!(programs > 0 && recorded > 0);
    }

    #[test]
    fn zz_a_cut_asked_again_asks_the_front_end_nothing() {
        let source = "#ifdef OPTIONAL\nnamespace hidden {\n#endif\nnamespace legacy {\nint a;\n}\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-zz-repeat").unwrap();
        let tree = Tree::new(&parent, "repeat", &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let at = u32::try_from(source.find("int a;").unwrap()).unwrap();
        let under = |policy: &Policy<'_>, check: &mut (dyn FnMut(&Unit<'_>, FileId) + Send)| {
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(policy),
                ..Default::default()
            };
            parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                check(unit, unit.main_file().unwrap());
            })
            .unwrap()
            .1
            .unwrap();
        };
        let mut closed = Closed::default();
        under(&Policy::Discover, &mut |unit, file| {
            unit.placement_admissible_with_evidence(file, at).ok();
            for (key, check) in unit.take_placement_discovery().checks {
                if let Some(witness) = check.witnesses.into_iter().next() {
                    closed.observed.insert(key, witness);
                }
            }
        });
        under(&Policy::Checked(&closed), &mut |unit, file| {
            let count =
                || (crate::parse::ZZ_FLEET_ASKED.get(), crate::parse::OBSERVED_ASKED.get());
            let start = count();
            assert!(unit.placement_admissible_with_evidence(file, at).unwrap().observed.is_some());
            let first = count();
            assert!(unit.placement_admissible_with_evidence(file, at).unwrap().observed.is_some());
            let second = count();
            eprintln!(
                "zz-repeat: first ask fleet {} observed {}; same ask again fleet {} observed {}",
                first.0 - start.0,
                first.1 - start.1,
                second.0 - first.0,
                second.1 - first.1
            );
            assert_eq!(second, first, "the same cut asked again reached the front end");
        });
    }

    #[test]
    fn zz_repeat_clauses() {
        let source = "int z;\n#ifdef OPTIONAL\nnamespace hidden {\n#endif\nnamespace legacy {\nint a;\n}\nint b;\n";
        let first = u32::try_from(source.find("int z;").unwrap()).unwrap();
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-zz-clauses").unwrap();
        let tree = Tree::new(&parent, "clauses", &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let at = u32::try_from(source.find("int a;").unwrap()).unwrap();
        let other = u32::try_from(source.find("int b;").unwrap()).unwrap();
        let under = |policy: &Policy<'_>, check: &mut (dyn FnMut(&Unit<'_>, FileId) + Send)| {
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(policy),
                ..Default::default()
            };
            parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                check(unit, unit.main_file().unwrap());
            })
            .unwrap()
            .1
            .unwrap();
        };
        let mut closed = Closed::default();
        under(&Policy::Discover, &mut |unit, file| {
            unit.placement_admissible_with_evidence(file, at).ok();
            for (key, check) in unit.take_placement_discovery().checks {
                if let Some(witness) = check.witnesses.into_iter().next() {
                    closed.observed.insert(key, witness);
                }
            }
        });
        under(&Policy::Checked(&closed), &mut |unit, file| {
            let count =
                || (crate::parse::ZZ_FLEET_ASKED.get(), crate::parse::OBSERVED_ASKED.get());
            for (name, offset) in [("unclosed", other), ("unclosed again", other), ("fleet-admitted", first), ("fleet-admitted again", first)] {
                let start = count();
                let admitted = unit.placement_admissible_with_evidence(file, offset).is_ok();
                let end = count();
                eprintln!(
                    "zz-clauses {name}: admitted {admitted} fleet {} observed {}",
                    end.0 - start.0,
                    end.1 - start.1
                );
            }
        });
    }

    #[test]
    fn zz_two_option_sets_keep_their_own_rows() {
        use crate::openings::PlacementOptions;
        let header = "#pragma once\nint h0;\n#ifdef OPTIONAL\nnamespace other {\n#endif\nint h1;\n";
        let source = "#ifdef OPTIONAL\nnamespace hidden {\n#endif\nint a;\n#include \"h.h\"\nint b;\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-zz-two").unwrap();
        let files = [("m.cpp", source.as_bytes()), ("h.h", header.as_bytes())];
        let tree = Tree::new(&parent, "two", &files).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let h_path = tree.root().join("h.h");
        let at = |unit: &Unit<'_>, t: &str| {
            let sm = unit.sm();
            if let Some(o) = source.find(t) {
                (unit.main_file().unwrap(), u32::try_from(o).unwrap())
            } else {
                let f = sm
                    .file_ids()
                    .find(|&f| unit.real_path(f) == Some(h_path.as_os_str().as_encoded_bytes()))
                    .unwrap();
                (f, u32::try_from(header.find(t).unwrap()).unwrap())
            }
        };
        for (x, y) in [("int h1;", "int a;")] {
            let mut closed = Closed::default();
            let discover = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(&Policy::Discover),
                ..Default::default()
            };
            parse_observer_with(&observer, Phase::Map, 0, discover, |unit| {
                for t in [x, y] {
                    let (file, o) = at(unit, t);
                    unit.placement_admissible_with_evidence(file, o).ok();
                }
                for (key, check) in unit.take_placement_discovery().checks {
                    if let Some(w) = check.witnesses.into_iter().next() {
                        closed.observed.insert(key, w);
                    }
                }
            })
            .unwrap()
            .1
            .unwrap();
            let policy = Policy::Checked(&closed);
            let second = PlacementOptions::with_a5_discover_all();
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(&policy),
                fact_placement: Some(crate::PlacementPolicy {
                    options: &second,
                    checks: Some(Policy::Checked(&closed)),
                }),
                ..Default::default()
            };
            parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                let (ast, sm, pp) = (unit.ast(), unit.sm(), unit.pp_record().unwrap());
                let first = unit.placement_admissible_with_evidence(at(unit, x).0, at(unit, x).1);
                let other = unit.fact_placement_at(at(unit, y).0, at(unit, y).1);
                let mut reports = Vec::new();
                for (answer, t, opts) in [(first, x, PlacementOptions::off()), (other, y, second.clone())] {
                    if answer.ok().is_some_and(|a| a.observed.is_some()) {
                        let a8 = opts.with_observed_unit_scope();
                        let (file, o) = at(unit, t);
                        reports.push((
                            direct(unit, file, o).unwrap(),
                            kiln_driver::placement_hazards(ast, sm, pp, file, o, &a8),
                        ));
                    }
                }
                eprintln!("zz-two: {x} then {y}: {} recorded cuts", reports.len());
                let got = unit.take_placement_discovery().hazards;
                assert_eq!(got, written_again(unit, &reports), "{x} then {y}");
            })
            .unwrap()
            .1
            .unwrap();
        }
    }

    #[test]
    fn zz_fuzz_ranges_against_rows() {
        let mut rng = Rng(0x1234_5678_9abc_def1);
        for round in 0..40_000 {
            let mut rows = HazardRows::default();
            let mut naive = Hazards::new();
            let cuts = 1 + rng.n(6);
            let width = 2 + rng.n(14) as usize;
            for n in 0..cuts {
                let key = Digest([u8::try_from(n % 4).unwrap(); 32]);
                for _ in 0..1 + rng.n(4) {
                    let start = rng.n(width as u64) as usize;
                    let end = start + rng.n((width - start) as u64 + 1) as usize;
                    let range = start..end;
                    for row in rows.unknown(range.clone()).into_iter().flatten() {
                        assert!(!rows.lines.contains_key(&row), "round {round}: row read twice");
                        let record = HazardRecord { record: format!("r{}", row % 5), instance: row.to_string() };
                        rows.lines.insert(row, record);
                    }
                    rows.learn(range.clone());
                    rows.cuts.entry((range.start, range.end)).or_default().insert(key);
                    for row in range {
                        let e = naive.entry(format!("r{}", row % 5)).or_default();
                        e.0.insert(key);
                        e.1.insert(row.to_string());
                    }
                }
            }
            let mut folded = Hazards::new();
            rows.fold(&mut folded);
            assert_eq!(folded, naive, "round {round}");
        }
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": a session's cut is kept
    /// from the same rows, and gives what its whole report gives.
    #[test]
    fn a_session_keeps_the_findings_of_its_cuts() {
        use crate::kiln::ast::{NsCounterfactual, NsRef};
        let source = "#ifdef OPTIONAL\nnamespace hidden {\n#endif\n\
                      namespace origin { int one(); }\nnamespace dest {\nint x;\n}\n";
        let at = u32::try_from(source.find("int x;").unwrap()).unwrap();
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-session-rows").unwrap();
        let tree = Tree::new(&parent, "session-rows", &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let certify = |policy: &Policy<'_>| {
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(policy),
                ..Default::default()
            };
            let (_, answer) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                let (ast, sm) = (unit.ast(), unit.sm());
                let file = unit.main_file().unwrap();
                let mut openings = ast.namespace_defs();
                let (from, to) = (openings.next().unwrap().decl, openings.next().unwrap().decl);
                let one = ast.decls.members(from).next().unwrap();
                let add = [(NsRef::Real(to), one)];
                let remove = [(NsRef::Real(from), one)];
                let cf = NsCounterfactual { add: &add, remove: &remove, ..NsCounterfactual::NONE };
                let (options, _) = unit.observed_session_options().expect("an A8 policy");
                let binding = [(one, sm.loc(file, at))];
                let session = kiln_driver::RequalSession::with_placements_options(
                    ast,
                    sm,
                    unit.pp_record().unwrap(),
                    &cf,
                    &binding,
                    &options,
                )
                .expect("an A8 session");
                let key = direct(unit, file, at).unwrap();
                let witness = Witness::of(&session.observed_placements()[0]);
                assert!(unit.certify_observed_session(&session));
                let again = written_again(unit, &[(key, session.placement_hazards(file, at))]);
                let kept = unit.take_placement_discovery();
                (key, witness, kept.groups, kept.hazards, again)
            })
            .unwrap();
            answer.unwrap()
        };
        let (key, witness, groups, ..) = certify(&Policy::Discover);
        let closed =
            Closed { observed: BTreeMap::from([(key, witness)]), groups, ..Closed::default() };
        let (.., hazards, again) = certify(&Policy::Checked(&closed));
        assert!(!hazards.is_empty());
        assert_eq!(hazards, again);
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": each row is written
    /// once, and gets the keys of all ranges that hold it, however the ranges
    /// meet, nest, repeat or leave a gap.
    #[test]
    fn a_row_has_the_keys_of_the_ranges_that_hold_it() {
        let ranges: [&[(usize, usize)]; 7] = [
            &[(4, 9)],
            &[(0, 3)],
            &[(2, 6), (12, 13)],
            &[(4, 9)],
            &[(3, 4), (3, 5)],
            &[(9, 12)],
            &[(0, 14)],
        ];
        // Rows 5 and 10 are one record with two instances.
        let record_of = |row: usize| format!("record {}", if row == 10 { 5 } else { row });
        let mut rows = HazardRows::default();
        let (mut written, mut naive) = (Vec::new(), Hazards::new());
        for (n, cut) in (0_u8..).zip(ranges) {
            let key = Digest([n; 32]);
            for range in cut.iter().map(|&(start, end)| start..end) {
                for row in rows.unknown(range.clone()).into_iter().flatten() {
                    written.push(row);
                    let (record, instance) = (record_of(row), row.to_string());
                    rows.lines.insert(row, HazardRecord { record, instance });
                }
                rows.learn(range.clone());
                rows.cuts.entry((range.start, range.end)).or_default().insert(key);
                for row in range.clone() {
                    let entry = naive.entry(record_of(row)).or_default();
                    entry.0.insert(key);
                    entry.1.insert(row.to_string());
                }
            }
        }
        written.sort_unstable();
        assert_eq!(written, (0..14).collect::<Vec<_>>(), "each row once");
        assert_eq!(rows.known, BTreeMap::from([(0, 14)]));
        let mut folded = Hazards::new();
        rows.fold(&mut folded);
        assert_eq!(folded, naive);
    }

    /// C2: a command that does not read the cut's file, but whose record has
    /// a gap (here a named module imported from its image), may have read the
    /// file through that gap: it gives no liveness (`record_gap`), never
    /// `Unread`. A command with a complete record that does not read the
    /// file gives `Unread`.
    #[test]
    fn a_record_gap_gives_no_liveness() {
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-liveness-gap").unwrap();
        let tree = Tree::new(
            &parent,
            "liveness-gap",
            &[
                ("m.cppm", b"export module m;\nexport int v = 42;\n"),
                ("main.cpp", b"import m;\nint f() { return v; }\n"),
                ("plain.cpp", b"int g() { return 0; }\n"),
                ("h.h", b"namespace legacy {\nint a;\n}\n"),
            ],
        )
        .unwrap();
        let root = tree.root().to_string_lossy().into_owned();
        let (module, image) = (format!("{root}/m.cppm"), format!("{root}/m.pcm"));
        crate::tree::run_kiln(&[
            "-std=c++20",
            "-fkiln-bmi-image",
            "-fkiln-reproducible-time",
            "--precompile",
            &module,
            "-o",
            &image,
        ])
        .expect("module image");
        let cut =
            Cut { path: format!("{root}/h.h").into_bytes(), content: Digest([0; 32]), offset: 19 };
        let options = ParseOptions { pp_record: true, written: true, ..Default::default() };
        let liveness_in = |main: &str, args: &[&str]| {
            let observer = tree.observer(main, "c++20", args);
            let (_, answer) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                assert_eq!(unit.errors(), 0);
                liveness(unit, &cut)
            })
            .unwrap();
            answer.unwrap()
        };
        let mapping = format!("-fmodule-file=m={image}");
        assert_eq!(
            liveness_in("main.cpp", &["-fkiln-bmi-image", &mapping]),
            Liveness::Unknown("record_gap".to_owned())
        );
        assert_eq!(liveness_in("plain.cpp", &[]), Liveness::Unread);
    }

    /// C5 for sessions: a checked plan admits an A8 requalification session
    /// only with its group closed, even when the database closed every
    /// observed position with the session's witness.
    #[test]
    fn an_observed_session_needs_its_closed_group() {
        use crate::kiln::ast::{NsCounterfactual, NsRef};
        let source = "namespace origin { int one(); }\nnamespace dest {\nint x;\n}\n";
        let at = u32::try_from(source.find("int x;").unwrap()).unwrap();
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-session-group").unwrap();
        let tree = Tree::new(&parent, "session-group", &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        // Certifies the session that moves `one` to `x` under `policy`: the
        // verdict, the session's observations and the groups discovery kept.
        let certify = |policy: &Policy<'_>| {
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(policy),
                ..Default::default()
            };
            let (_, answer) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                let (ast, sm) = (unit.ast(), unit.sm());
                let file = unit.main_file().unwrap();
                let mut openings = ast.namespace_defs();
                let (from, to) = (openings.next().unwrap().decl, openings.next().unwrap().decl);
                let one = ast.decls.members(from).next().unwrap();
                let add = [(NsRef::Real(to), one)];
                let remove = [(NsRef::Real(from), one)];
                let cf = NsCounterfactual { add: &add, remove: &remove, ..NsCounterfactual::NONE };
                let placements = [(one, sm.loc(file, at))];
                let (options, _) = unit.observed_session_options().expect("an A8 policy");
                let session = kiln_driver::RequalSession::with_placements_options(
                    ast,
                    sm,
                    unit.pp_record().unwrap(),
                    &cf,
                    &placements,
                    &options,
                )
                .expect("an A8 session");
                let witnesses: BTreeMap<Digest, Witness> = session
                    .observed_placements()
                    .iter()
                    .map(|p| (Cut::of(unit, file, p.witness.offset).unwrap().key(), Witness::of(p)))
                    .collect();
                let certified = unit.certify_observed_session(&session);
                (certified, witnesses, unit.take_placement_discovery().groups)
            })
            .unwrap();
            answer.unwrap()
        };
        let (discovered, witnesses, groups) = certify(&Policy::Discover);
        assert!(discovered);
        assert_eq!(witnesses.len(), 1);
        assert_eq!(groups.len(), 1);
        let positions = Closed { observed: witnesses, ..Closed::default() };
        assert!(!certify(&Policy::Checked(&positions)).0, "no closed group");
        let whole = Closed { groups, ..positions.clone() };
        assert!(certify(&Policy::Checked(&whole)).0, "the closed group");
    }

    fn observed_witness(name: &str) -> Witness {
        Witness {
            len: 10,
            hash: 1,
            offset: 4,
            openings: vec![WitnessOpening {
                head: 0,
                brace: 2,
                name: Some(name.to_owned()),
                inline: false,
            }],
        }
    }

    fn observed_cut(offset: u32) -> Cut {
        Cut { path: b"/src/h.h".to_vec(), content: Digest([1; 32]), offset }
    }

    /// A checked plan admits an A8 answer only with the witness the database
    /// closed for that cut (rule C4); without a policy, never.
    #[test]
    fn admit_observed_requires_the_closed_witness() {
        let key = observed_cut(4).key();
        let closed = Closed {
            observed: BTreeMap::from([(key, observed_witness("legacy"))]),
            ..Closed::default()
        };
        let checked = Policy::Checked(&closed);
        assert!(admit_observed(Some(&checked), &key, &observed_witness("legacy")));
        assert!(!admit_observed(Some(&checked), &key, &observed_witness("other")));
        assert!(!admit_observed(
            Some(&checked),
            &observed_cut(5).key(),
            &observed_witness("legacy")
        ));
        assert!(!admit_observed(None, &key, &observed_witness("legacy")));
        assert!(admit_observed(Some(&Policy::Discover), &key, &observed_witness("other")));
    }

    /// A checked plan admits an edit that used an A8 answer only when the
    /// database closed exactly its cuts as one group (rule C5).
    #[test]
    fn admit_group_requires_the_closed_group_for_an_observed_edit() {
        let (lo, hi) = (observed_cut(4), observed_cut(9));
        let mut checks = Checks::new();
        let mut groups = BTreeSet::new();
        assert!(admit_group(
            Some(&Policy::Discover),
            &mut checks,
            &mut groups,
            vec![lo.clone(), hi.clone()],
            true
        ));
        let group = Group::from([lo.key(), hi.key()]);
        assert_eq!(groups, BTreeSet::from([group.clone()]));
        assert_eq!(checks.get(&hi.key()).and_then(|check| check.cut.as_ref()), Some(&hi));

        let closed = Closed { groups: BTreeSet::from([group]), ..Closed::default() };
        let checked = Policy::Checked(&closed);
        let mut groups = BTreeSet::new();
        let both = vec![lo.clone(), hi.clone()];
        assert!(admit_group(Some(&checked), &mut checks, &mut groups, both, true));
        let one = vec![lo.clone()];
        assert!(!admit_group(Some(&checked), &mut checks, &mut groups, one.clone(), true));
        assert!(admit_group(Some(&checked), &mut checks, &mut groups, one.clone(), false));
        assert!(!admit_group(None, &mut checks, &mut groups, one, true));
    }
}
