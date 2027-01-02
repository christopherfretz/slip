//! Compare one prepared image, and answer for each reader by itself. A
//! comparison never moves a rung: proposals read its evidence later.
use super::conflicts::{About, Found, found};
use super::holds::{Place, RowId};
use super::*;
use crate::migrate_run::{UnitTrack, issues};
use crate::verify_diagnostics::Evidence;
use slip_model::Phase;
use slip_model::verdict::{Finding, FindingKind, Where};
use slip_verify::run::migration::{CandidateReading, MigrationVerdict};

pub(super) type Requests = BTreeMap<Site, BTreeMap<protocol::Digest, protocol::Readers>>;
/// Readers that only verify's own acceptance rejected, with its reasons and
/// rows.
pub(super) type Stopped = BTreeMap<Digest, (String, Vec<Value>)>;
pub(super) type Answers = BTreeMap<protocol::Digest, protocol::Reader>;

pub(super) struct Measured {
    pub frame: Frame,
    pub failures: BTreeSet<Site>,
    /// Those where the name itself failed: an error is there, or the name was not
    /// confirmed to bind what it bound. At any other a row only points to the name,
    /// as when its argument changed (WP-896).
    pub misnamed: BTreeSet<Site>,
    /// Those that only a reader without a verdict leaves open ([`gate::Judged::unheard`]).
    pub unheard: BTreeSet<Site>,
    /// What is known of each other site that is not confirmed ([`gate::Judged::open`]).
    pub open: BTreeMap<Site, gate::Open>,
    /// The places whose name finds another entity in each reader of the set, where the digest
    /// of all of them is equal, no other reader names the place, and its text is the first one
    /// (WP-1128).
    pub settled: BTreeMap<Site, BTreeSet<Digest>>,
    /// What the notes of each error say that name a moving unit ([`blame::Round::notes`]).
    pub notes: BTreeMap<(Digest, usize), blame::Notes>,
    /// The moving units that a rejection names without a site, and why. [`blame::Notes::unit`] is
    /// here too: only the stay after a search reads this, and then no spelling has cured what
    /// the last image still has (WP-1126).
    pub units: BTreeMap<Digest, &'static str>,
    /// Those around what a rejection names, and why. See [`blame::Round`].
    pub around: BTreeMap<Digest, &'static str>,
    pub errors: BTreeMap<Digest, BTreeSet<Digest>>,
    /// The readers that no edit can cure.
    pub unverifiable: BTreeMap<Digest, Unverifiable>,
    /// The readers that verify alone refuses: none of their rows has a site.
    pub refused: protocol::Readers,
    /// The readers without a key at a place that nothing decided, and why each
    /// has none (WP-793).
    pub unread: BTreeMap<Digest, RecheckFailure>,
    /// The rows of each rejected reader that name a site.
    pub requests: Requests,
    pub rows: Rows,
    pub verdict: publication::Verdict,
    pub refutations: Vec<issues::Issue>,
    /// The names that a reader found bound to another entity.
    pub found: Vec<Found>,
    pub evidence: Evidence,
    pub publishes: bool,
    /// The readers but for which it would, if nothing else is wrong (WP-952).
    pub but_for: Option<BTreeSet<Digest>>,
    /// The readers that verify refuses for findings alone.
    pub by_rows: BTreeSet<Digest>,
    /// Those of them that hold nothing back in the search ([`protocol::Reader::overruled`]).
    pub overruled: protocol::Readers,
    /// The readers of tier `unverified`, with their reasons, and whether
    /// verify accepts them all the same.
    pub unverified: Vec<(Digest, String, bool)>,
    /// The readers of no edited file, whatever verify said of them.
    pub unchanged: slip_verify::run::IdenticalFold,
    /// The files of the image, without what verify was asked of them: every judgment of
    /// the search keeps this. Which of the edits reach which reader.
    pub image: Overlay,
    pub reach: slip_verify::run::EditReach,
    /// What the front end says of the refuted names, with `--spelling-query use`.
    pub front_end: front_end::Said,
}

/// An image of these files that asks verify for nothing.
fn image_of(edits: Digest, files: Vec<OverlayFile>) -> Overlay {
    let (spellings, heads) = (Vec::new(), Vec::new());
    Overlay { edits, files, spellings, heads, spelling_roles: Vec::new(), residue: Vec::new() }
}

/// How many rows of one unchanged reader the report lists.
const LISTED: usize = 64;

fn reasons(o: &MigrationVerdict) -> String {
    o.reasons.iter().map(|r| r.name()).collect::<Vec<_>>().join(" ")
}

/// The rejection rows, by reader and row identity.
#[derive(Default)]
pub(super) struct Rows {
    /// By reader and row: the reason and its evidence.
    all: BTreeMap<(protocol::Digest, protocol::Digest), (&'static str, Value)>,
    /// The row that a reader got first. The order of the ids says nothing.
    first: BTreeMap<protocol::Digest, protocol::Digest>,
    /// What each row is in every plan. One without an entry has no place.
    ids: BTreeMap<(protocol::Digest, protocol::Digest), RowId>,
    /// What each error and each finding says of itself.
    abouts: BTreeMap<(protocol::Digest, protocol::Digest), About>,
    /// The readers whose rows name each of `Measured::units`, and those of
    /// `Measured::around`.
    pub named: BTreeMap<Digest, BTreeSet<Digest>>,
    pub near: BTreeMap<Digest, BTreeSet<Digest>>,
}

impl Rows {
    pub fn add(&mut self, id: Digest, row: Digest, reason: &'static str, detail: Value) {
        self.first.entry(id.0).or_insert(row.0);
        self.all.insert((id.0, row.0), (reason, detail));
    }

