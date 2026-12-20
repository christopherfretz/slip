//! From the merged stream of collapsed records to the edit set
//! (`spec/edits.md` §5.2 to §5.5, §6, §6.3): each site through §5.2's
//! treatment and §5.4's table as it streams by, then the geometry of the
//! live sites, the file agreement, the groups, the effect, and the
//! records of the set.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::edits::{
    Failure, FailureKind, GroupMember, HostRefusal, InsertStance, MacroSite, Piece, PinEntry,
    PinSite, Place, Reason, Report, Severity, Side, SourcePlace, Stance, TokenRange,
};
use slip_model::editset::{
    Cause, Edit, EditSet, Exempt, FIRST_MAX, Failed, InsertEdit, InsertRefusal, InsertSite,
    Refusal, Reported, SCHEME, Seen, SetInsertions, SetState,
};
use slip_model::{Counter, Digest, FileRef};

use slip_model::overlay::ResidueSite;

use crate::ResidueOptions;
use crate::geometry::{
    Span, at, cyclic, cyclic_with_inserts, effect, effect_with_inserts, least_crossing,
    least_sharing, least_strictly_containing, parents, share_byte,
};
use crate::groups::Ties;
use crate::outcome::{InsertOutcome, Outcome, insert_site, site};
use crate::records::{
    ClaimVal, Entry, FailVal, IEntry, ISite, KPiece, Key, PinVal, Sample, Site, Val, identity,
    insert_identity,
};

/// A piece with its copy's file by rank.
#[derive(Clone, Debug)]
pub(crate) enum P2 {
    Literal(Vec<u8>),
    Copy(u32, u64, u64),
    Spelled { key: Digest, text: Vec<u8> },
    Identifier { text: Vec<u8>, key: Option<Digest> },
    Dependent { text: Vec<u8>, was: Vec<u8> },
}

/// Why a live site was rejected after the table.
#[derive(Clone, Debug)]
pub(crate) struct Rejection {
    pub cause: Cause,
    pub other: Option<Span>,
    /// The observers to count, if not the edit's (`contested`: those of the
    /// range that contests it, §6).
    pub sample: Option<Sample>,
}

/// A live site (§5.4): a candidate edit.
#[derive(Clone, Debug)]
pub(crate) struct Live {
    pub pid: u32,
    pub lo: u64,
    pub hi: u64,
    pub pieces: Vec<P2>,
    pub val: ClaimVal,
    pub least_subject: Option<Digest>,
    pub root: Option<Digest>,
    pub rejected: Option<Rejection>,
    /// Rejected with its group (§5.5): a `with_group` refusal.
    pub gone: bool,
}

/// A site at which some `replace` claim remains after §5.2, live or not
/// (landed WP-062 §5): it blocks the live sites that cross it, cross what
/// it copies, or nest in it, as it would if it were live.
#[derive(Clone, Debug)]
pub(crate) struct Member {
    pub span: Span,
    /// The ranges its `replace` claims copy, every claim's, ascending.
    pub copies: Vec<Span>,
    /// Its index in `live`, if it is live.
    pub live: Option<usize>,
}

impl Live {
    fn span(&self) -> Span {
        (at(self.pid, self.lo), at(self.pid, self.hi))
    }

    fn alive(&self) -> bool {
        self.rejected.is_none() && !self.gone
    }

    fn copies(&self) -> impl Iterator<Item = Span> + '_ {
        self.pieces.iter().filter_map(|p| match p {
            P2::Copy(pid, lo, hi) => Some((at(*pid, *lo), at(*pid, *hi))),
            _ => None,
        })
    }

    fn reject(&mut self, cause: Cause, other: Option<Span>) {
        self.rejected = Some(Rejection { cause, other, sample: None });
    }
}

/// An insertion site with its file by rank.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PSite {
    pub pid: u32,
    pub at: u64,
    pub side: Side,
    pub rank: u32,
}

/// Which member of a rejected group caused the rejection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RootBlame {
    Replace(Span),
    Insert(PSite),
}

/// A live insertion site (§5.4, WP-174).
#[derive(Clone, Debug)]
pub(crate) struct LiveInsert {
    pub site: PSite,
    pub token: TokenRange,
    pub pieces: Vec<P2>,
    pub val: ClaimVal,
    pub least_subject: Option<Digest>,
    pub root: Option<Digest>,
    pub rejected: Option<Rejection>,
    pub gone: bool,
}

impl LiveInsert {
    fn alive(&self) -> bool {
        self.rejected.is_none() && !self.gone
    }

    fn pos(&self) -> u128 {
        at(self.site.pid, self.site.at)
    }

    fn copies(&self) -> impl Iterator<Item = Span> + '_ {
        self.pieces.iter().filter_map(|p| match p {
            P2::Copy(pid, lo, hi) => Some((at(*pid, *lo), at(*pid, *hi))),
            _ => None,
        })
    }

    fn reject(&mut self, cause: Cause, other: Option<Span>) {
        self.rejected = Some(Rejection { cause, other, sample: None });
    }
}

/// An insertion site at which some `insert` claim remains after §5.2.
#[derive(Clone, Debug)]
pub(crate) struct InsertMember {
    pub site: PSite,
    /// Bound token spans on the unified line for every remaining insert claim.
    pub tokens: Vec<Span>,
    /// Copied ranges across every remaining insert claim, ascending.
    pub copies: Vec<Span>,
    /// Its index in `live_inserts`, if live.
    pub live: Option<usize>,
}

/// A refusal of an insertion site made by the table or geometry.
#[derive(Clone, Debug)]
struct InsertSiteRefusal {
    site: PSite,
    cause: Cause,
    reason: Reason,
    macro_site: Option<MacroSite>,
    subject: Option<Digest>,
    sample: Sample,
    other: Option<Span>,
    other_insert: Option<PSite>,
    pins: Option<PinVal>,
}

/// A refusal of a site made by the table.
#[derive(Clone, Debug)]
struct SiteRefusal {
    pid: u32,
    lo: u64,
    hi: u64,
    cause: Cause,
    reason: Reason,
    macro_site: Option<MacroSite>,
    subject: Option<Digest>,
    sample: Sample,
    other: Option<Span>,
    pins: Option<PinVal>,
}

type PPlace = (u32, u64, u64);
type ReportRec = (Option<PPlace>, Severity, Vec<u8>, bool, Sample);
/// An instance (WP-139): place, specialisation's key, display, subjects.
type InstanceRec = (PPlace, Option<Digest>, String, Vec<Digest>, Sample);
type Pending = (Site, Vec<(Stance, Vec<KPiece>, ClaimVal)>, Vec<(Vec<Digest>, Sample)>);
type PendingInsert = (
    ISite,
    Vec<(InsertStance, Option<TokenRange>, Vec<KPiece>, ClaimVal)>,
    Vec<(Vec<Digest>, Sample)>,
);

