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

    /// Opens a namespace in an arm that is not taken.
    const HIDDEN: &str = "#ifdef OPTIONAL\nnamespace hidden {\n#endif\n";

    /// A program, its cuts that Kiln admits, and those that it refuses.
    type TableProgram = (&'static str, String, &'static [&'static str], &'static [&'static str]);

    /// The programs of `the_rows_of_the_table_are_the_findings_of_every_cut`.
    fn table_programs() -> [TableProgram; 4] {
        let chain = format!(
            "{HIDDEN}namespace legacy {{\nint a;\n#ifndef MISSING\nint b;\n#ifdef MORE\n\
             namespace more {{\n#endif\nint c;\n#endif\nint d;\n}}\n"
        );
        let twice = "#include \"t.h\"\nnamespace legacy {\nint a;\n}\n#include \"t.h\"\n\
             namespace legacy {\nint b;\nint c;\n}\n"
            .to_owned();
        let refused = format!("{HIDDEN}namespace legacy {{\nint a;\nint b;\n}}\n");
        // `defined` in a macro has no place of its own that a cut could follow.
        let sites = "#define CHECK defined(X)\nnamespace legacy {\nint a;\nint b;\n}\n".to_owned();
        [
            ("chain", chain, &["int a;", "int b;", "int c;", "int d;"], &[]),
            ("twice", twice, &["int a;", "int b;", "int c;"], &[]),
            ("refused", refused, &["int a;", "int b;"], &["a;", "b;"]),
            ("sites", sites, &["int a;", "int b;"], &[]),
        ]
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": what a checked plan
    /// keeps from the ranges of its cuts is what the whole report of every
    /// cut gives, for cuts inside and outside a conditional chain, after a
    /// header that is entered twice, beside a cut that Kiln refuses, and for a
    /// finding that Kiln states at each cut's own place (an `Explicit` record
    /// of one row). A cut asked again gets the same answer, and Kiln is not
    /// asked.
    #[test]
    fn the_rows_of_the_table_are_the_findings_of_every_cut() {
        use crate::openings::PlacementOptions;
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-hazard-table").unwrap();
        for (name, source, admitted, not) in table_programs() {
            let files = [("m.cpp", source.as_bytes()), ("t.h", HIDDEN.as_bytes())];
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
                let (mut reports, mut explicit) = (Vec::new(), BTreeSet::new());
                for text in admitted {
                    let cut = kiln_driver::placement_hazard_cut(ast, sm, pp, file, at(text), &a8);
                    explicit.extend(cut.ranges.iter().filter_map(|range| {
                        matches!(range.variant, PlacementHazardVariant::Explicit(_))
                            .then_some((range.rows.start, range.variant))
                    }));
                    assert!(!cut.ranges.is_empty(), "{name}: {text} has findings");
                    let report = cut.materialize();
                    assert_eq!(
                        report,
                        kiln_driver::placement_hazards(ast, sm, pp, file, at(text), &a8)
                    );
                    reports.push((direct(unit, file, at(text)).unwrap(), report));
                }
                let before = crate::parse::ASKED.get();
                for round in 0..2 {
                    for text in not {
                        assert!(unit.placement_admissible_with_evidence(file, at(text)).is_err());
                    }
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
                    let cuts = not.len() + admitted.len();
                    assert_eq!(asked_since(before), (cuts, cuts), "{name}, round {round}");
                }
                let hazards = unit.take_placement_discovery().hazards;
                assert_eq!(hazards, written_again(unit, &reports), "{name}");
                if name == "sites" {
                    // One row, a record and a line for each cut.
                    let rows: BTreeSet<_> = explicit.iter().map(|&(row, _)| row).collect();
                    assert_eq!((rows.len(), explicit.len(), hazards.len()), (1, 2, 2));
                } else {
                    let shared = hazards.values().any(|(keys, _)| keys.len() > 1);
                    assert!(shared, "{name}: {hazards:?}");
                }
                if name == "twice" {
                    // The two entries of one text are two findings.
                    let instances: BTreeSet<_> =
                        hazards.values().flat_map(|(_, instances)| instances).collect();
                    assert_eq!((hazards.len(), instances.len()), (2, 2), "{hazards:#?}");
                }
            });
        }
    }

    /// The questions Kiln was asked since `before` ([`crate::parse::ASKED`]).
    fn asked_since(before: (usize, usize)) -> (usize, usize) {
        let now = crate::parse::ASKED.get();
        (now.0 - before.0, now.1 - before.1)
    }

    /// What Kiln answers on the observed-unit claim at each `(file, text)`:
    /// the key and the witness that a database would close.
    fn witnesses_at(
        observer: &slip_model::Observer,
        cuts: &[(&str, &str)],
    ) -> BTreeMap<Digest, Witness> {
        let options = ParseOptions {
            pp_record: true,
            written: true,
            placement_checks: Some(&Policy::Discover),
            ..Default::default()
        };
        let (_, found) = parse_observer_with(observer, Phase::Map, 0, options, |unit| {
            for (name, text) in cuts {
                let (file, at) = place(unit, name, text);
                unit.placement_admissible_with_evidence(file, at).ok();
            }
            let checks = unit.take_placement_discovery().checks;
            checks
                .into_iter()
                .filter_map(|(key, check)| Some((key, check.witnesses.into_iter().next()?)))
                .collect()
        })
        .unwrap();
        found.unwrap()
    }

    /// The first `text` in the unit's one input whose path ends in `/name`.
    fn place(unit: &Unit<'_>, name: &str, text: &str) -> (FileId, u32) {
        let end = format!("/{name}");
        let file = unit
            .sm()
            .file_ids()
            .find(|&file| unit.real_path(file).is_some_and(|path| path.ends_with(end.as_bytes())))
            .unwrap();
        (file, u32::try_from(unit.sm().text(file).find(text).unwrap()).unwrap())
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": under a checked plan a
    /// question asked again is answered from the unit, whether Kiln admitted
    /// the cut as it is, admitted it on the observed-unit claim, or refused
    /// it. An answer under one policy is none under another.
    #[test]
    fn a_cut_asked_again_is_answered_without_the_front_end() {
        let source = "int free;\n#ifdef OPTIONAL\nnamespace hidden {\n#endif\n\
                      namespace legacy {\nint a;\nint b;\n}\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-asked-again").unwrap();
        let tree = Tree::new(&parent, "asked-again", &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let closed = Closed {
            observed: witnesses_at(&observer, &[("m.cpp", "int a;")]),
            ..Closed::default()
        };
        assert_eq!(closed.observed.len(), 1);
        let path = tree.root().join("m.cpp").into_os_string().into_encoded_bytes();
        let withheld = Closed { withheld_files: BTreeSet::from([path]), ..closed.clone() };
        let off = crate::openings::PlacementOptions::off();
        let under = |edits: &Closed, facts: &Closed, check: &(dyn Fn(&Unit<'_>) + Sync)| {
            let policy = Policy::Checked(edits);
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(&policy),
                fact_placement: Some(crate::PlacementPolicy {
                    options: &off,
                    checks: Some(Policy::Checked(facts)),
                }),
                ..Default::default()
            };
            let (_, ran) =
                parse_observer_with(&observer, Phase::Map, 0, options, |unit| check(unit)).unwrap();
            ran.unwrap();
        };
        // (as it is, on the observed-unit claim), and whether it is admitted.
        let ask = |unit: &Unit<'_>, facts: bool, text: &str| {
            let (file, at) = place(unit, "m.cpp", text);
            let before = crate::parse::ASKED.get();
            let answer = if facts {
                unit.fact_placement_at(file, at)
            } else {
                unit.placement_admissible_with_evidence(file, at)
            };
            (asked_since(before), answer)
        };

        // The facts' policy is that of the edits: one question for both.
        under(&closed, &closed.clone(), &|unit| {
            // The key of `b` is not closed, so the claim is not asked there.
            for (text, asked, observed) in [
                ("int free;", (1, 0), Some(false)),
                ("int a;", (1, 1), Some(true)),
                ("int b;", (1, 0), None),
            ] {
                let (first, answer) = ask(unit, false, text);
                assert_eq!(first, asked, "{text}");
                let admitted = answer.as_ref().ok().map(|answer| answer.observed.is_some());
                assert_eq!(admitted, observed, "{text}");
                for facts in [false, true] {
                    assert_eq!(ask(unit, facts, text), ((0, 0), answer.clone()), "{text}");
                }
            }
            // The key whose findings are kept: its table is not asked for again.
            let kept = unit.take_placement_discovery().hazard_keys;
            assert!(kept.iter().eq(closed.observed.keys()), "{kept:?}");
        });
        // Equal options, but only one of the two closed the cut.
        for facts_first in [false, true] {
            under(&closed, &Closed::default(), &|unit| {
                for facts in [facts_first, !facts_first] {
                    let (asked, answer) = ask(unit, facts, "int a;");
                    assert_eq!(asked, if facts { (1, 0) } else { (1, 1) });
                    assert_eq!(answer.is_ok(), !facts, "facts first: {facts_first}");
                }
            });
        }
        // A withheld file has no assumption and no claim.
        under(&withheld, &withheld.clone(), &|unit| {
            for asked in [(1, 0), (0, 0)] {
                let (now, answer) = ask(unit, false, "int a;");
                assert_eq!((now, answer.is_ok()), (asked, false));
            }
        });
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": two policies that closed
    /// the same and differ in their options alone are two. The cut is refused
    /// without assumptions and admitted under A5, whichever is asked first.
    #[test]
    fn two_policies_that_differ_in_options_only() {
        let source = "#define HAS_ATTR(x) __has_cpp_attribute(x)\n#if HAS_ATTR(gnu::visibility)\n\
                      #endif\n#if defined(visibility)\n#endif\n#ifdef ALT\n\
                      #define VIS __attribute__((visibility(\"hidden\")))\n#else\n#define VIS\n\
                      #endif\nVIS int checked;\nnamespace legacy { int move(); int stay(); }\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-options-only").unwrap();
        let tree = Tree::new(&parent, "options", &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let closed = Closed::default();
        let a5 = crate::openings::PlacementOptions::with_a5_discover_all();
        for facts_first in [false, true] {
            let policy = Policy::Checked(&closed);
            let options = ParseOptions {
                pp_record: true,
                written: true,
                placement_checks: Some(&policy),
                fact_placement: Some(crate::PlacementPolicy { options: &a5, checks: Some(policy) }),
                ..Default::default()
            };
            let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                let (file, at) = place(unit, "m.cpp", "int stay();");
                for first in [true, false] {
                    for facts in [facts_first, !facts_first] {
                        let before = crate::parse::ASKED.get();
                        let answer = if facts {
                            unit.fact_placement_at(file, at)
                        } else {
                            unit.placement_admissible_with_evidence(file, at)
                        };
                        assert_eq!(answer.is_ok(), facts, "facts first: {facts_first}");
                        assert_eq!(asked_since(before), (usize::from(first), 0));
                    }
                }
            })
            .unwrap();
            ran.unwrap();
        }
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": a question names its
    /// file. The same offset of two files is two cuts.
    #[test]
    fn the_same_offset_of_two_files_is_two_cuts() {
        let header = "#pragma once\n          \nnamespace legacy {\nint a;\n}\n";
        let at = header.find("int a;").unwrap();
        let open = "#include \"t.h\"\nnamespace other {";
        let source = format!("{open:<0$}\nint b;\n}}\n", at - 1);
        assert_eq!(source.find("int b;"), Some(at));
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-one-offset").unwrap();
        let files = [("m.cpp", source.as_bytes()), ("t.h", header.as_bytes())];
        let tree = Tree::new(&parent, "one-offset", &files).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let closed = Closed::default();
        let policy = Policy::Checked(&closed);
        let options = ParseOptions {
            pp_record: true,
            written: true,
            placement_checks: Some(&policy),
            ..Default::default()
        };
        let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let ((h, a), (m, b)) = (place(unit, "t.h", "int a;"), place(unit, "m.cpp", "int b;"));
            assert_eq!(a, b);
            let [first, second] = [h, m]
                .map(|file| unit.placement_admissible_with_evidence(file, a).unwrap().placement);
            assert_ne!(first, second);
            let (ast, sm, pp) = (unit.ast(), unit.sm(), unit.pp_record().unwrap());
            let off = crate::openings::PlacementOptions::off();
            let real = kiln_driver::placement_admissible_with_options(ast, sm, pp, m, b, &off);
            assert_eq!(second, real.unwrap().placement);
        })
        .unwrap();
        ran.unwrap();
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": discovery is not answered
    /// from the unit, because it counts what each answer relied on.
    #[test]
    fn discovery_asks_the_front_end_again() {
        let source = "#ifdef OPTIONAL\nnamespace hidden {\n#endif\nnamespace legacy {\nint a;\n}\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-discover").unwrap();
        let tree = Tree::new(&parent, "discover", &[("m.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let options = ParseOptions {
            pp_record: true,
            written: true,
            placement_checks: Some(&Policy::Discover),
            ..Default::default()
        };
        let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let (file, at) = place(unit, "m.cpp", "int a;");
            let asked = [(); 2].map(|()| {
                let before = crate::parse::ASKED.get();
                unit.placement_admissible_with_evidence(file, at).ok();
                asked_since(before)
            });
            assert_eq!(asked, [(1, 1), (1, 1)]);
        })
        .unwrap();
        ran.unwrap();
    }

    /// `spec/landed/migrate/WP-1001.md`, "The table": a unit that is asked
    /// under two sets of options has two tables, and the same row number is
    /// another finding in each.
    #[test]
    fn two_option_sets_keep_their_own_rows() {
        use crate::openings::PlacementOptions;
        let header = "#pragma once\nint h0;\n#ifdef OPTIONAL\nnamespace other {\n#endif\nint h1;\n";
        let source =
            "#ifdef OPTIONAL\nnamespace hidden {\n#endif\nint a;\n#include \"h.h\"\nint b;\n";
        let parent =
            crate::case_scratch::Scratch::in_test_root_or_temp("slip-kiln-two-tables").unwrap();
        let files = [("m.cpp", source.as_bytes()), ("h.h", header.as_bytes())];
        let tree = Tree::new(&parent, "two-tables", &files).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let (edit, fact) = (("h.h", "int h1;"), ("m.cpp", "int a;"));
        let closed =
            Closed { observed: witnesses_at(&observer, &[edit, fact]), ..Closed::default() };
        let policy = Policy::Checked(&closed);
        let facts = PlacementOptions::with_a5_discover_all();
        let options = ParseOptions {
            pp_record: true,
            written: true,
            placement_checks: Some(&policy),
            fact_placement: Some(crate::PlacementPolicy { options: &facts, checks: Some(policy) }),
            ..Default::default()
        };
        let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            let (ast, sm, pp) = (unit.ast(), unit.sm(), unit.pp_record().unwrap());
            let ((h, h1), (m, a)) = (place(unit, edit.0, edit.1), place(unit, fact.0, fact.1));
            let answers =
                [unit.placement_admissible_with_evidence(h, h1), unit.fact_placement_at(m, a)];
            for answer in answers {
                assert!(answer.unwrap().observed.is_some(), "admitted on the observed-unit claim");
            }
            let reports = [(h, h1, PlacementOptions::off()), (m, a, facts.clone())].map(
                |(file, at, options)| {
                    let a8 = options.with_observed_unit_scope();
                    let report = kiln_driver::placement_hazards(ast, sm, pp, file, at, &a8);
                    (direct(unit, file, at).unwrap(), report)
                },
            );
            let hazards = unit.take_placement_discovery().hazards;
            assert_eq!(hazards, written_again(unit, &reports));
        })
        .unwrap();
        ran.unwrap();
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