    /// Name the units that the rows are put on, with the readers of each. WP-1126: the unit
    /// that only the notes of an error at a kept name lead to is one of them from here on.
    fn name(&mut self, blame: &mut blame::Round) {
        for key in blame.units.keys() {
            let signals = blame.declarations.get(key);
            let readers = signals.into_iter().flat_map(|signals| &signals.readers);
            self.named.entry(*key).or_default().extend(readers);
        }
        for (&(reader, _), notes) in &blame.notes {
            if let Some(key) = notes.unit {
                blame.units.entry(key).or_insert("diagnostic");
                self.named.entry(key).or_default().insert(reader);
            }
        }
    }

    /// Say where this row is.
    pub fn place(&mut self, row: Digest, id: RowId) {
        self.ids.insert((id.reader.0, row.0), id);
    }

    pub fn describe(&mut self, id: Digest, row: Digest, about: About) {
        self.abouts.insert((id.0, row.0), about);
    }

    /// The rows of one reader: the reason, its evidence, where it is and what
    /// it says of itself.
    pub fn of(
        &self,
        id: Digest,
    ) -> impl Iterator<Item = (Digest, &'static str, &Value, Option<&RowId>, Option<&About>)> {
        self.all.range((id.0, [0; 32])..=(id.0, [0xff; 32])).map(|(key, (reason, detail))| {
            (Digest(key.1), *reason, detail, self.ids.get(key), self.abouts.get(key))
        })
    }

    /// What a row says it is, else its reason.
    pub fn kind(&self, reader: protocol::Digest, row: protocol::Digest) -> Option<&str> {
        let key = (reader, row);
        let about = self.abouts.get(&key).map(About::kind);
        about.or_else(|| self.all.get(&key).map(|(reason, _)| *reason))
    }

    /// The [`Rows::kind`] of every row, by reader.
    pub fn kinds(&self) -> impl Iterator<Item = (protocol::Digest, &str)> {
        self.all.keys().filter_map(|&(reader, row)| Some((reader, self.kind(reader, row)?)))
    }

    /// The issue of a split has no reader, but its rows here have one.
    fn name_splits(&mut self, splits: &BTreeMap<Digest, BTreeSet<Digest>>) {
        for (&id, units) in splits {
            for &unit in units {
                self.named.entry(unit).or_default().insert(id);
            }
        }
    }

    /// The rows of the `rejected` readers. One that has none gave no answer.
    pub fn ids<'a>(&'a self, rejected: &'a protocol::Readers) -> impl Iterator<Item = RowId> + 'a {
        rejected.iter().flat_map(|&reader| {
            let rows = self.all.range((reader, [0; 32])..=(reader, [0xff; 32]));
            let mut rows: Vec<_> = rows
                .map(|(key, (reason, _))| {
                    let id = self.ids.get(key).cloned();
                    id.unwrap_or_else(|| RowId::bare(Digest(reader), reason))
                })
                .collect();
            if rows.is_empty() {
                rows.push(RowId::bare(Digest(reader), "no_answer"));
            }
            rows
        })
    }

    /// What rejected this reader first, in one line. An error comes before
    /// those that it may have caused.
    pub fn cause(&self, id: Digest) -> String {
        let first = self.first.get(&id.0).and_then(|row| self.all.get(&(id.0, *row)));
        let Some((reason, detail)) = first else { return String::new() };
        let text = |key| detail.get(key).and_then(Value::as_str);
        match text("message").or_else(|| text("kind")).or_else(|| detail.as_str()) {
            Some(text) => format!("{reason}: {text}"),
            None => (*reason).into(),
        }
    }
}

#[cfg(test)]
impl Rows {
    /// Each row's identity and reason, for the only reader.
    pub fn reasons(self) -> Vec<(protocol::Digest, &'static str)> {
        self.all.into_iter().map(|((_, row), (reason, _))| (row, reason)).collect()
    }
}

pub(super) fn main_of(tracks: &[UnitTrack], id: Digest) -> Value {
    let track = tracks.iter().find(|t| t.observer == id);
    track.map_or(Value::Null, |t| Value::Str(String::from_utf8_lossy(&t.main_path).into_owned()))
}

/// Why no edit can cure a reader.
#[derive(Debug, PartialEq)]
pub(super) struct Unverifiable {
    /// The named cause for which something in the reader has no digest.
    pub why: String,
    /// The reader has a real difference too. That one can be cured by less.
    pub differs: bool,
}

/// `findings` are all rows of the reader, the derived ones too. A cause that is
/// the same in both images is not the edits' doing.
pub(super) fn unverifiable(findings: &[Finding]) -> Option<Unverifiable> {
    let kinds = [FindingKind::Indeterminate, FindingKind::DerivedIndeterminate];
    let differs = findings.iter().any(|f| !kinds.contains(&f.kind));
    let open = findings.iter().filter(|f| kinds.contains(&f.kind));
    let mut causes = open.filter_map(|f| f.location.as_ref()).map(|at| (&at.pre, &at.post));
    let (_, same) = causes.find(|(pre, post)| !pre.what.is_empty() && pre.what == post.what)?;
    let why = &same.what;
    Some(Unverifiable { why: why.clone(), differs })
}

/// Whether a finding says that a using-directive is gone or new: its key holds the name of
/// its namespace.
fn of_directive(f: &Finding) -> bool {
    let node = |at: &Where| [&at.pre, &at.post].iter().any(|site| site.node == "using_directive");
    matches!(f.kind, FindingKind::Added | FindingKind::Removed)
        && f.location.as_ref().is_some_and(node)
}

impl Basis<'_> {
    /// All findings of a reader in one round, as the judge wrote them. The
    /// report names a reader only with those that reject it by themselves.
    fn findings(&self, round: u64, id: Digest) -> Result<Vec<Finding>> {
        let verdict = self.verified(round, id)?.and_then(|shard| shard.verdict);
        Ok(verdict.map(|v| v.findings).unwrap_or_default())
    }