/// What the stream leaves in memory: the records of the set, by rank of
/// path, and the live sites.
#[derive(Debug, Default)]
pub(crate) struct Builder {
    /// Every path a shard's `files` named, ascending: a path's rank.
    pub paths: Vec<Vec<u8>>,
    /// The `(size, content)` each path was given, ascending.
    pub versions: Vec<Vec<(u64, Digest)>>,
    pub live: Vec<Live>,
    /// Every site with a `replace` claim, ascending.
    members: Vec<Member>,
    pub live_inserts: Vec<LiveInsert>,
    /// Every insertion site with an `insert` claim, ascending.
    insert_members: Vec<InsertMember>,
    blocking: Vec<(Span, Sample)>,
    kept: Vec<PPlace>,
    unresolved: Vec<PPlace>,
    refusals: Vec<SiteRefusal>,
    insert_kept: Vec<PSite>,
    insert_unresolved: Vec<PSite>,
    insert_refusals: Vec<InsertSiteRefusal>,
    /// The rejected groups, by root, with the least site of a member with
    /// a refusal of its own: absent if a refusal of §5.2 alone took the
    /// group down.
    rejected_roots: BTreeMap<Digest, Option<RootBlame>>,
    roots: BTreeSet<Digest>,
    /// Edits with no tie, and how many of them the table rejected.
    ungrouped: u64,
    ungrouped_rejected: u64,
    /// `replace` claims that remain `replace` after §5.2.
    replaces: u64,
    /// `insert` claims that remain `insert` after §5.2.
    insert_claims: u64,
    reports: Vec<ReportRec>,
    /// WP-277: the sites forced past a refusal, with its class.
    forced: Vec<ReportRec>,
    changed: Vec<(Digest, PPlace, Vec<u8>, Sample)>,
    instances: Vec<InstanceRec>,
    failures: Vec<(FailureKind, String, Option<SourcePlace>, FailVal)>,
    pending: Option<Pending>,
    pending_insert: Option<PendingInsert>,
    sites: u64,
    sites_live: u64,
    sites_kept: u64,
    sites_unresolved: u64,
}

/// Records that the group of root `r` is rejected, by a member at `blame`
/// (with a refusal of its own) or by a refusal of §5.2 (`None`).
fn note_root(roots: &mut BTreeMap<Digest, Option<RootBlame>>, r: Digest, blame: Option<RootBlame>) {
    let e = roots.entry(r).or_insert(blame);
    *e = match (*e, blame) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
}

fn corrupt(what: &str) -> String {
    format!("the merged records of reduce are corrupt: {what}")
}

/// What the stream needs to know: the selection and the ties.
pub(crate) struct Context<'a> {
    pub selected: &'a BTreeSet<Digest>,
    pub ties: &'a mut Ties,
}

impl Builder {
    fn pid(&self, path: &[u8]) -> Result<u32, String> {
        self.paths
            .binary_search_by(|p| p.as_slice().cmp(path))
            .map(|i| i as u32)
            .map_err(|_| corrupt("a record names a file no shard listed"))
    }

    fn place(&self, s: &Site) -> Result<PPlace, String> {
        Ok((self.pid(&s.path)?, s.lo, s.hi))
    }

    /// One record of the merged stream, in order.
    pub fn push(&mut self, key: Key, val: Val, cx: &mut Context<'_>) -> Result<(), String> {
        if let Key::Claim { site: s, entry } = key {
            self.flush_insert(cx)?;
            if self.pending.as_ref().is_none_or(|p| p.0 != s) {
                self.flush(cx)?;
                self.pending = Some((s, Vec::new(), Vec::new()));
            }
            let Some((_, claims, observed)) = &mut self.pending else { unreachable!("set above") };
            match (entry, val) {
                (Entry::Claim { stance, pieces }, Val::Claim(v)) => {
                    claims.push((stance, pieces, v));
                }
                (Entry::Observed(variants), Val::Sample(v)) => observed.push((variants, v)),
                _ => return Err(corrupt("a claim without its value")),
            }
            return Ok(());
        }
        if let Key::InsertClaim { site: s, entry } = key {
            self.flush(cx)?;
            if self.pending_insert.as_ref().is_none_or(|p| p.0 != s) {
                self.flush_insert(cx)?;
                self.pending_insert = Some((s, Vec::new(), Vec::new()));
            }
            let Some((_, claims, observed)) = &mut self.pending_insert else {
                unreachable!("set above")
            };
            match (entry, val) {
                (IEntry::Claim { stance, token, pieces }, Val::Claim(v)) => {
                    claims.push((stance, token, pieces, v));
                }
                (IEntry::Observed(variants), Val::Sample(v)) => observed.push((variants, v)),
                _ => return Err(corrupt("an insertion claim without its value")),
            }
            return Ok(());
        }
        self.flush(cx)?;
        self.flush_insert(cx)?;
        match (key, val) {
            (Key::Observer(_), _) => return Err(corrupt("an observer record after the first")),
            (Key::File { path, size, content }, Val::File) => {
                if self.paths.last() != Some(&path) {
                    self.paths.push(path);
                    self.versions.push(Vec::new());
                }
                if let Some(v) = self.versions.last_mut() {
                    v.push((size, content));
                }
            }
            (Key::Report { place, severity, message, attached }, Val::Sample(s)) => {
                let place = place.as_ref().map(|p| self.place(p)).transpose()?;
                self.reports.push((place, severity, message, attached, s));
            }
            (Key::Changed { key, place, reason }, Val::Sample(s)) => {
                let place = self.place(&place)?;
                self.changed.push((key, place, reason, s));
            }
            (Key::Instance { place, spec, display, subjects }, Val::Sample(s)) => {
                let place = self.place(&place)?;
                self.instances.push((place, spec, display, subjects, s));
            }
            (Key::Failure { kind, message, place }, Val::Failure(f)) => {
                if let Some(r) = &f.refusal
                    && let Some(s) = &r.subject
                {
                    self.place(s)?;
                }
                let place = place.map(|(file, line, column)| SourcePlace { file, line, column });
                self.failures.push((kind, message, place, f));
            }
            _ => return Err(corrupt("a record with a value of another kind")),
        }
        Ok(())
    }

    /// The end of the stream.
    pub fn finish(&mut self, cx: &mut Context<'_>) -> Result<(), String> {
        self.flush(cx)?;
        self.flush_insert(cx)
    }

    /// The site whose claims have all been read: §5.2's treatment and
    /// §5.4's table.
    fn flush(&mut self, cx: &mut Context<'_>) -> Result<(), String> {
        let Some((s, claims, observed)) = self.pending.take() else { return Ok(()) };
        let pid = self.pid(&s.path)?;
        let out = site(&s, claims, &observed, cx.selected);
        if let Some(class) = &out.forced {
            let sample = observed.iter().fold(Sample::default(), |mut all, (_, one)| {
                all.join(one);
                all
            });
            let note = slip_model::force::note(class);
            // WP-277 E1: a rung-0 site names its subjects, what a refutation
            // of its kept bytes pins.
            for key in &out.rung0_subjects {
                let subject = slip_model::force::subject_note(key);
                self.forced.push((
                    Some((pid, s.lo, s.hi)),
                    Severity::Note,
                    subject,
                    false,
                    sample.clone(),
                ));
            }
            self.forced.push((Some((pid, s.lo, s.hi)), Severity::Note, note, false, sample));
        }
        self.sites += 1;
        let rejected_site = matches!(out.outcome, Outcome::Rejected { .. });
        let span = (at(pid, s.lo), at(pid, s.hi));
        let mut live_root = None;
        let mut copies = Vec::new();
        for (pieces, _) in &out.edits {
            self.replaces += 1;
            for p in pieces {
                if let KPiece::Copy(c) = p {
                    let cp = self.pid(&c.path)?;
                    copies.push((at(cp, c.lo), at(cp, c.hi)));
                }
            }
            let root = cx.ties.find(&identity(&s, pieces));
            if let Some(r) = root {
                self.roots.insert(r);
                if rejected_site {
                    note_root(&mut self.rejected_roots, r, Some(RootBlame::Replace(span)));
                }
            } else {
                self.ungrouped += 1;
                if rejected_site {
                    self.ungrouped_rejected += 1;
                }
            }
            live_root = root;
        }
        if !out.edits.is_empty() {
            copies.sort_unstable();
            copies.dedup();
            let live = matches!(out.outcome, Outcome::Live { .. }).then_some(self.live.len());
            self.members.push(Member { span, copies, live });
        }
        if let Some(b) = out.blocking
            && s.lo < s.hi
        {
            self.blocking.push((span, b));
        }
        match out.outcome {
            Outcome::Live { pieces, val } => {
                let mut p2 = Vec::with_capacity(pieces.len());
                for p in pieces {
                    p2.push(match p {
                        KPiece::Literal(b) => P2::Literal(b),
                        KPiece::Copy(c) => P2::Copy(self.pid(&c.path)?, c.lo, c.hi),
                        KPiece::Spelled { key, text } => P2::Spelled { key, text },
                        KPiece::Identifier { text, key } => P2::Identifier { text, key },
                        KPiece::Dependent { text, was } => P2::Dependent { text, was },
                    });
                }
                self.sites_live += 1;
                self.live.push(Live {
                    pid,
                    lo: s.lo,
                    hi: s.hi,
                    pieces: p2,
                    val,
                    least_subject: out.least_subject,
                    root: live_root,
                    rejected: None,
                    gone: false,
                });
            }
            Outcome::Kept => {
                self.sites_kept += 1;
                self.kept.push((pid, s.lo, s.hi));
            }
            Outcome::Unresolved => {
                self.sites_unresolved += 1;
                self.unresolved.push((pid, s.lo, s.hi));
            }
            Outcome::Rejected { cause, reason, macro_site, sample, pins } => {
                self.refusals.push(SiteRefusal {
                    pid,
                    lo: s.lo,
                    hi: s.hi,
                    cause,
                    reason,
                    macro_site,
                    subject: out.least_subject,
                    sample,
                    other: None,
                    pins,
                });
            }
            Outcome::Nothing => {}
        }
        Ok(())
    }