    /// What verify wrote of a reader in one round.
    pub(super) fn verified(&self, round: u64, id: Digest) -> Result<Option<Shard>> {
        let bytes = self
            .store
            .read_shard(&self.plan_id, Phase::Verify, round, &id)
            .map_err(|e| commands::store_failure(self.store.root(), &e))?;
        let shard = bytes.map(|b| Shard::from_bytes(&b)).transpose();
        shard.map_err(|e| Failure::Input(format!("judged control rows: {e}")))
    }
}

/// The number of the readers without a verdict: of the list, of the control's report and of
/// the summary.
const WITHOUT: &str = "readers_without_a_verdict";

/// WP-1122. Why the search proposes nothing where a name has spellings that are left.
const LATE_IS_OVER: &str = "the half of the judgments of `--judge-rounds` in which the search \
                            tries other spellings of kept names is used up; with more it goes on";

/// WP-1133. What is said where no reader is refused, and the head of a list with open places.
pub(super) const AS_A_WHOLE: &str =
    "each reader accepts what it reads, and the image as a whole is refused";

/// The end of a search that published nothing, for a person.
fn why_stopped(stop: protocol::Stop, forward: &str) -> &'static str {
    use protocol::Stop;
    match (stop, forward) {
        (_, "judgments_disagreed") => "two judgments of the same files disagree",
        (Stop::Published, _) => {
            "every reader accepts the image, and what the plan or the steps file leaves open \
             holds it back"
        }
        (Stop::Rejected, "rounds_without_judgment") => {
            "the search came back to images that it knows, and readers still reject the last one"
        }
        (Stop::Rejected, _) => {
            "each spelling that the search has for what is rejected was tried, and readers still \
             reject the image"
        }
        (Stop::RegressionWithoutDifference, _) => {
            "a reader rejects what it accepted before, although nothing that it reads has changed"
        }
        (Stop::ReaderRetryDisagreed, _) => "a reader that was judged twice gave two answers",
        (Stop::GateRejected, _) => AS_A_WHOLE,
        (Stop::BudgetExhausted, _) => {
            "the judgments that `--judge-rounds` allows are used up; with more the search goes on"
        }
        (Stop::ReadersWorse, _) => {
            "a round of steps made readers worse; the search ended on the image that more \
             readers accept"
        }
    }
}

/// What the report of the control in `ladders` says of why the search stopped.
pub(in super::super::super) fn stopped(ladders: Option<&Value>) -> Vec<(String, Value)> {
    let control = ladders.and_then(|l| l.get("judged_control"));
    let field = |key: &str| Some((key.to_owned(), control?.get(key)?.clone()));
    [conflicts::WHY, WITHOUT, conflicts::worse::GOT_WORSE].into_iter().filter_map(field).collect()
}

impl Measured {
    /// What is known if there is no image to judge.
    pub fn nothing(frame: Frame) -> Self {
        Self {
            frame,
            failures: BTreeSet::new(),
            misnamed: BTreeSet::new(),
            notes: BTreeMap::new(),
            unheard: BTreeSet::new(),
            open: BTreeMap::new(),
            settled: BTreeMap::new(),
            units: BTreeMap::new(),
            around: BTreeMap::new(),
            errors: BTreeMap::new(),
            unverifiable: BTreeMap::new(),
            refused: protocol::Readers::new(),
            unread: BTreeMap::new(),
            requests: Requests::new(),
            rows: Rows::default(),
            verdict: publication::Verdict::default(),
            refutations: Vec::new(),
            found: Vec::new(),
            evidence: Evidence::new(),
            publishes: false,
            but_for: None,
            by_rows: BTreeSet::new(),
            overruled: protocol::Readers::new(),
            unverified: Vec::new(),
            unchanged: slip_verify::run::IdenticalFold::default(),
            image: image_of(Digest([0; 32]), Vec::new()),
            reach: slip_verify::run::EditReach::default(),
            front_end: front_end::Said::default(),
        }
    }

    /// Whether the image is refused for nothing but readers of settled names (WP-1128).
    pub(super) fn only_settled(&self) -> bool {
        let settles = |id: &Digest| self.settled.values().any(|readers| readers.contains(id));
        self.but_for.as_ref().is_some_and(|readers| readers.iter().all(settles))
    }

    /// One step for the readers that asked for another spelling of its site.
    pub(super) fn unit(&self, delta: Delta, at: &Site) -> Unit {
        let mut unit = Unit::one(delta);
        unit.requesters = self.requests.get(at).cloned().unwrap_or_default();
        unit
    }

    /// What verify's own acceptance decided. `unverified` has every reader
    /// that it left so, accepted all the same or not: none is only counted.
    pub(super) fn acceptance(
        &self,
        stopped: Stopped,
        rejected: &BTreeSet<protocol::Digest>,
        tracks: &[UnitTrack],
    ) -> [(String, Value); 2] {
        let stopped = stopped.into_iter().map(|(id, (reasons, rows))| {
            json_obj(vec![
                ("observer", Value::Str(id.to_string())),
                ("main", main_of(tracks, id)),
                ("final", Value::Bool(rejected.contains(&id.0))),
                ("reasons", Value::Str(reasons)),
                ("rows", Value::Array(rows)),
            ])
        });
        let stopped = Value::Array(stopped.collect());
        let rows = self.unverified.iter().map(|(id, reasons, accepted)| {
            json_obj(vec![
                ("observer", Value::Str(id.to_string())),
                ("main", main_of(tracks, *id)),
                ("reasons", Value::Str(reasons.clone())),
                ("accepted", Value::Bool(*accepted)),
            ])
        });
        let unverified = Value::Array(rows.collect());
        [("unverified".into(), unverified), ("stopped_by_verify_alone".into(), stopped)]
    }

    /// The readers that verify compared nothing for (WP-1072).
    fn without_a_verdict(&self) -> BTreeSet<Digest> {
        let said = self.rows.kinds().filter(|(_, reason)| *reason == "no_verdict");
        let lost = self.verdict.missing.iter().chain(&self.verdict.no_pre_image);
        lost.copied().chain(said.map(|(id, _)| Digest(id))).collect()
    }

    /// Why nothing is published, in words, with the number of the readers without a
    /// verdict if there is one: whatever else ended the search, the image waits for them.
    pub(super) fn why_stopped(
        &self,
        (stop, forward): (protocol::Stop, &str),
        rejected: &BTreeSet<protocol::Digest>,
        untried: bool,
    ) -> Vec<(String, Value)> {
        let without = self.without_a_verdict();
        let lost = without.len();
        let others = rejected.iter().any(|id| !without.contains(&Digest(*id)));
        let mut why = match stop {
            protocol::Stop::Rejected if lost > 0 && !others => "no other reader rejects the image",
            protocol::Stop::Rejected if untried => LATE_IS_OVER,
            _ => why_stopped(stop, forward),
        }
        .to_owned();
        if lost > 0 {
            why = format!(
                "readers without a verdict: {lost}, and nothing is published while there is one \
                 (each has an item); {why}"
            );
        }
        let mut out = vec![(conflicts::WHY.into(), Value::Str(why))];
        if lost > 0 {
            out.push((WITHOUT.into(), json_u64(lost as u64)));
        }
        out
    }

    /// How many readers are `unchanged`, and the rows of those that verify
    /// did not verify all the same.
    pub(super) fn unchanged(&self, basis: &Basis<'_>) -> Result<[(String, Value); 2]> {
        let mut readers = Vec::new();
        for id in self.unchanged.overruled.values() {
            let rows = basis.findings(self.verdict.verify_round, *id)?;
            let listed = rows.iter().take(LISTED).map(blame::finding_detail).collect();
            readers.push(json_obj(vec![
                ("observer", Value::Str(id.to_string())),
                ("main", main_of(basis.tracks, *id)),
                ("omitted", json_u64(rows.len().saturating_sub(LISTED) as u64)),
                ("rows", Value::Array(listed)),
            ]));
        }
        let unchanged = json_u64(self.unchanged.unchanged);
        Ok([("unchanged".into(), unchanged), ("overruled".into(), Value::Array(readers))])
    }