    /// The insertion site whose claims have all been read: §5.2's treatment
    /// and §5.4's table.
    fn flush_insert(&mut self, cx: &mut Context<'_>) -> Result<(), String> {
        let Some((s, claims, observed)) = self.pending_insert.take() else { return Ok(()) };
        let pid = self.pid(&s.path)?;
        let out = insert_site(&s, claims, &observed, cx.selected);
        if let Some(class) = &out.forced {
            let sample = observed.iter().fold(Sample::default(), |mut all, (_, one)| {
                all.join(one);
                all
            });
            let note = slip_model::force::note(class);
            // WP-277 E1: a rung-0 site names its subjects, what a refutation
            // of its kept bytes pins.
            for key in &out.rung0_subjects {
                let subject = slip_model::force::subject_note(key);
                self.forced.push((
                    Some((pid, s.at, s.at)),
                    Severity::Note,
                    subject,
                    false,
                    sample.clone(),
                ));
            }
            self.forced.push((Some((pid, s.at, s.at)), Severity::Note, note, false, sample));
        }
        self.sites += 1;
        let psite = PSite { pid, at: s.at, side: s.side, rank: s.rank };
        let rejected_site = matches!(out.outcome, InsertOutcome::Rejected { .. });
        let mut live_root = None;
        let mut copies = Vec::new();
        let mut tokens = Vec::new();
        for (tok, pieces, _) in &out.edits {
            self.insert_claims += 1;
            tokens.push((at(pid, tok.lo), at(pid, tok.hi)));
            for p in pieces {
                if let KPiece::Copy(c) = p {
                    let cp = self.pid(&c.path)?;
                    copies.push((at(cp, c.lo), at(cp, c.hi)));
                }
            }
            let root = cx.ties.find(&insert_identity(&s, *tok, pieces));
            if let Some(r) = root {
                self.roots.insert(r);
                if rejected_site {
                    note_root(&mut self.rejected_roots, r, Some(RootBlame::Insert(psite)));
                }
            } else {
                self.ungrouped += 1;
                if rejected_site {
                    self.ungrouped_rejected += 1;
                }
            }
            live_root = root;
        }
        if !out.edits.is_empty() {
            tokens.sort_unstable();
            tokens.dedup();
            copies.sort_unstable();
            copies.dedup();
            let live = matches!(out.outcome, InsertOutcome::Live { .. })
                .then_some(self.live_inserts.len());
            self.insert_members.push(InsertMember { site: psite, tokens, copies, live });
        }
        match out.outcome {
            InsertOutcome::Live { token, pieces, val } => {
                let mut p2 = Vec::with_capacity(pieces.len());
                for p in pieces {
                    p2.push(match p {
                        KPiece::Literal(b) => P2::Literal(b),
                        KPiece::Copy(c) => P2::Copy(self.pid(&c.path)?, c.lo, c.hi),
                        KPiece::Spelled { key, text } => P2::Spelled { key, text },
                        KPiece::Identifier { text, key } => P2::Identifier { text, key },
                        KPiece::Dependent { text, was } => P2::Dependent { text, was },
                    });
                }
                self.sites_live += 1;
                self.live_inserts.push(LiveInsert {
                    site: psite,
                    token,
                    pieces: p2,
                    val,
                    least_subject: out.least_subject,
                    root: live_root,
                    rejected: None,
                    gone: false,
                });
            }
            InsertOutcome::Kept => {
                self.sites_kept += 1;
                self.insert_kept.push(psite);
            }
            InsertOutcome::Unresolved => {
                self.sites_unresolved += 1;
                self.insert_unresolved.push(psite);
            }
            InsertOutcome::Rejected { cause, reason, macro_site, sample, pins } => {
                self.insert_refusals.push(InsertSiteRefusal {
                    site: psite,
                    cause,
                    reason,
                    macro_site,
                    subject: out.least_subject,
                    sample,
                    other: None,
                    other_insert: None,
                    pins,
                });
            }
            InsertOutcome::Nothing => {}
        }
        Ok(())
    }

    fn alive(&self) -> Vec<usize> {
        (0..self.live.len()).filter(|&i| self.live[i].alive()).collect()
    }

    fn alive_inserts(&self) -> Vec<usize> {
        (0..self.live_inserts.len()).filter(|&i| self.live_inserts[i].alive()).collect()
    }

    /// WP-277 (6): whether forced proposals write the live edit at
    /// `[lo, hi)` of file `pid` although it shares bytes with the blocking
    /// range `b` (a site its observers keep as written, or leave
    /// unresolved): its site is at [`Rung::Forced`]. The judge decides the
    /// image of both readings; the site carries a `forced contested` report
    /// (unless a report of its own forcing is there already), and steps down
    /// the undo ladder when refuted.
    fn forces_past_contest(&mut self, pid: u32, lo: u64, hi: u64, b: usize) -> bool {
        let path = &self.paths[pid as usize];
        if !slip_model::force::forces(path, lo, hi) {
            return false;
        }
        let at = Some((pid, lo, hi));
        if !self.forced.iter().any(|r| r.0 == at) {
            let note = slip_model::force::note(Cause::Contested.name());
            self.forced.push((at, Severity::Note, note, false, self.blocking[b].1.clone()));
        }
        true
    }