    /// Everything that kept this image back.
    pub(super) fn unpublished(
        &self,
        rejected: &protocol::Readers,
        tracks: &[UnitTrack],
        p: &Projection,
    ) -> Value {
        let mut sites = BTreeMap::<_, Vec<Value>>::new();
        for (at, readers) in &self.requests {
            for (&reader, rows) in readers {
                for &row in rows {
                    sites.entry((reader, row)).or_default().push(blame::location(at));
                }
            }
        }
        let mut listed = BTreeMap::<_, Vec<Value>>::new();
        for (key, (reason, detail)) in &self.rows.all {
            listed.entry(key.0).or_default().push(json_obj(vec![
                ("row", Value::Str(Digest(key.1).to_string())),
                ("reason", Value::Str((*reason).into())),
                ("evidence", detail.clone()),
                ("sites", Value::Array(sites.remove(key).unwrap_or_default())),
            ]));
        }
        let readers = rejected.iter().map(|id| {
            json_obj(vec![
                ("observer", Value::Str(Digest(*id).to_string())),
                ("main", main_of(tracks, Digest(*id))),
                ("rows", Value::Array(listed.remove(id).unwrap_or_default())),
            ])
        });
        let round = self.verdict.verify_round;
        let slots = p.checked_slots.iter().filter(|(_, a)| **a != SiteAnswer::Confirmed);
        json_obj(vec![
            ("readers", Value::Array(readers.collect())),
            ("publishable", Value::Bool(self.publishes)),
            // These hold back the image, whatever each reader says.
            (
                "issues",
                Value::Array(self.verdict.issues.iter().map(|i| i.json(round, false)).collect()),
            ),
            ("slots", Value::Array(slots.map(|(at, _)| blame::location(at)).collect())),
        ])
    }
}

/// The readers without a key at a place that nothing decided. What only a reader without a
/// verdict leaves open refuses no other reader (WP-1072).
fn unread(
    unkeyed: &judge_sites::Unkeyed,
    choices: &[judge_sites::Site],
    (slots, answers): (&[Site], &[SiteAnswer]),
    unheard: &BTreeSet<Site>,
) -> BTreeMap<Digest, RecheckFailure> {
    let of = |(at, answer): (&Site, &SiteAnswer)| match answer {
        SiteAnswer::Unobserved if unheard.contains(at) => SiteAnswer::Confirmed,
        answer => *answer,
    };
    let open: Vec<_> = slots.iter().zip(answers).map(of).collect();
    judge_sites::unread(unkeyed, choices, &open)
}

/// Those of `places`, each with the readers that the digest settles it for, at which no
/// other reader asks for another spelling, and whose text is the first one (`first`). A later
/// text is one of the search, which goes on as for any other (WP-1128 §1).
fn settled(
    mut places: BTreeMap<Site, BTreeSet<Digest>>,
    requests: &Requests,
    first: impl Fn(&Site) -> bool,
) -> BTreeMap<Site, BTreeSet<Digest>> {
    places.retain(|at, readers| {
        if !first(at) {
            return false;
        }
        let mut asked = requests.get(at).into_iter().flat_map(BTreeMap::keys);
        asked.all(|&id| readers.contains(&Digest(id)))
    });
    places
}

impl Engine<'_, '_> {
    /// Judge the image with every reader, or with the one that is retried.
    pub(super) fn evaluate(
        &mut self,
        image: &Prepared,
        only: Option<Digest>,
    ) -> Result<protocol::Judgment<Measured>> {
        image.frame.restore(self.p);
        let selected = match only {
            None => self.basis.selected,
            Some(id) => {
                let i = self.basis.selected.iter().position(|o| o.id == id);
                let i = i.ok_or_else(|| Failure::Input("retry reader was not selected".into()))?;
                &self.basis.selected[i..=i]
            }
        };
        let basis = Basis { selected, ..*self.basis };
        let round = if only.is_some() {
            self.driver.take_gate_round()?
        } else {
            self.driver.take_ladder_round(basis.store)?
        };
        let overlay_id = Digest(image.id.overlay);
        let mut evidence = Evidence { inputs: Some(BTreeMap::new()), ..Evidence::new() };
        // The search counts its retries by itself.
        self.judges += u64::from(only.is_none());
        let (report, checked, verdict, cpu) = basis.compare(
            (&mut *self.driver, round),
            (overlay_id, &Image::overlay(overlay_id, Arc::clone(&image.overlay)), &image.movers),
            (&image.declared, Digest(image.id.declared)),
            (image.judged_sites()?, |id| self.p.survey.pending(id)),
            Some(&mut evidence),
            self.err,
        )?;
        let slots: Vec<_> = image.choices.iter().map(judge_sites::Site::physical).collect();
        let compared = gate::Compared {
            round,
            overlay: &image.overlay,
            report: &report,
            checked: &checked,
            evidence: &evidence,
            slots: &slots,
            sites: image.judged_sites()?,
        };
        let mut judged = self.p.judge(&basis, self.context, &self.movers, &compared, verdict);
        let (mut requests, mut rows) = (Requests::new(), Rows::default());
        self.driver.record(overlay_id, judged.publishes(), &judged.verdict.held_back_by);
        let mut readers = self.answers(&compared, &judged, &mut requests, &mut rows);
        let (refused, unverifiable) =
            self.reject_unaccepted(&compared, &judged.verdict, &mut readers, &mut rows)?;
        rows.near = std::mem::take(&mut judged.blame.near);
        let by_rows = report.migration_refused_by_rows();
        self.overrule_directives(round, &judged.verdict, &by_rows, &mut readers, &rows)?;
        rows.name(&mut judged.blame);
        #[cfg(test)]
        self.fault(only.is_some(), &mut readers);
        // The search drops a reader that it did not ask for. The gate folds
        // every reader and holds back the image; say which one it was.
        let asked = |id: &Digest| selected.iter().any(|o| o.id == *id);
        let outside = readers.iter().filter(|(id, r)| !r.accepted && !asked(&Digest(**id)));
        self.outside.extend(outside.map(|(id, _)| Digest(*id)));
        self.unanswered(selected.iter().map(|o| o.id), &mut readers);
        if only.is_none() {
            record(&mut self.counts, &checked, round, cpu, overlay_id, &judged.blame);
            self.p.blame.push(judged.blame.json(round, &overlay_id, &checked, &report));
            self.p.flush(self.basis, round, &self.counts, None)?;
        }
        let publishes = only.is_none() && judged.publishes();
        let misnamed = self.misnamed(&judged.blame.failures, &judged.unheard, &requests, &rows);
        let answers = (&slots[..], &checked.sites[..]);
        let unread = unread(&image.unkeyed, &image.choices, answers, &judged.unheard);
        let unverified = checked.observers.iter().filter(|o| o.tier == MigrationTier::Unverified);
        let unaccepted = &judged.verdict.unaccepted;
        let unverified = unverified
            .map(|o| (o.observer, reasons(o), !unaccepted.contains(&o.observer)))
            .collect();
        let evidence = Measured {
            settled: settled(std::mem::take(&mut judged.settled), &requests, |at| {
                self.p.ladders.sites[at].number() == 0
            }),
            but_for: judged.but_for().filter(|_| only.is_none()).cloned(),
            by_rows,
            overruled: readers.iter().filter(|(_, r)| r.overruled).map(|(&id, _)| id).collect(),
            frame: Frame::like(self.p, &image.frame),
            failures: judged.blame.failures.into_keys().collect(),
            misnamed,
            notes: judged.blame.notes,
            unheard: judged.unheard,
            open: judged.open,
            units: judged.blame.units,
            around: judged.blame.around,
            errors: judged.blame.errors,
            unverifiable,
            refused,
            unread,
            requests,
            rows,
            refutations: judged.blame.refutations,
            found: self.of_names(found(&report, &image.overlay), &slots),
            verdict: judged.verdict,
            // The diagnostics are rows by now.
            evidence: Evidence { diagnosed: BTreeMap::new(), inputs: None, ..evidence },
            publishes,
            unverified,
            unchanged: report.identical().clone(),
            image: image_of(image.overlay.edits, image.overlay.files.clone()),
            reach: report.edit_reach(),
            front_end: self.said(&basis, round, &image.overlay)?,
        };
        Ok(protocol::Judgment { evidence, readers })
    }