    /// §5.4's geometry, rule by rule, each over the live sites the rules
    /// before it left: `contested` by another range, `overlap`, `cyclic`.
    #[allow(clippy::too_many_lines)]
    pub fn geometry(&mut self) {
        // contested
        let blocking: Vec<Span> = self.blocking.iter().map(|b| b.0).collect();
        let spans: Vec<Span> = self.live.iter().map(Live::span).collect();
        for (i, hit) in least_sharing(&blocking, &spans).into_iter().enumerate() {
            if let Some(b) = hit {
                let (pid, lo, hi) = (self.live[i].pid, self.live[i].lo, self.live[i].hi);
                if self.forces_past_contest(pid, lo, hi, b) {
                    continue;
                }
                self.live[i].rejected = Some(Rejection {
                    cause: Cause::Contested,
                    other: Some(self.blocking[b].0),
                    sample: Some(self.blocking[b].1.clone()),
                });
            }
        }
        if !self.live_inserts.is_empty() && !blocking.is_empty() {
            let points: Vec<u128> = self.live_inserts.iter().map(LiveInsert::pos).collect();
            for (i, hit) in least_strictly_containing(&blocking, &points).into_iter().enumerate() {
                if let Some(b) = hit {
                    let PSite { pid, at, .. } = self.live_inserts[i].site;
                    if self.forces_past_contest(pid, at, at, b) {
                        continue;
                    }
                    self.live_inserts[i].rejected = Some(Rejection {
                        cause: Cause::Contested,
                        other: Some(self.blocking[b].0),
                        sample: Some(self.blocking[b].1.clone()),
                    });
                }
            }
        }

        // overlap, against every member (landed WP-062 §5): a live site
        // that crosses a member or a range a member copies, and a live site
        // whose copy a member crosses. Every pair over one set, then applied
        // together.
        let alive = self.alive();
        let s: Vec<Span> = alive.iter().map(|&i| self.live[i].span()).collect();
        let g: Vec<Span> = self.members.iter().map(|m| m.span).collect();
        let mut gc: Vec<Span> = self
            .members
            .iter()
            .flat_map(|m| m.copies.iter().copied())
            .chain(self.insert_members.iter().flat_map(|m| m.copies.iter().copied()))
            .collect();
        gc.sort_unstable();
        gc.dedup();
        let mut copies: Vec<(Span, usize)> =
            alive.iter().flat_map(|&i| self.live[i].copies().map(move |c| (c, i))).collect();
        copies.sort_unstable();
        let mut c: Vec<Span> = copies.iter().map(|x| x.0).collect();
        c.dedup();
        let site_member = least_crossing(&g, &s);
        let site_copy = least_crossing(&gc, &s);
        let copy_member = least_crossing(&g, &c);
        let mut hit: BTreeMap<usize, Span> = BTreeMap::new();
        let mut note = |i: usize, other: Span| {
            let e = hit.entry(i).or_insert(other);
            *e = (*e).min(other);
        };
        for (k, &i) in alive.iter().enumerate() {
            if let Some(x) = site_member[k] {
                note(i, g[x]);
            }
            if let Some(x) = site_copy[k] {
                note(i, gc[x]);
            }
        }
        for (ci, x) in copy_member.iter().enumerate() {
            if let Some(x) = x {
                let lo = copies.partition_point(|y| y.0 < c[ci]);
                let hi = copies.partition_point(|y| y.0 <= c[ci]);
                for y in &copies[lo..hi] {
                    note(y.1, g[*x]);
                }
            }
        }
        for (i, other) in hit {
            self.live[i].reject(Cause::Overlap, Some(other));
        }
        // Insertion copy pieces crossing a replace member.
        if !self.live_inserts.is_empty() && !g.is_empty() {
            let alive_ins = self.alive_inserts();
            let mut icopies: Vec<(Span, usize)> = alive_ins
                .iter()
                .flat_map(|&i| self.live_inserts[i].copies().map(move |c| (c, i)))
                .collect();
            if !icopies.is_empty() {
                icopies.sort_unstable();
                let mut ic: Vec<Span> = icopies.iter().map(|x| x.0).collect();
                ic.dedup();
                let icopy_member = least_crossing(&g, &ic);
                let mut ihit: BTreeMap<usize, Span> = BTreeMap::new();
                for (ci, x) in icopy_member.iter().enumerate() {
                    if let Some(x) = x {
                        let lo = icopies.partition_point(|y| y.0 < ic[ci]);
                        let hi = icopies.partition_point(|y| y.0 <= ic[ci]);
                        for y in &icopies[lo..hi] {
                            let e = ihit.entry(y.1).or_insert(g[*x]);
                            *e = (*e).min(g[*x]);
                        }
                    }
                }
                for (i, other) in ihit {
                    self.live_inserts[i].reject(Cause::Overlap, Some(other));
                }
            }
        }

        // cyclic, over every member: a live site left on a cycle.
        if self.insert_members.is_empty() {
            let member_copies: Vec<(usize, Span)> = self
                .members
                .iter()
                .enumerate()
                .flat_map(|(k, m)| m.copies.iter().map(move |&c| (k, c)))
                .collect();
            for k in cyclic(&g, &member_copies) {
                if let Some(i) = self.members[k].live
                    && self.live[i].alive()
                {
                    self.live[i].reject(Cause::Cyclic, None);
                }
            }
        } else {
            let r_len = self.members.len();
            let all_copies: Vec<(usize, Span)> = self
                .members
                .iter()
                .enumerate()
                .flat_map(|(k, m)| m.copies.iter().map(move |&c| (k, c)))
                .chain(
                    self.insert_members
                        .iter()
                        .enumerate()
                        .flat_map(|(j, m)| m.copies.iter().map(move |&c| (r_len + j, c))),
                )
                .collect();
            let ins_tokens: Vec<Vec<Span>> =
                self.insert_members.iter().map(|m| m.tokens.clone()).collect();
            let (bad_rep, bad_ins) = cyclic_with_inserts(&g, &ins_tokens, &all_copies);
            for k in bad_rep {
                if let Some(i) = self.members[k].live
                    && self.live[i].alive()
                {
                    self.live[i].reject(Cause::Cyclic, None);
                }
            }
            for j in bad_ins {
                if let Some(i) = self.insert_members[j].live
                    && self.live_inserts[i].alive()
                {
                    self.live_inserts[i].reject(Cause::Cyclic, None);
                }
            }
        }
    }