    /// A selected reader without an answer may read anything.
    fn unanswered(&mut self, selected: impl Iterator<Item = Digest>, readers: &mut Answers) {
        for id in selected {
            readers.entry(id.0).or_insert_with(|| protocol::Reader {
                lost: true,
                inputs: self.reads(id, None),
                ..Default::default()
            });
        }
    }

    /// What the names of the image find, without those of a directive (WP-1045).
    pub(super) fn of_names(&self, mut names: Vec<Found>, slots: &[Site]) -> Vec<Found> {
        let directives: Vec<_> = slots.iter().filter(|at| self.is_directive(at)).collect();
        names.retain(|name| !directives.iter().any(|at| name.is_at(at)));
        names
    }

    fn misnamed(
        &self,
        failures: &BTreeMap<Site, &'static str>,
        unheard: &BTreeSet<Site>,
        requests: &Requests,
        rows: &Rows,
    ) -> BTreeSet<Site> {
        let confirmed = |at: &Site| {
            self.p.checked_slots.get(at) == Some(&SiteAnswer::Confirmed) || unheard.contains(at)
        };
        let itself = |at: &Site, why: &str| why != "finding" || !confirmed(at);
        let mut out = BTreeSet::new();
        for (at, why) in failures {
            if itself(at, why) {
                out.insert(at.clone());
            }
        }
        for (at, readers) in requests {
            let mut asked =
                readers.iter().flat_map(|(&id, asked)| asked.iter().map(move |&r| (id, r)));
            if asked.any(|row| rows.all.get(&row).is_some_and(|(why, _)| itself(at, why))) {
                out.insert(at.clone());
            }
        }
        out
    }

    fn is_directive(&self, at: &Site) -> bool {
        directive(self.context.table, at)
    }

    /// The files the reader opened. When that is not known, every file it
    /// read before and every file that an image has changed.
    pub(super) fn reads(
        &mut self,
        id: Digest,
        opened: Option<&BTreeSet<Vec<u8>>>,
    ) -> Rc<BTreeSet<Vec<u8>>> {
        let Some(opened) = opened else {
            let before = self.basis.tracks.iter().find(|t| t.observer == id);
            let before = before.into_iter().flat_map(|t| &t.inputs);
            return Rc::new(before.chain(&self.written).cloned().collect());
        };
        let last = self.inputs.entry(id).or_default();
        if **last != *opened {
            *last = Rc::new(opened.clone());
        }
        Rc::clone(last)
    }

    // A site's answer and the ownership fold stand for all readers of a
    // file. They hold back the image, but reject no reader. What a reader
    // itself found at a slot, or left split, does.
    #[allow(clippy::too_many_lines, reason = "one pass over the reasons of each reader")]
    pub(super) fn answers(
        &mut self,
        image: &gate::Compared<'_>,
        judged: &gate::Judged,
        requests: &mut Requests,
        rows: &mut Rows,
    ) -> Answers {
        let &gate::Compared { overlay, report, checked, evidence, slots, sites, .. } = image;
        let gate::Judged { verdict, blame, bindings, .. } = judged;
        let mut refused = BTreeMap::<Digest, BTreeSet<&Site>>::new();
        for (at, readers) in bindings {
            for &id in readers {
                refused.entry(id).or_default().insert(at);
            }
        }
        for (at, candidate) in slots.iter().zip(sites) {
            for (&id, reading) in candidate.readers.iter().flatten() {
                if *reading == CandidateReading::Answer(SiteAnswer::Refuted) {
                    refused.entry(id).or_default().insert(at);
                }
            }
        }
        let splits = issues::split_movers(report, self.basis.fold, self.basis.tracks);
        let parts = self.split_sites(&splits.values().flatten().copied().collect());
        rows.name_splits(&splits);
        let mut answers = Answers::new();
        for o in &checked.observers {
            let id = o.observer;
            let opened = evidence.inputs.as_ref().and_then(|read| read.get(&id));
            // A reader without a plan has no edits and offers no step. The
            // other readers go on, but no image can satisfy this one.
            let track = self.basis.tracks.iter().find(|t| t.observer == id);
            let unplanned = track.and_then(UnitTrack::final_map_failure);
            // Nothing that is said of it by the way is a finding of its own (WP-1072).
            let lost = verdict.missing.contains(&id) || verdict.no_pre_image.contains(&id);
            // Three conditions are a second line: `missing`, `no_verdict` and
            // the parse of a changed reader. The gate asks each of them, and
            // verify accepts no such reader, which `reject_unaccepted` says.
            let mut reader = protocol::Reader {
                accepted: opened.is_some()
                    && unplanned.is_none()
                    && !verdict.rejected.contains_key(&id)
                    && !lost
                    && !blame.no_verdict.contains(&id)
                    && !refused.contains_key(&id)
                    && !splits.contains_key(&id)
                    && (o.tier == MigrationTier::Unchanged || checked.parsed_readers.contains(&id)),
                lost,
                inputs: self.reads(id, opened),
                ..Default::default()
            };
            let mut add = |row: Digest,
                           (is, about): (RowId, Option<About>),
                           detail,
                           at: &mut dyn Iterator<Item = &Site>| {
                let mut key = row;
                let mut n = 0;
                while !reader.rows.insert(key.0) {
                    n += 1;
                    key = rows::repeat(row, n);
                }
                let mut targeted = false;
                for at in at {
                    targeted = true;
                    let asked = requests.entry(at.clone()).or_default();
                    asked.entry(id.0).or_default().insert(key.0);
                }
                if !targeted {
                    reader.untargeted.insert(key.0);
                }
                rows.add(id, key, is.kind.0, detail);
                rows.place(key, is);
                if let Some(about) = about {
                    rows.describe(id, key, about);
                }
            };
            let placed = |reason, place| RowId { place: Some(place), ..RowId::bare(id, reason) };
            if verdict.rejected.contains_key(&id) {
                let unit = evidence.diagnosed.get(&id);
                for (i, d) in unit.iter().flat_map(|u| &u.diagnostics).enumerate() {
                    let at = blame.diagnostic_sites.get(&(id, i)).into_iter().flatten();
                    let detail = blame::diagnostic_detail(d);
                    let is = (
                        RowId::error(id, d, overlay),
                        Some(About::error(i, d, unit.map_or(&[][..], |u| &u.declared), overlay)),
                    );
                    add(rows::diagnostic(d, overlay), is, detail, &mut { at });
                }
                for (i, f) in report.ladder_findings(&id).iter().enumerate() {
                    let at = blame.finding_sites.get(&(id, i)).into_iter().flatten();
                    let is = RowId::finding(id, "finding", f, overlay);
                    // A finding of a directive is at its start, where a site of its own can
                    // be. What can be written is its name (WP-1045).
                    let name = match &is.place {
                        Some(Place::At(path, lo)) if of_directive(f) => {
                            proposals::name_of_directive(self.context.table, path, *lo)
                        }
                        _ => None,
                    };
                    let name = name.filter(|at| self.p.ladders.sites.contains_key(at));
                    let at = at.filter(|_| name.is_none()).chain(&name);
                    let is = (is, Some(About::finding(i, f, overlay)));
                    add(rows::finding(f, overlay), is, blame::finding_detail(f), &mut { at });
                }
            }
            for &at in refused.get(&id).into_iter().flatten().filter(|_| !lost) {
                let ladders = &self.p.ladders;
                let slot = proposals::site_id(ladders, at, ladders.sites[at].chosen());
                let is = placed("binding", Place::of_site(at));
                add(rows::named("binding", slot), (is, None), Value::Null, &mut [at].into_iter());
            }
            for unit in splits.get(&id).into_iter().flatten().filter(|_| !lost) {
                let detail = Value::Str(unit.to_string());
                let mut at = parts.get(unit).into_iter().flatten();
                let is = placed(issues::SPLIT, Place::Key(*unit));
                add(rows::named(issues::SPLIT, *unit), (is, None), detail, &mut at);
            }
            if let Some(why) = unplanned {
                let row = rows::named("map_failed", Digest([0; 32]));
                let is = RowId::bare(id, "map_failed");
                add(row, (is, None), Value::Str(why.into()), &mut std::iter::empty());
            }
            if !reader.accepted && reader.rows.is_empty() {
                let why = reasons(o);
                let row = rows::named(&why, Digest([0; 32]));
                // Its first line is the sentence. What follows is for the record (WP-1072).
                let said = report.unverifiable_reason(&id).and_then(|said| said.lines().next());
                let why = said.map_or(why, str::to_owned);
                rows.add(id, row, "no_verdict", Value::Str(why));
                reader.rows.insert(row.0);
                reader.untargeted.insert(row.0);
            }
            answers.insert(id.0, reader);
        }
        answers
    }