    /// The ranks of the files whose agreement pass 2 checks (§5.4): those
    /// of the live sites left and of the files they copy from.
    pub fn agreement_files(&self) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        for l in self.live.iter().filter(|l| l.alive()) {
            out.insert(l.pid);
            for p in &l.pieces {
                if let P2::Copy(pid, _, _) = p {
                    out.insert(*pid);
                }
            }
        }
        for l in self.live_inserts.iter().filter(|l| l.alive()) {
            out.insert(l.site.pid);
            for p in &l.pieces {
                if let P2::Copy(pid, _, _) = p {
                    out.insert(*pid);
                }
            }
        }
        out
    }

    /// `file_differs` (§5.4): `seen` holds, for a file checked, every
    /// `(size, content)` pass 2 found.
    pub fn file_agreement(&mut self, seen: &BTreeMap<u32, BTreeSet<(u64, Digest)>>) {
        let differs = |pid: u32| {
            let mut all: BTreeSet<(u64, Digest)> =
                self.versions[pid as usize].iter().copied().collect();
            if let Some(s) = seen.get(&pid) {
                all.extend(s.iter().copied());
            }
            all.len() > 1
        };
        let bad: BTreeSet<u32> =
            self.agreement_files().into_iter().filter(|&p| differs(p)).collect();
        for l in self.live.iter_mut().filter(|l| l.alive()) {
            let copies_bad =
                l.pieces.iter().any(|p| matches!(p, P2::Copy(pid, _, _) if bad.contains(pid)));
            if bad.contains(&l.pid) || copies_bad {
                l.reject(Cause::FileDiffers, None);
            }
        }
        for l in self.live_inserts.iter_mut().filter(|l| l.alive()) {
            let copies_bad =
                l.pieces.iter().any(|p| matches!(p, P2::Copy(pid, _, _) if bad.contains(pid)));
            if bad.contains(&l.site.pid) || copies_bad {
                l.reject(Cause::FileDiffers, None);
            }
        }
    }

    /// The located pin-none refusals an indivisible migration can keep.
    /// An independent conflict or a partially withheld group still vetoes the set.
    pub fn residue(
        &self,
        options: &ResidueOptions<'_>,
        observer: &dyn Fn(u64) -> Digest,
    ) -> Vec<ResidueSite> {
        if options.budget == 0 || !self.rejected_roots.is_empty() {
            return Vec::new();
        }
        let ranges = self
            .refusals
            .iter()
            .map(|r| ((r.pid, r.lo, r.hi), r.cause, r.reason, &r.sample, r.pins.as_ref()));
        let insertions = self.insert_refusals.iter().map(|r| {
            let place = (r.site.pid, r.site.at, r.site.at);
            (place, r.cause, r.reason, &r.sample, r.pins.as_ref())
        });
        let mut sites = BTreeMap::new();
        for (place, cause, reason, sample, pins) in ranges.chain(insertions) {
            if !cause.is_residue_eligible() || pins.is_some_and(|(keys, _)| !keys.is_empty()) {
                return Vec::new();
            }
            let (reasons, claims) =
                sites.entry(place).or_insert_with(|| (BTreeSet::new(), BTreeSet::new()));
            if cause == Cause::SiteRefused {
                reasons.insert(reason.name().to_owned());
                if let Some((_, joined_reasons)) = pins {
                    reasons.extend(joined_reasons.iter().map(|r| r.name().to_owned()));
                }
            } else {
                reasons.insert(cause.name().to_owned());
            }
            claims.extend(sample.first.iter().map(|&i| observer(i)));
            if sites.len() as u64 > options.budget {
                return Vec::new();
            }
        }
        if options.dropped.iter().any(|(path, lo, hi)| {
            self.pid(path).map_or(true, |pid| !sites.contains_key(&(pid, *lo, *hi)))
        }) {
            return Vec::new();
        }
        for &(pid, lo, hi) in sites.keys() {
            if self.live.iter().any(|l| l.alive() && l.pid == pid && l.lo < hi && lo < l.hi)
                || self.live_inserts.iter().any(|l| {
                    l.alive()
                        && l.site.pid == pid
                        && ((lo < l.site.at && l.site.at < hi) || (lo == hi && lo == l.site.at))
                })
            {
                return Vec::new();
            }
        }
        sites
            .into_iter()
            .map(|((pid, lo, hi), (reasons, mut observers))| {
                let path = self.paths[pid as usize].clone();
                if let Some(readers) = options.readers.get(&path) {
                    observers.extend(readers);
                }
                let site = (path, lo, hi);
                let expected_entities =
                    options.expected.get(&site).into_iter().flatten().copied().collect();
                ResidueSite {
                    path: site.0,
                    lo,
                    hi,
                    expected_entities,
                    reasons: reasons.into_iter().collect(),
                    observers: observers.into_iter().collect(),
                }
            })
            .collect()
    }

    /// §5.5: groups rejected, then effect, repeated until nothing more is
    /// rejected. `indivisible`: every edit is one group. `refused_subjects`:
    /// the subjects some refusal of §5.2 names; `subject_refusals`: whether
    /// there is any.
    #[allow(clippy::too_many_lines)]
    pub fn groups(
        &mut self,
        indivisible: bool,
        refused_subjects: &BTreeSet<Digest>,
        subject_refusals: bool,
        admit_residue: bool,
    ) {
        self.reject_groups(indivisible, refused_subjects, subject_refusals, admit_residue);
        let g: Vec<Span> = self.members.iter().map(|m| m.span).collect();
        if self.insert_members.is_empty() {
            loop {
                // The carriers: the live sites that remain. Every member is a
                // container, whatever became of it (landed WP-062 §5).
                let carriers: Vec<(usize, Span)> = self
                    .members
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.live.is_some_and(|i| self.live[i].alive()))
                    .flat_map(|(k, m)| m.copies.iter().map(move |&c| (k, c)))
                    .collect();
                let mut other: BTreeMap<usize, Span> = BTreeMap::new();
                for (x, p) in effect(&g, &carriers) {
                    for (a, b) in [(x, p), (p, x)] {
                        if let Some(i) = self.members[a].live
                            && self.live[i].alive()
                        {
                            let e = other.entry(i).or_insert(g[b]);
                            *e = (*e).min(g[b]);
                        }
                    }
                }
                if other.is_empty() {
                    break;
                }
                for (i, o) in other {
                    self.live[i].reject(Cause::Buried, Some(o));
                }
                self.reject_groups(indivisible, refused_subjects, subject_refusals, admit_residue);
            }
            return;
        }
        let r_len = self.members.len();
        let ins_pos: Vec<u128> =
            self.insert_members.iter().map(|m| at(m.site.pid, m.site.at)).collect();
        let ins_tokens: Vec<Vec<Span>> =
            self.insert_members.iter().map(|m| m.tokens.clone()).collect();
        loop {
            let carriers: Vec<(usize, Span)> = self
                .members
                .iter()
                .enumerate()
                .filter(|(_, m)| m.live.is_some_and(|i| self.live[i].alive()))
                .flat_map(|(k, m)| m.copies.iter().map(move |&c| (k, c)))
                .chain(
                    self.insert_members
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.live.is_some_and(|i| self.live_inserts[i].alive()))
                        .flat_map(|(j, m)| m.copies.iter().map(move |&c| (r_len + j, c))),
                )
                .collect();
            let (buried_replaces, contested_inserts) =
                effect_with_inserts(&g, &ins_pos, &ins_tokens, &carriers);
            let mut rep_reject: BTreeMap<usize, (Cause, Span)> = BTreeMap::new();
            let mut ins_reject: BTreeMap<usize, Span> = BTreeMap::new();
            for (x, p) in buried_replaces {
                for (a, b) in [(x, p), (p, x)] {
                    if let Some(i) = self.members[a].live
                        && self.live[i].alive()
                    {
                        rep_reject
                            .entry(i)
                            .and_modify(|e| {
                                if (Cause::Buried, g[b]) < *e {
                                    *e = (Cause::Buried, g[b]);
                                }
                            })
                            .or_insert((Cause::Buried, g[b]));
                    }
                }
            }
            for (j, p) in contested_inserts {
                if let Some(i) = self.insert_members[j].live
                    && self.live_inserts[i].alive()
                {
                    ins_reject.entry(i).and_modify(|e| *e = (*e).min(g[p])).or_insert(g[p]);
                }
                if let Some(i) = self.members[p].live
                    && self.live[i].alive()
                {
                    let pt = (ins_pos[j], ins_pos[j]);
                    rep_reject
                        .entry(i)
                        .and_modify(|e| {
                            if (Cause::Contested, pt) < *e {
                                *e = (Cause::Contested, pt);
                            }
                        })
                        .or_insert((Cause::Contested, pt));
                }
            }
            if rep_reject.is_empty() && ins_reject.is_empty() {
                break;
            }
            for (i, (cause, o)) in rep_reject {
                self.live[i].reject(cause, Some(o));
            }
            for (i, o) in ins_reject {
                self.live_inserts[i].reject(Cause::Contested, Some(o));
            }
            self.reject_groups(indivisible, refused_subjects, subject_refusals, admit_residue);
        }
    }

    /// A group is rejected if one of its edits is at a rejected site, or a
    /// refusal of §5.2 names a subject one of its claims names; under an
    /// `indivisible` request, also if any site was refused (landed WP-062
    /// §5).
    fn reject_groups(
        &mut self,
        indivisible: bool,
        refused: &BTreeSet<Digest>,
        subject_refusals: bool,
        admit_residue: bool,
    ) {
        if indivisible {
            let any = subject_refusals
                || (!admit_residue
                    && (!self.refusals.is_empty() || !self.insert_refusals.is_empty()))
                || self.live.iter().any(|l| l.rejected.is_some())
                || self.live_inserts.iter().any(|l| l.rejected.is_some());
            if any {
                for l in &mut self.live {
                    l.gone = l.rejected.is_none();
                }
                for l in &mut self.live_inserts {
                    l.gone = l.rejected.is_none();
                }
            }
            return;
        }
        for l in &mut self.live {
            let named = l.val.subjects.iter().any(|k| refused.contains(k));
            let span = l.span();
            match l.root {
                Some(r) if l.rejected.is_some() => {
                    note_root(&mut self.rejected_roots, r, Some(RootBlame::Replace(span)));
                }
                Some(r) if named && !l.gone => note_root(&mut self.rejected_roots, r, None),
                None if l.rejected.is_none() && named => l.gone = true,
                _ => {}
            }
        }
        for l in &mut self.live_inserts {
            let named = l.val.subjects.iter().any(|k| refused.contains(k));
            let site = l.site;
            match l.root {
                Some(r) if l.rejected.is_some() => {
                    note_root(&mut self.rejected_roots, r, Some(RootBlame::Insert(site)));
                }
                Some(r) if named && !l.gone => note_root(&mut self.rejected_roots, r, None),
                None if l.rejected.is_none() && named => l.gone = true,
                _ => {}
            }
        }
        for l in &mut self.live {
            if l.alive() && l.root.is_some_and(|r| self.rejected_roots.contains_key(&r)) {
                l.gone = true;
            }
        }
        for l in &mut self.live_inserts {
            if l.alive() && l.root.is_some_and(|r| self.rejected_roots.contains_key(&r)) {
                l.gone = true;
            }
        }
    }
}