    /// Reject the readers that every rule above lets pass and verify does
    /// not accept: `Judged::publishes` says no because of them. The ordinary
    /// gate counts them as `unverified`. No row of theirs has a site. Give
    /// them, and those that no edit can cure.
    fn reject_unaccepted(
        &mut self,
        image: &gate::Compared<'_>,
        verdict: &publication::Verdict,
        answers: &mut Answers,
        rows: &mut Rows,
    ) -> Result<(protocol::Readers, BTreeMap<Digest, Unverifiable>)> {
        let (mut refused, mut past_cure) = (protocol::Readers::new(), BTreeMap::new());
        let unaccepted = &verdict.unaccepted;
        for o in image.checked.observers.iter().filter(|o| unaccepted.contains(&o.observer)) {
            let id = o.observer;
            let Some(reader) = answers.get_mut(&id.0).filter(|r| r.accepted) else { continue };
            reader.accepted = false;
            refused.insert(id.0);
            let refusal = verdict.emitted.get(&id);
            let why =
                refusal.map_or_else(|| reasons(o), super::super::super::second::Refusal::text);
            // Verify accepts such a reader, or a difference decides it: the
            // findings are not the reason.
            let found = match refusal {
                Some(refusal) if !refusal.open => Vec::new(),
                _ => self.basis.findings(image.round, id)?,
            };
            if let Some(mut cause) = unverifiable(&found) {
                if refusal.is_some() {
                    cause.why = format!("{}; {why}", cause.why);
                }
                past_cure.insert(id, cause);
            }
            let mut listed: Vec<_> = found
                .iter()
                .map(|f| (rows::finding(f, image.overlay), blame::finding_detail(f)))
                .collect();
            let ids: Vec<_> =
                found.iter().map(|f| RowId::finding(id, "unverified", f, image.overlay)).collect();
            if listed.is_empty() {
                listed.push((rows::named(&why, Digest([0; 32])), Value::Str(why.clone())));
            }
            for (n, (row, detail)) in listed.iter().enumerate() {
                let earlier = listed[..n].iter().filter(|(other, _)| other == row).count();
                let key = if earlier == 0 { *row } else { rows::repeat(*row, earlier) };
                reader.rows.insert(key.0);
                reader.untargeted.insert(key.0);
                rows.add(id, key, "unverified", detail.clone());
                if let Some(is) = ids.get(n) {
                    rows.place(key, is.clone());
                    rows.describe(id, key, About::finding(n, &found[n], image.overlay));
                }
            }
            let listed = listed.into_iter().map(|(_, detail)| detail).collect();
            self.stopped.insert(id, (why, listed));
        }
        Ok((refused, past_cure))
    }

    /// WP-1045. A record names a using-directive by its namespace, and so differs in
    /// each reader for which another part of that namespace stays. Nothing else is
    /// against such a reader here, and its outcome digest is equal: the end of the search
    /// accepts it over these rows (`conflicts/overrule.rs`), so no trial is worse for it.
    fn overrule_directives(
        &self,
        round: u64,
        verdict: &publication::Verdict,
        by_rows: &BTreeSet<Digest>,
        answers: &mut Answers,
        rows: &Rows,
    ) -> Result<()> {
        for (&id, over) in &verdict.over {
            let Some(reader) = answers.get_mut(&id.0).filter(|r| !r.accepted) else { continue };
            if !by_rows.contains(&id)
                || !matches!(over.speaks(), Some(Ok(_)))
                || rows.of(id).any(|(_, reason, ..)| reason != "finding")
            {
                continue;
            }
            let found = self.basis.findings(round, id)?;
            reader.overruled = !found.is_empty() && found.iter().all(of_directive);
        }
        Ok(())
    }

    /// The sites that still have a choice to offer a split entity.
    fn split_sites(&self, units: &BTreeSet<Digest>) -> BTreeMap<Digest, Vec<Site>> {
        let mut out = BTreeMap::<_, Vec<_>>::new();
        if units.is_empty() {
            return out;
        }
        for (at, l) in self.p.ladders.sites.iter().filter(|(_, l)| l.rungs().len() > 1) {
            for &unit in l.subjects.intersection(units) {
                out.entry(unit).or_default().push(at.clone());
            }
        }
        out
    }
}

#[cfg(test)]
pub(super) mod tests;