/// What the edit set is made of beyond the builder.
pub(crate) struct Parts<'a> {
    pub plan: Digest,
    pub round: u64,
    pub transform: Digest,
    pub basis: Digest,
    pub indivisible: bool,
    pub subjects: Vec<slip_model::edits::Subject>,
    pub rules: Vec<slip_model::keys::Rule>,
    pub subject_refusals: Vec<crate::subjects::SubjectRefusal>,
    pub residue: Vec<ResidueSite>,
    pub no_observer: bool,
    pub rule_conflict: bool,
    /// Guard G1 (§4.2; WP-174 I0): refuses a set that would be accepted
    /// with an insertion edit.
    pub header_units: Option<&'a crate::HeaderUnits>,
    pub unparsed: Vec<Digest>,
    pub counters: BTreeMap<String, u64>,
    pub observer: &'a dyn Fn(u64) -> Digest,
    pub display: &'a dyn Fn(Digest) -> Option<String>,
}

fn place_of(s: Span) -> PPlace {
    ((s.0 >> 64) as u32, s.0 as u64, s.1 as u64)
}

impl Builder {
    /// The edit set (§6).
    #[allow(clippy::too_many_lines)]
    pub fn assemble(self, mut parts: Parts<'_>) -> EditSet {
        let first = |s: &Sample| s.first.iter().map(|&i| (parts.observer)(i)).collect::<Vec<_>>();
        let refused_otherwise =
            !parts.subject_refusals.is_empty() || parts.no_observer || parts.rule_conflict;
        let finals: Vec<&Live> = self.live.iter().filter(|l| l.alive()).collect();
        let final_inserts: Vec<&LiveInsert> =
            self.live_inserts.iter().filter(|l| l.alive()).collect();
        // G1: the set would be accepted with an insertion edit.
        let header_units =
            parts.header_units.filter(|_| !refused_otherwise && !final_inserts.is_empty());
        let set_refused = refused_otherwise || header_units.is_some();
        let residue = if !set_refused
            && !self.live.iter().any(|l| l.rejected.is_some())
            && !self.live_inserts.iter().any(|l| l.rejected.is_some())
        {
            parts.residue
        } else {
            Vec::new()
        };
        let accepted = !set_refused
            && (!finals.is_empty() || !final_inserts.is_empty() || !residue.is_empty());
        let finals: Vec<&Live> = if accepted { finals } else { Vec::new() };
        let final_inserts: Vec<&LiveInsert> = if accepted { final_inserts } else { Vec::new() };

        // Refusals of sites.
        let mut site_refusals: Vec<SiteRefusal> = self.refusals.clone();
        for l in &self.live {
            if let Some(r) = &l.rejected {
                site_refusals.push(SiteRefusal {
                    pid: l.pid,
                    lo: l.lo,
                    hi: l.hi,
                    cause: r.cause,
                    reason: Reason::None,
                    macro_site: l.val.macro_site.clone(),
                    subject: l.least_subject,
                    sample: r.sample.clone().unwrap_or_else(|| l.val.sample.clone()),
                    other: r.other,
                    pins: None,
                });
            } else if l.gone && !parts.indivisible {
                // Taken down with its group (§5.5): named by a refusal of
                // its own, with the least member that has one (landed
                // WP-062 §6). Under an `indivisible` request the refused
                // state says it.
                let other = l.root.and_then(|r| {
                    self.rejected_roots.get(&r).copied().flatten().map(|b| match b {
                        RootBlame::Replace(span) => span,
                        RootBlame::Insert(s) => {
                            let pt = at(s.pid, s.at);
                            (pt, pt)
                        }
                    })
                });
                site_refusals.push(SiteRefusal {
                    pid: l.pid,
                    lo: l.lo,
                    hi: l.hi,
                    cause: Cause::WithGroup,
                    reason: Reason::None,
                    macro_site: l.val.macro_site.clone(),
                    subject: l.least_subject,
                    sample: l.val.sample.clone(),
                    other,
                    pins: None,
                });
            }
        }
        let mut insert_site_refusals: Vec<InsertSiteRefusal> = self.insert_refusals.clone();
        for l in &self.live_inserts {
            if let Some(r) = &l.rejected {
                insert_site_refusals.push(InsertSiteRefusal {
                    site: l.site,
                    cause: r.cause,
                    reason: Reason::None,
                    macro_site: l.val.macro_site.clone(),
                    subject: l.least_subject,
                    sample: r.sample.clone().unwrap_or_else(|| l.val.sample.clone()),
                    other: r.other,
                    other_insert: None,
                    pins: None,
                });
            } else if l.gone && !parts.indivisible {
                let (other, other_insert) =
                    match l.root.and_then(|r| self.rejected_roots.get(&r).copied().flatten()) {
                        Some(RootBlame::Replace(span)) => (Some(span), None),
                        Some(RootBlame::Insert(s)) => (None, Some(s)),
                        None => (None, None),
                    };
                insert_site_refusals.push(InsertSiteRefusal {
                    site: l.site,
                    cause: Cause::WithGroup,
                    reason: Reason::None,
                    macro_site: l.val.macro_site.clone(),
                    subject: l.least_subject,
                    sample: l.val.sample.clone(),
                    other,
                    other_insert,
                    pins: None,
                });
            }
        }

        // The files the records name, and their indices.
        let mut named: BTreeSet<u32> = BTreeSet::new();
        for l in &finals {
            named.insert(l.pid);
            for p in &l.pieces {
                if let P2::Copy(pid, _, _) = p {
                    named.insert(*pid);
                }
            }
        }
        for l in &final_inserts {
            named.insert(l.site.pid);
            for p in &l.pieces {
                if let P2::Copy(pid, _, _) = p {
                    named.insert(*pid);
                }
            }
        }
        named.extend(self.changed.iter().map(|c| c.1.0));
        named.extend(self.kept.iter().map(|k| k.0));
        named.extend(self.unresolved.iter().map(|k| k.0));
        named.extend(self.insert_kept.iter().map(|s| s.pid));
        named.extend(self.insert_unresolved.iter().map(|s| s.pid));
        for r in &site_refusals {
            named.insert(r.pid);
            if let Some(o) = r.other {
                named.insert(place_of(o).0);
            }
        }
        for r in &insert_site_refusals {
            named.insert(r.site.pid);
            if let Some(o) = r.other {
                named.insert(place_of(o).0);
            }
            if let Some(s) = r.other_insert {
                named.insert(s.pid);
            }
        }
        named.extend(self.reports.iter().filter_map(|r| r.0.map(|p| p.0)));
        for (.., f) in &self.failures {
            if let Some(Some(s)) = f.refusal.as_ref().map(|r| r.subject.as_ref()) {
                // `push` checked the path.
                if let Ok(i) = self.paths.binary_search_by(|p| p.as_slice().cmp(&s.path)) {
                    named.insert(i as u32);
                }
            }
        }
        let mut index = vec![u64::MAX; self.paths.len()];
        let mut files = Vec::with_capacity(named.len());
        for &pid in &named {
            index[pid as usize] = files.len() as u64;
            // The greatest size, then the least content: every place any
            // shard gave in the file is within it (landed WP-062 §6).
            let vs = &self.versions[pid as usize];
            let size = vs.iter().map(|v| v.0).max().unwrap_or(0);
            let content =
                vs.iter().filter(|v| v.0 == size).map(|v| v.1).min().unwrap_or(Digest([0; 32]));
            files.push(FileRef { path: self.paths[pid as usize].clone(), size, content });
        }
        let pl = |p: PPlace| Place { file: index[p.0 as usize], lo: p.1, hi: p.2 };
        let isite = |s: PSite| InsertSite {
            file: index[s.pid as usize],
            at: s.at,
            side: s.side,
            rank: s.rank,
        };
        let to_pieces = |ps: &[P2]| -> Vec<Piece> {
            ps.iter()
                .map(|p| match p {
                    P2::Literal(b) => Piece::Literal(b.clone()),
                    P2::Copy(pid, lo, hi) => Piece::Copy(pl((*pid, *lo, *hi))),
                    P2::Spelled { key, text } => Piece::Spelled { key: *key, text: text.clone() },
                    P2::Identifier { text, key } => {
                        Piece::Identifier { text: text.clone(), key: *key }
                    }
                    P2::Dependent { text, was } => {
                        Piece::Dependent { text: text.clone(), was: was.clone() }
                    }
                })
                .collect()
        };

        // Edits and insertion edits.
        let edits: Vec<Edit> = finals
            .iter()
            .map(|l| Edit {
                file: index[l.pid as usize],
                lo: l.lo,
                hi: l.hi,
                pieces: to_pieces(&l.pieces),
                subjects: l.val.subjects.clone(),
                tiers: l.val.tiers,
                macro_site: l.val.macro_site.clone(),
                notes: l.val.notes.clone(),
                observers: l.val.sample.observers,
                votes: l.val.votes,
                first: first(&l.val.sample),
            })
            .collect();
        let insert_edits: Vec<InsertEdit> = final_inserts
            .iter()
            .map(|l| InsertEdit {
                file: index[l.site.pid as usize],
                at: l.site.at,
                side: l.site.side,
                rank: l.site.rank,
                token: l.token,
                pieces: to_pieces(&l.pieces),
                subjects: l.val.subjects.clone(),
                tiers: l.val.tiers,
                macro_site: l.val.macro_site.clone(),
                notes: l.val.notes.clone(),
                observers: l.val.sample.observers,
                votes: l.val.votes,
                first: first(&l.val.sample),
            })
            .collect();
        let mut groups: Vec<Vec<u64>> = Vec::new();
        let mut insert_groups: Vec<Vec<GroupMember>> = Vec::new();
        if !parts.indivisible {
            let mut by_root: BTreeMap<Digest, Vec<GroupMember>> = BTreeMap::new();
            for (i, l) in finals.iter().enumerate() {
                if let Some(r) = l.root {
                    by_root.entry(r).or_default().push(GroupMember::Replace(i as u64));
                }
            }
            for (i, l) in final_inserts.iter().enumerate() {
                if let Some(r) = l.root {
                    by_root.entry(r).or_default().push(GroupMember::Insert(i as u64));
                }
            }
            for mut g in by_root.into_values() {
                if g.len() < 2 {
                    continue;
                }
                g.sort();
                if g.iter().any(|m| matches!(m, GroupMember::Insert(_))) {
                    insert_groups.push(g);
                } else {
                    groups.push(
                        g.into_iter()
                            .map(|m| match m {
                                GroupMember::Replace(i) => i,
                                GroupMember::Insert(_) => unreachable!("checked above"),
                            })
                            .collect(),
                    );
                }
            }
            groups.sort();
            insert_groups.sort();
        }

        // `changed`, in force where an edit shares a byte with the place.
        let spans: Vec<Span> = finals.iter().map(|l| l.span()).collect();
        let mut reach: Vec<u128> = Vec::with_capacity(spans.len());
        for s in &spans {
            reach.push(reach.last().map_or(s.1, |&m: &u128| m.max(s.1)));
        }
        let in_force = |p: PPlace| {
            let q = (at(p.0, p.1), at(p.0, p.2));
            let k = spans.partition_point(|s| s.0 < q.1);
            // The edits before `k` start before the place ends; one shares
            // a byte iff the furthest end among them is past its start.
            k > 0 && reach[k - 1] > q.0 && share_byte(q, q)
        };
        let changed: Vec<Exempt> = self
            .changed
            .iter()
            .map(|(key, p, reason, s)| Exempt {
                key: *key,
                place: pl(*p),
                reason: reason.clone(),
                in_force: in_force(*p),
                observers: s.observers,
                first: first(s),
            })
            .collect();

        // Refusals.
        let mut refusals: Vec<Refusal> = Vec::new();
        let alone = |cause| Refusal {
            cause,
            file: None,
            lo: 0,
            hi: 0,
            reason: Reason::None,
            subject: None,
            display: None,
            macro_site: None,
            other: None,
            observers: 0,
            first: Vec::new(),
        };
        if parts.no_observer {
            refusals.push(alone(Cause::NoObserver));
        }
        if parts.rule_conflict {
            refusals.push(alone(Cause::RuleConflict));
        }
        if let Some(g) = header_units {
            refusals.push(Refusal {
                observers: g.observers,
                first: g.first.iter().copied().take(FIRST_MAX).collect(),
                ..alone(Cause::HeaderUnits)
            });
        }
        if self.replaces == 0 && self.insert_claims == 0 && residue.is_empty() {
            refusals.push(alone(Cause::NoEdit));
        }
        for r in &parts.subject_refusals {
            refusals.push(Refusal {
                subject: r.subject,
                display: r.subject.and_then(parts.display),
                observers: r.sample.observers,
                first: first(&r.sample),
                ..alone(r.cause)
            });
        }
        let mut rejected_sites: BTreeSet<PPlace> = BTreeSet::new();
        for r in &site_refusals {
            rejected_sites.insert((r.pid, r.lo, r.hi));
            refusals.push(Refusal {
                cause: r.cause,
                file: Some(index[r.pid as usize]),
                lo: r.lo,
                hi: r.hi,
                reason: r.reason,
                subject: r.subject,
                display: r.subject.and_then(parts.display),
                macro_site: r.macro_site.clone(),
                other: r.other.map(|o| pl(place_of(o))),
                observers: r.sample.observers,
                first: first(&r.sample),
            });
        }
        refusals.sort_by(Refusal::cmp_key);

        let mut rejected_insert_sites: BTreeSet<PSite> = BTreeSet::new();
        let mut insert_refusals: Vec<InsertRefusal> = insert_site_refusals
            .iter()
            .map(|r| {
                rejected_insert_sites.insert(r.site);
                InsertRefusal {
                    cause: r.cause,
                    file: index[r.site.pid as usize],
                    at: r.site.at,
                    side: r.site.side,
                    rank: r.site.rank,
                    reason: r.reason,
                    subject: r.subject,
                    display: r.subject.and_then(parts.display),
                    macro_site: r.macro_site.clone(),
                    other: r.other.map(|o| pl(place_of(o))),
                    other_insert: r.other_insert.map(isite),
                    observers: r.sample.observers,
                    first: first(&r.sample),
                }
            })
            .collect();
        insert_refusals.sort_by(InsertRefusal::cmp_key);

        // Instances (WP-139): those at an edit or at a refusal of a site.
        let mut ranges: BTreeSet<PPlace> = finals.iter().map(|l| (l.pid, l.lo, l.hi)).collect();
        ranges.extend(site_refusals.iter().map(|r| (r.pid, r.lo, r.hi)));
        let instances: Vec<Seen> = self
            .instances
            .iter()
            .filter(|i| ranges.contains(&i.0))
            .map(|(p, spec, display, subjects, s)| Seen {
                instance: slip_model::edits::Instance {
                    place: pl(*p),
                    spec: *spec,
                    display: display.clone(),
                    subjects: subjects.clone(),
                },
                observers: s.observers,
                first: first(s),
            })
            .collect();

        let mut reports: Vec<Reported> = self
            .reports
            .iter()
            .chain(&self.forced)
            .map(|(place, severity, message, attached, s)| Reported {
                report: Report {
                    place: place.map(pl),
                    severity: *severity,
                    message: message.clone(),
                    attached: *attached,
                },
                observers: s.observers,
                first: first(s),
            })
            .collect();
        if !self.forced.is_empty() {
            reports.sort_by(|a, b| a.report.cmp(&b.report));
            reports.dedup_by(|a, b| a.report == b.report);
        }
        let failures: Vec<Failed> = self
            .failures
            .iter()
            .map(|(kind, message, place, f)| Failed {
                failure: Failure {
                    kind: *kind,
                    message: message.clone(),
                    place: place.clone(),
                    rendered: f.rendered.clone(),
                    refusal: f.refusal.as_ref().map(|r| HostRefusal {
                        function: r.function.clone(),
                        errc: r.errc.clone(),
                        message: r.message.clone(),
                        subject: r.subject.as_ref().and_then(|s| {
                            let pid =
                                self.paths.binary_search_by(|p| p.as_slice().cmp(&s.path)).ok()?;
                            Some(pl((pid as u32, s.lo, s.hi)))
                        }),
                    }),
                },
                observers: f.sample.observers,
                first: first(&f.sample),
            })
            .collect();

        // Counters (§6.3).
        let c = &mut parts.counters;
        let mut set = |name: &str, v: u64| {
            c.insert(name.to_owned(), v);
        };
        set("reduce.sites", self.sites);
        set("reduce.sites.live", self.sites_live);
        set("reduce.sites.kept", self.sites_kept);
        set("reduce.sites.unresolved", self.sites_unresolved);
        set("reduce.sites.rejected", (rejected_sites.len() + rejected_insert_sites.len()) as u64);
        let (groups_all, groups_rejected) = if parts.indivisible {
            let any = self.replaces > 0 || self.insert_claims > 0;
            let rejected = any && (set_refused || (edits.is_empty() && insert_edits.is_empty()));
            (u64::from(any), u64::from(rejected))
        } else {
            let live_ungrouped = self.live.iter().filter(|l| l.root.is_none()).count() as u64
                + self.live_inserts.iter().filter(|l| l.root.is_none()).count() as u64;
            let live_ungrouped_rejected =
                self.live.iter().filter(|l| l.root.is_none() && !l.alive()).count() as u64
                    + self.live_inserts.iter().filter(|l| l.root.is_none() && !l.alive()).count()
                        as u64;
            let mut rejected_roots: BTreeSet<Digest> =
                self.rejected_roots.keys().copied().collect();
            if set_refused {
                rejected_roots.clone_from(&self.roots);
            }
            let ungrouped_rejected = if set_refused {
                self.ungrouped
            } else {
                self.ungrouped_rejected + live_ungrouped_rejected
            };
            let _ = live_ungrouped;
            (
                self.roots.len() as u64 + self.ungrouped,
                rejected_roots.len() as u64 + ungrouped_rejected,
            )
        };
        set("reduce.groups", groups_all);
        set("reduce.groups.rejected", groups_rejected);
        set("reduce.edits", (edits.len() + insert_edits.len()) as u64);
        set(
            "reduce.edits.shared",
            (edits.iter().filter(|e| e.observers > 1).count()
                + insert_edits.iter().filter(|e| e.observers > 1).count()) as u64,
        );
        set(
            "reduce.edits.max_observers",
            edits
                .iter()
                .map(|e| e.observers)
                .chain(insert_edits.iter().map(|e| e.observers))
                .max()
                .unwrap_or(0),
        );
        set("reduce.edits.nested", parents(&spans).len() as u64);
        set(
            "reduce.files",
            edits
                .iter()
                .map(|e| e.file)
                .chain(insert_edits.iter().map(|e| e.file))
                .collect::<BTreeSet<_>>()
                .len() as u64,
        );
        for (sev, name) in
            [(Severity::Note, "note"), (Severity::Review, "review"), (Severity::Error, "error")]
        {
            set(
                &format!("reduce.reports.{name}"),
                reports.iter().filter(|r| r.report.severity == sev).count() as u64,
            );
        }
        set("reduce.changed", changed.len() as u64);
        set("reduce.changed.in_force", changed.iter().filter(|c| c.in_force).count() as u64);
        let counters: Vec<Counter> =
            parts.counters.into_iter().map(|(name, value)| Counter { name, value }).collect();

        // Pin sets (EDTS section 3, WP-193): per-site join over refusing
        // observers, with empty (`pin none`, incurable) absorbing (`spec/migrate.md` §8.3).
        let mut pin_map: BTreeMap<PinSite, (BTreeSet<Digest>, BTreeSet<Reason>)> = BTreeMap::new();
        for r in &site_refusals {
            if let Some(ps) = &r.pins {
                let site =
                    PinSite::Range(Place { file: index[r.pid as usize], lo: r.lo, hi: r.hi });
                merge_pins(&mut pin_map, site, ps);
            }
        }
        for r in &insert_site_refusals {
            if let Some(ps) = &r.pins {
                let site = PinSite::Insert(isite(r.site));
                merge_pins(&mut pin_map, site, ps);
            }
        }
        let pins: Vec<PinEntry> = pin_map
            .into_iter()
            .map(|(site, (ks, rs))| PinEntry {
                site,
                pins: ks.into_iter().collect(),
                reasons: rs.into_iter().collect(),
            })
            .collect();

        EditSet {
            scheme: SCHEME,
            plan: parts.plan,
            round: parts.round,
            transform: parts.transform,
            basis: parts.basis,
            state: if accepted { SetState::Accepted } else { SetState::Refused },
            files,
            subjects: parts.subjects,
            rules: parts.rules,
            edits,
            groups,
            changed,
            kept: self.kept.iter().map(|&p| pl(p)).collect(),
            unresolved: self.unresolved.iter().map(|&p| pl(p)).collect(),
            refusals,
            reports,
            failures,
            unparsed: parts.unparsed,
            counters,
            instances,
            unresolved_reasons: Vec::new(),
            insertions: SetInsertions {
                edits: insert_edits,
                groups: insert_groups,
                kept: self.insert_kept.iter().map(|&s| isite(s)).collect(),
                unresolved: self.insert_unresolved.iter().map(|&s| isite(s)).collect(),
                refusals: insert_refusals,
            },
            pins,
            residue,
        }
    }
}

fn merge_pins(
    map: &mut BTreeMap<PinSite, (BTreeSet<Digest>, BTreeSet<Reason>)>,
    site: PinSite,
    (ps, rs): &PinVal,
) {
    match map.entry(site) {
        std::collections::btree_map::Entry::Vacant(e) => {
            e.insert((ps.iter().copied().collect(), rs.iter().copied().collect()));
        }
        std::collections::btree_map::Entry::Occupied(mut e) => {
            let (keys, reasons) = e.get_mut();
            if ps.is_empty() || keys.is_empty() {
                keys.clear();
            } else {
                keys.extend(ps.iter().copied());
            }
            reasons.extend(rs.iter().copied());
        }
    }
}
