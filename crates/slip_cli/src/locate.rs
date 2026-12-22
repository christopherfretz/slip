//! Names and places of findings (`spec/verify.md` §6.1, work packages
//! WP-052 and WP-054): the four items of §6.1 "Interface".
//!
//! Outside the trusted base: no verdict depends on a name or a place
//! (§5.2), and a `Where` that points at the wrong token is a defect of the
//! report, not of the verification. The one thing a verdict takes from
//! here is [`Side::tu`], for guard G3.
//!
//! [`take`] walks one image once with [`slip_digest::trace::trace`] for
//! the wanted keys, and keeps what [`fill`] reads: the names of those
//! keys and of every unit a kept trace refers to, each unit of a wanted
//! key with its group class and whether it is indeterminate, the traces,
//! and the cause of each indeterminate key. [`fill`] then makes each
//! finding's `location` from the two sides as §6.1 "The site of a
//! difference" and "Other findings" say. A unit whose stream, written
//! again, did not hash to its digest has no trace (counted by
//! [`Side::unstable`], `verify.traces.unstable`), and a finding that needs
//! its trace has no `location`.

use std::collections::BTreeMap;

use slip_digest::trace::{Trace, trace};
use slip_digest::{Detail, Input, Options, ReadOnly, ReadOnlyFiles};
use slip_model::Digest;
use slip_model::declared::{ExistingLocal, ExistingOpening};
use slip_model::digests::GroupClass;
use slip_model::keys::RuleTable;
use slip_model::transform::Ownership;
use slip_model::verdict::{Finding, FindingKind, OneSidedDerived, OneSidedSide, Site, Where};
use slip_verify::run::migration::{Referent, Renamed};

/// How often a unit names each function or variable, by its mapped key and
/// that of the entity it hangs from ([`trace::Named`]).
type Named = BTreeMap<(Digest, Digest), u64>;

/// Longest `Finding::name`, in bytes (§6.1).
const NAME_MAX: usize = 4096;

/// One unit of a wanted key in one image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct UnitAt {
    key: Digest,
    digest: Digest,
    class: GroupClass,
    indeterminate: bool,
}

/// What localisation needs from one image, taken while its parse is in
/// memory: the `tu` digest of the walk; the names of the wanted keys and
/// of the keys the kept traces refer to (every name a unit of such a key
/// has, sorted by key then name); the units of the wanted keys; their
/// traces; the cause of each indeterminate wanted key; and how many of
/// those units have no trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    tu: Digest,
    names: Vec<(Digest, String)>,
    /// Sorted, without duplicates.
    units: Vec<UnitAt>,
    /// Sorted by `(key, digest)`, as `trace` gives them.
    traces: Vec<Trace>,
    /// The causes of each indeterminate wanted key as the walk prints
    /// them, first cause first, joined by `; ` (WP-341), sorted by key.
    causes: Vec<(Digest, String)>,
    /// Informational notes per wanted key from `Output::namespace_openings`
    /// (WP-143 F3) and `Output::namespace_parts` (WP-141), sorted by key.
    notes: Vec<(Digest, String)>,
    /// When `<order>` is indeterminate due to `ownership/skipped-group-in-tainted-file`,
    /// the `(subject_path, line, column)` of the skipped group's opener (WP-180 W1).
    skipped_group_opener: Option<(Vec<u8>, u64, u64)>,
    unstable: u64,
    /// The second writing panicked: the walk stopped tracing there, and
    /// the wanted units it had not traced have no trace.
    panicked: bool,
}

impl Side {
    /// The `tu` digest of the walk that took this side.
    pub fn tu(&self) -> &Digest {
        &self.tu
    }

    /// Units of the wanted keys whose stream, written again, did not hash
    /// to their digest: they have no trace (`verify.traces.unstable`,
    /// §7.2). A unit is a key and a digest: two groups' copies of one
    /// are one stream.
    pub fn unstable(&self) -> u64 {
        self.unstable
    }

    /// Whether the second writing panicked (`verify.traces.panicked`,
    /// §7.2): the walk's state is not trusted after it, so nothing more
    /// was traced on this side; its units with no trace are not counted
    /// in [`Side::unstable`].
    pub fn panicked(&self) -> bool {
        self.panicked
    }

    /// The first name, in the order of its bytes, of a unit of `key`.
    fn name(&self, key: &Digest) -> Option<&str> {
        let start = self.names.partition_point(|(k, _)| k < key);
        self.names[start..].iter().take_while(|(k, _)| k == key).map(|(_, n)| n.as_str()).min()
    }

    /// The units of `key`.
    fn units_of(&self, key: &Digest) -> &[UnitAt] {
        let start = self.units.partition_point(|u| u.key < *key);
        let len = self.units[start..].iter().take_while(|u| u.key == *key).count();
        &self.units[start..start + len]
    }

    /// The trace of the unit of `key` with `digest`.
    fn trace_of(&self, key: &Digest, digest: &Digest) -> Option<&Trace> {
        self.traces
            .binary_search_by(|t| (&t.key, &t.digest).cmp(&(key, digest)))
            .ok()
            .map(|i| &self.traces[i])
    }

    /// How often a unit of `key` names each function or variable: of
    /// several units, the most. `None` if one has no trace.
    fn named(&self, key: &Digest) -> Option<Named> {
        let mut all = Named::new();
        for unit in self.units_of(key) {
            for to in &self.trace_of(key, &unit.digest)?.named {
                let most = all.entry((to.key, to.home)).or_default();
                *most = to.times.max(*most);
            }
        }
        Some(all)
    }

    /// The causes of the indeterminate key `key`, as the walk prints them.
    fn cause(&self, key: &Digest) -> &str {
        self.causes.binary_search_by(|(k, _)| k.cmp(key)).map_or("", |i| self.causes[i].1.as_str())
    }

    /// Informational note for `key` (`Output::namespace_openings`,
    /// `Output::namespace_parts`), if any.
    fn note(&self, key: &Digest) -> Option<&str> {
        self.notes.binary_search_by(|(k, _)| k.cmp(key)).ok().map(|i| self.notes[i].1.as_str())
    }
}

/// One walk of `input` under `rules` and the run's `files` (names asked
/// for; read-only files as the verify job's walk of the same image
/// decides them), tracing the units whose key is in `keys` (sorted, no
/// duplicates). Detail `all`: the unit lists say which units a wanted
/// key has, in which class of group, and which are indeterminate; the
/// `tu` digest does not depend on detail.
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "mirrors verify walk inputs plus keys"
)]
pub fn take(
    input: &Input<'_>,
    rules: &RuleTable,
    files: Option<&Ownership>,
    existing: &[Digest],
    existing_local: &[ExistingLocal],
    existing_openings: &[ExistingOpening],
    tokens: &[slip_model::declared::Token],
    keys: &[Digest],
) -> Side {
    let read_only = ReadOnlyFiles::new(files, input.sm, input.subject_path);
    let options = Options {
        rules,
        read_only: ReadOnly::files(&read_only),
        existing,
        existing_local,
        existing_openings,
        detail: Detail::All,
        names: true,
        rule_use: false,
        reach_net: false,
        // The step 1 walk's tokens (WP-294): the same post-image digests
        // the same only with them.
        tokens,
        owned_lists: false,
    };
    let run = trace(input, &options, keys);
    let wanted = |k: &Digest| keys.binary_search(k).is_ok();
    let output = run.output;
    let mut units: Vec<UnitAt> = Vec::new();
    for g in &output.digests.groups {
        for u in g.units.iter().flatten().filter(|u| wanted(&u.key)) {
            units.push(UnitAt {
                key: u.key,
                digest: u.digest,
                class: g.class,
                indeterminate: u.is_indeterminate(),
            });
        }
    }
    units.sort();
    units.dedup();
    // An indeterminate unit is no defect of the walk if it has no trace
    // (its digest may be marked after it was written: a collision).
    let mut streams: Vec<(Digest, Digest)> =
        units.iter().filter(|u| !u.indeterminate).map(|u| (u.key, u.digest)).collect();
    streams.dedup();
    let (traces, panicked) = (run.traces, run.panicked);
    let unstable = if panicked {
        0
    } else {
        streams
            .iter()
            .filter(|(k, d)| traces.binary_search_by(|t| (&t.key, &t.digest).cmp(&(k, d))).is_err())
            .count() as u64
    };
    let mut shown: Vec<Digest> = keys.to_vec();
    shown.extend(traces.iter().flat_map(|t| t.refs.iter().map(|r| r.key)));
    shown.extend(traces.iter().flat_map(|t| t.named.iter().map(|n| n.key)));
    shown.sort_unstable();
    shown.dedup();
    let mut names: Vec<(Digest, String)> =
        output.names.into_iter().filter(|(k, _)| shown.binary_search(k).is_ok()).collect();
    names.sort();
    let skipped_group_opener = output.skipped_group_opener.clone();
    let shown = |c: &slip_digest::Cause| match (c, &skipped_group_opener) {
        (
            slip_digest::Cause::Unsupported(
                "ownership/skipped-group-in-tainted-file"
                | "ownership/skipped-group-reads-owned-macro",
            ),
            Some((file, line, _)),
        ) => format!("{c} ({}:{line})", String::from_utf8_lossy(file)),
        _ => c.to_string(),
    };
    let causes = output
        .all_causes
        .iter()
        .filter(|(k, _)| wanted(k))
        .map(|(k, every)| (*k, every.iter().map(shown).collect::<Vec<_>>().join("; ")))
        .collect();
    // WP-143 SF3 & WP-141 F6: carry `Output::namespace_openings` and
    // `Output::namespace_parts` notes into `Where.post.what` for wanted keys.
    let mut raw_notes: Vec<(Digest, String)> = Vec::new();
    for o in &output.namespace_openings {
        if wanted(&o.unit) {
            raw_notes.push((o.unit, o.note()));
        }
    }
    for p in &output.namespace_parts {
        if wanted(&p.unit) {
            raw_notes.push((p.unit, p.note()));
        }
    }
    raw_notes.sort();
    raw_notes.dedup();
    let mut notes: Vec<(Digest, String)> = Vec::new();
    for (k, text) in raw_notes {
        match notes.last_mut() {
            Some((prev_k, prev_text)) if *prev_k == k => {
                prev_text.push_str("; ");
                prev_text.push_str(&text);
            }
            _ => notes.push((k, text)),
        }
    }
    Side {
        tu: output.digests.tu,
        names,
        units,
        traces,
        causes,
        notes,
        skipped_group_opener,
        unstable,
        panicked,
    }
}

/// `verify.traces.unstable` and `verify.traces.panicked` (§7.2) of a
/// step 6: the units of the wanted keys whose second writing did not hash
/// to their digest, and the images whose second writing panicked, over
/// the pre-image (if taken) and the post-image.
pub fn unplaced(pre: Option<&Side>, post: &Side) -> (u64, u64) {
    let sides = pre.into_iter().chain([post]);
    sides.fold((0, 0), |(u, p), s| (u + s.unstable, p + u64::from(s.panicked)))
}

/// The keys of the first `locate` findings, sorted, no duplicates.
pub fn wanted(findings: &[Finding], locate: usize) -> Vec<Digest> {
    let mut keys: Vec<Digest> = findings.iter().take(locate).filter_map(|f| f.key).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// The keys of the first `locate` one-sided derived entries on `side`, sorted,
/// no duplicates.
pub fn wanted_one_sided(
    one_sided: &[OneSidedDerived],
    locate: usize,
    side: OneSidedSide,
) -> Vec<Digest> {
    let mut keys: Vec<Digest> =
        one_sided.iter().take(locate).filter(|e| e.side == side).map(|e| e.key).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// Fills `name` and first-mark position `(site_file, line, column)` of the
/// first `locate` one-sided derived entries from the side that holds each
/// entry (`Pre` from `pre`, `Post` from `post`).
pub fn fill_one_sided(
    entries: &mut [OneSidedDerived],
    locate: usize,
    pre: Option<&Side>,
    post: Option<&Side>,
) {
    for e in entries.iter_mut().take(locate) {
        let side = match e.side {
            OneSidedSide::Pre => pre,
            OneSidedSide::Post => post,
        };
        let Some(side) = side else { continue };
        if let Some(name) = side.name(&e.key) {
            cut(name).clone_into(&mut e.name);
        }
        if let Some(site) = first_of_least(side, &e.key, |_| true) {
            e.site_file = site.file;
            if site.line > 0 && site.column > 0 {
                e.line = site.line;
                e.column = site.column;
            } else {
                e.line = 0;
                e.column = 0;
            }
        }
    }
}

/// Most keys of pair findings traced beyond the first `locate` findings
/// for their field (§4 step 5 "Blame", WP-287), per image.
pub const BLAME_KEYS: usize = 256;

/// Whether `f` is a difference of one unit on each side: a `changed` or
/// `derived_changed` finding with `pre` and `post` (§6.1 "The site of a
/// difference"). Only such a finding has a field other than [`NO_PAIR`].
pub fn is_pair(f: &Finding) -> bool {
    matches!(f.kind, FindingKind::Changed | FindingKind::DerivedChanged)
        && f.pre.is_some()
        && f.post.is_some()
}

/// The keys a step 6 traces, sorted, no duplicates: those of [`wanted`]
/// over the first `limit` of `findings` (all of the comparison's, in its
/// order), and, when `locate` is not 0, the keys of the first
/// [`BLAME_KEYS`] pair findings among all of them (WP-287), whose field
/// [`field`] reads from their traces. Both images trace the same keys.
pub fn traced(findings: &[Finding], limit: usize, locate: usize) -> Vec<Digest> {
    let mut keys = wanted(&findings[..findings.len().min(limit)], locate);
    if locate > 0 {
        keys.extend(findings.iter().filter(|f| is_pair(f)).filter_map(|f| f.key).take(BLAME_KEYS));
        keys.sort_unstable();
        keys.dedup();
    }
    keys
}

/// The keys [`renamed`] reads, sorted, no duplicates: every
/// `derived_changed` finding's, whatever the limits of the report.
pub fn derived_changed(findings: &[Finding]) -> Vec<Digest> {
    let derived = findings.iter().filter(|f| f.kind == FindingKind::DerivedChanged);
    let mut keys: Vec<Digest> = derived.filter_map(|f| f.key).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// The units of `keys` that name other functions or variables in the
/// post-image than in the pre-image, or whose references cannot be read
/// (WP-578). The keys are mapped by the declared rules, so an entity that
/// moved compares equal: a different key is a different entity.
pub fn renamed(keys: &[Digest], pre: Option<&Side>, post: &Side) -> Vec<Renamed> {
    let mut out = Vec::new();
    for key in keys {
        let sides = pre.and_then(|pre| Some((pre, pre.named(key)?, post.named(key)?)));
        let (before, after) = match &sides {
            Some((pre, a, b)) if a != b => (surplus(pre, a, b), surplus(post, b, a)),
            Some(_) => continue,
            None => Default::default(),
        };
        let at = first_of_least(post, key, |_| true).unwrap_or_default();
        let name = pre.and_then(|p| p.name(key)).or_else(|| post.name(key));
        out.push(Renamed {
            unit: (*key, name.map_or("", cut).to_owned()),
            file: at.file,
            line: at.line,
            column: at.column,
            before,
            after,
        });
    }
    out
}

/// The entities `side` names more often than the other image does.
fn surplus(side: &Side, here: &Named, there: &Named) -> Vec<Referent> {
    here.iter()
        .filter(|&(to, n)| *n > there.get(to).copied().unwrap_or(0))
        .map(|(&(key, home), _)| Referent {
            key,
            home,
            name: side.name(&key).map_or("", cut).to_owned(),
        })
        .collect()
}

/// The field of a determinate finding that is not a pair ([`is_pair`]):
/// a unit on one side only, or more than one unmatched unit (§6.1).
pub const NO_PAIR: &str = "no_pair";
/// The field of a pair one of whose units has no trace: not traced (the
/// key beyond [`BLAME_KEYS`], `locate` 0, no step 6, the pre-image not
/// parsed again), or a unit [`Side::unstable`] counts, or after a panic.
pub const UNTRACED: &str = "untraced";
/// The field of a pair of §4 step 4: a declared (or `tu`) unit on one
/// side and a derived one on the other, not compared field by field.
pub const DECLARED_AND_DERIVED: &str = "declared_and_derived";

/// The first field of the streams of `f`'s two units where they differ
/// (§4 step 5 "Blame", WP-287): [`NO_PAIR`], [`UNTRACED`] or
/// [`DECLARED_AND_DERIVED`]; else, at the first offset where the two
/// streams differ (§6.1 "The site of a difference"), the pre-image
/// trace's last section at or before it when the unit has sections (a
/// substitution unit: `head`, `slots`, `rows`, `edges`, `attempt`), else
/// the node of its last mark at or before it (the unit's key kind at
/// offset 0, or a statement's or expression's kind). Names only: no
/// verdict reads it.
pub fn field(f: &Finding, pre: Option<&Side>, post: Option<&Side>) -> &'static str {
    let (Some(key), Some(a), Some(b)) = (f.key, f.pre, f.post) else { return NO_PAIR };
    if !is_pair(f) {
        return NO_PAIR;
    }
    let (Some(pre), Some(post)) = (pre, post) else { return UNTRACED };
    let (Some(ta), Some(tb)) = (pre.trace_of(&key, &a), post.trace_of(&key, &b)) else {
        return UNTRACED;
    };
    if declared_and_derived(pre, post, &key, &a, &b) {
        return DECLARED_AND_DERIVED;
    }
    let d = first_difference(&ta.stream, &tb.stream);
    let at = ta.sections.partition_point(|&(_, offset)| offset <= d);
    if let Some(&(label, _)) = at.checked_sub(1).map(|i| &ta.sections[i]) {
        return label;
    }
    let at = ta.marks.partition_point(|m| m.offset <= d);
    at.checked_sub(1).map_or(UNTRACED, |i| ta.marks[i].node)
}

/// Fills `name` and `location` of the first `locate` findings (§6.1);
/// changes no other field. `name`: the first name, in byte order, of a
/// unit of the key in the pre-image when it has one, else in the
/// post-image, cut to 4096 bytes at a character boundary. `location`: as
/// [`place`] makes it. `pre` is `None` when the pre-image was not parsed:
/// every name then comes from the post-image, and a finding that needs a
/// unit of the pre-image has no `location`.
pub fn fill(findings: &mut [Finding], locate: usize, pre: Option<&Side>, post: &Side) {
    for f in findings.iter_mut().take(locate) {
        let Some(key) = f.key else { continue };
        let name = pre.and_then(|p| p.name(&key)).or_else(|| post.name(&key));
        if let Some(name) = name {
            cut(name).clone_into(&mut f.name);
        }
        f.location = place(f, &key, pre, post);
    }
}

/// Diagnostic only. The first changed byte can point inside an allowed
/// site. Also name changed reference targets from the two existing traces
/// so a later change of overload remains visible.
pub(crate) fn site_difference(f: &mut Finding, pre: &Side, post: &Side, reason: &str) {
    let (Some(key), Some(a), Some(b), Some(location)) = (f.key, f.pre, f.post, &mut f.location)
    else {
        return;
    };
    let mut detail = format!("declared site refused ({reason})");
    if let (Some(left), Some(right)) = (pre.trace_of(&key, &a), post.trace_of(&key, &b)) {
        let mut changes = BTreeMap::<Digest, i64>::new();
        for r in &left.refs {
            *changes.entry(r.key).or_default() -= 1;
        }
        for r in &right.refs {
            *changes.entry(r.key).or_default() += 1;
        }
        for (target, count) in changes {
            if count != 0
                && let Some(name) = pre.name(&target).or_else(|| post.name(&target))
            {
                detail.push_str(if count < 0 { " - " } else { " + " });
                detail.push_str(name);
                if detail.len() >= NAME_MAX {
                    break;
                }
            }
        }
    }
    cut(&detail).clone_into(&mut location.pre.what);
}

/// The `Where` of finding `f` of key `key` (§6.1 "The site of a
/// difference", "Other findings"); `None` when a unit it needs has no
/// trace in its image.
fn place(f: &Finding, key: &Digest, pre: Option<&Side>, post: &Side) -> Option<Where> {
    match f.kind {
        FindingKind::Changed | FindingKind::DerivedChanged => {
            let pre = pre?;
            let mut w = match (f.pre, f.post) {
                (Some(a), Some(b)) => {
                    let (ta, tb) = (pre.trace_of(key, &a)?, post.trace_of(key, &b)?);
                    if declared_and_derived(pre, post, key, &a, &b) {
                        // §4 step 4: the two units are not compared.
                        Where { pre: first_mark(ta, ""), post: first_mark(tb, "") }
                    } else {
                        let d = first_difference(&ta.stream, &tb.stream);
                        Where { pre: site(ta, d, pre), post: site(tb, d, post) }
                    }
                }
                _ => Where {
                    pre: first_of_least(pre, key, |_| true)?,
                    post: first_of_least(post, key, |_| true)?,
                },
            };
            if f.kind == FindingKind::Changed
                && let Some(note) = post.note(key)
            {
                let combined = if w.post.what.is_empty() {
                    note.to_owned()
                } else {
                    format!("{}; {note}", w.post.what)
                };
                cut(&combined).clone_into(&mut w.post.what);
            }
            Some(w)
        }
        FindingKind::Removed | FindingKind::DerivedOnlyPre => {
            Some(Where { pre: first_of_least(pre?, key, |_| true)?, post: Site::default() })
        }
        FindingKind::Added | FindingKind::DerivedOnlyPost => {
            let mut post_site = first_of_least(post, key, |_| true)?;
            if f.kind == FindingKind::Added
                && let Some(note) = post.note(key)
            {
                cut(note).clone_into(&mut post_site.what);
            }
            Some(Where { pre: Site::default(), post: post_site })
        }
        FindingKind::Indeterminate | FindingKind::DerivedIndeterminate => {
            let side = |s: Option<&Side>| -> Option<Site> {
                let Some(s) = s else { return Some(Site::default()) };
                if !s.units_of(key).iter().any(|u| u.indeterminate) {
                    return Some(Site::default());
                }
                let mut site = first_of_least(s, key, |u| u.indeterminate)?;
                let cause = s.cause(key);
                cut(cause).clone_into(&mut site.what);
                if site.file.is_empty()
                    && (cause.starts_with("unsupported ownership/skipped-group-in-tainted-file")
                        || cause
                            .starts_with("unsupported ownership/skipped-group-reads-owned-macro"))
                    && let Some((file, line, col)) = &s.skipped_group_opener
                {
                    site.file.clone_from(file);
                    site.line = *line;
                    site.column = *col;
                }
                Some(site)
            };
            Some(Where { pre: side(pre)?, post: side(Some(post))? })
        }
    }
}

/// Whether the units of `key` with digest `a` in `pre` and `b` in `post`
/// are a declared (or `tu`) unit on one side and a derived one on the
/// other: a `changed` of §4 step 4.
fn declared_and_derived(pre: &Side, post: &Side, key: &Digest, a: &Digest, b: &Digest) -> bool {
    let derived = |s: &Side, d: &Digest| {
        let of: Vec<&UnitAt> = s.units_of(key).iter().filter(|u| u.digest == *d).collect();
        !of.is_empty() && of.iter().all(|u| u.class == GroupClass::Derived)
    };
    derived(pre, a) != derived(post, b)
}

/// The first mark of the unit of `key` with the smallest digest among
/// those `keep` holds of, `what` empty; the empty site when the side has
/// none; `None` when that unit has no trace.
fn first_of_least(s: &Side, key: &Digest, keep: impl Fn(&UnitAt) -> bool) -> Option<Site> {
    let Some(u) = s.units_of(key).iter().filter(|u| keep(u)).min_by_key(|u| u.digest) else {
        return Some(Site::default());
    };
    Some(first_mark(s.trace_of(key, &u.digest)?, ""))
}

/// The site of a trace's first mark (offset 0), with `what`.
fn first_mark(t: &Trace, what: &str) -> Site {
    let mut site = t.marks.first().map_or_else(Site::default, |m| Site {
        source: m.source,
        file: m.file.clone(),
        line: m.line,
        column: m.column,
        node: m.node.to_owned(),
        what: String::new(),
    });
    what.clone_into(&mut site.what);
    site
}

/// The first offset at which `a` and `b` differ; the length of the
/// shorter if one is a prefix of the other.
pub(crate) fn first_difference(a: &[u8], b: &[u8]) -> u64 {
    let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    n as u64
}

/// The site at offset `d` of trace `t` of side `s`: the last mark whose
/// offset is at most `d`, and `refers to <name>` when `d` lies inside a
/// reference of the trace, with the name of its key in that image (64
/// hexadecimal digits if it has no unit there).
fn site(t: &Trace, d: u64, s: &Side) -> Site {
    let end = t.marks.partition_point(|m| m.offset <= d);
    let mut site = match end.checked_sub(1).map(|i| &t.marks[i]) {
        Some(m) => Site {
            source: m.source,
            file: m.file.clone(),
            line: m.line,
            column: m.column,
            node: m.node.to_owned(),
            what: String::new(),
        },
        None => Site::default(),
    };
    let at = t.refs.partition_point(|r| r.offset + r.len <= d);
    if let Some(r) = t.refs.get(at).filter(|r| r.offset <= d) {
        let name = s.name(&r.key).map_or_else(|| r.key.to_string(), |n| cut(n).to_owned());
        site.what = format!("refers to {name}");
    }
    site
}

/// `text` cut to at most [`NAME_MAX`] bytes at a character boundary.
fn cut(text: &str) -> &str {
    let mut end = text.len().min(NAME_MAX);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use slip_digest::trace::{Mark, RefAt};

    use super::*;

    fn d(n: u8) -> Digest {
        Digest([n; 32])
    }

    fn finding(kind: FindingKind, key: Option<Digest>) -> Finding {
        Finding {
            kind,
            key,
            file: Vec::new(),
            pre: None,
            post: None,
            name: String::new(),
            location: None,
        }
    }

    fn changed(key: u8, pre: u8, post: u8) -> Finding {
        Finding {
            pre: Some(d(pre)),
            post: Some(d(post)),
            ..finding(FindingKind::Changed, Some(d(key)))
        }
    }

    fn side(names: &[(u8, &str)]) -> Side {
        let mut names: Vec<(Digest, String)> =
            names.iter().map(|&(k, n)| (d(k), n.to_owned())).collect();
        names.sort();
        Side {
            tu: d(0),
            names,
            units: Vec::new(),
            traces: Vec::new(),
            causes: Vec::new(),
            notes: Vec::new(),
            skipped_group_opener: None,
            unstable: 0,
            panicked: false,
        }
    }

    // §7.2: `unstable` adds the units of both sides; `panicked` counts the
    // sides whose second writing panicked; a side not taken counts nothing.
    #[test]
    fn s7_2_unplaced_counts_both_sides() {
        let side_of = |unstable, panicked| Side { unstable, panicked, ..side(&[]) };
        assert_eq!(unplaced(None, &side_of(0, false)), (0, 0));
        assert_eq!(unplaced(Some(&side_of(2, false)), &side_of(1, true)), (3, 1));
        assert_eq!(unplaced(Some(&side_of(0, true)), &side_of(0, true)), (0, 2));
    }

    fn mark(offset: u64, node: &'static str, line: u64) -> Mark {
        Mark { source: None, offset, node, file: b"t.cpp".to_vec(), line, column: 1 }
    }

    /// A side holding one unit of `key` (class `class`) with the trace
    /// `stream`, `marks`, `refs`; its digest is `digest`.
    fn with_unit(
        mut s: Side,
        key: u8,
        digest: u8,
        class: GroupClass,
        stream: &[u8],
        marks: Vec<Mark>,
        refs: Vec<RefAt>,
    ) -> Side {
        s.units.push(UnitAt { key: d(key), digest: d(digest), class, indeterminate: false });
        s.units.sort();
        s.traces.push(Trace {
            key: d(key),
            digest: d(digest),
            stream: stream.to_vec(),
            marks,
            refs,
            sections: Vec::new(),
            named: Vec::new(),
        });
        s.traces.sort_by_key(|t| (t.key, t.digest));
        s
    }

    // §6.1 "Interface": `wanted` is the keys of the first `locate`
    // findings, sorted, without duplicates; a finding without a key adds
    // none.
    #[test]
    fn s6_1_wanted_is_the_first_keys_sorted() {
        let k = |n| finding(FindingKind::Changed, n);
        let f = [k(Some(d(5))), k(Some(d(2))), k(None), k(Some(d(5)))];
        assert_eq!(wanted(&f, 4), [d(2), d(5)]);
        assert_eq!(wanted(&f, 1), [d(5)]);
        assert!(wanted(&f, 0).is_empty());
        assert_eq!(wanted(&f, 99), [d(2), d(5)]);
    }

    // §6.1 "Names": the pre-image's name when it has one, else the
    // post-image's; of several, the first by bytes; only the first
    // `locate` findings; cut to 4096 bytes at a character boundary.
    #[test]
    fn s6_1_fill_names_from_pre_then_post() {
        let pre = side(&[(1, "a::f()"), (3, "z"), (3, "b")]);
        let post = side(&[(1, "post::f()"), (2, "only_post")]);
        let k = |n| finding(FindingKind::Added, n);
        let mut f = vec![
            k(Some(d(1))),
            k(Some(d(2))),
            k(Some(d(3))),
            k(Some(d(4))),
            k(None),
            k(Some(d(1))),
        ];
        fill(&mut f, 5, Some(&pre), &post);
        let names: Vec<&str> = f.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["a::f()", "only_post", "b", "", "", ""]);
        assert!(f[5].location.is_none(), "past `locate`: untouched");
        let mut g = vec![k(Some(d(1)))];
        fill(&mut g, 1, None, &post);
        assert_eq!(g[0].name, "post::f()");
        let mut g = vec![k(Some(d(1)))];
        fill(&mut g, 0, Some(&pre), &post);
        assert_eq!(g[0].name, "");

        let long = format!("{}é", "x".repeat(4095));
        let mut g = vec![k(Some(d(7)))];
        fill(&mut g, 1, None, &side(&[(7, &long)]));
        assert_eq!(g[0].name, "x".repeat(4095));
        let exact = "y".repeat(4097);
        let mut g = vec![k(Some(d(7)))];
        fill(&mut g, 1, None, &side(&[(7, &exact)]));
        assert_eq!(g[0].name, "y".repeat(4096));
    }

    // §6.1 "The site of a difference": `d` is the first differing offset
    // (here 5); the site on each side is the last mark at or before it (a
    // mark at `d` itself counts; one after does not).
    #[test]
    fn s6_1_site_is_the_last_mark_at_or_before_the_first_difference() {
        let stream_a = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let mut stream_b = stream_a;
        stream_b[5] = 9;
        let marks = |at_d: bool| {
            vec![
                mark(0, "function", 1),
                mark(3, "CallExpr", 2),
                if at_d { mark(5, "IntegerLiteral", 3) } else { mark(4, "DeclRefExpr", 3) },
                mark(6, "ReturnStmt", 4),
            ]
        };
        let pre = with_unit(side(&[]), 1, 10, GroupClass::Declared, &stream_a, marks(true), vec![]);
        let post =
            with_unit(side(&[]), 1, 11, GroupClass::Declared, &stream_b, marks(false), vec![]);
        let mut f = vec![changed(1, 10, 11)];
        fill(&mut f, 1, Some(&pre), &post);
        let w = f[0].location.clone().expect("a location");
        assert_eq!((w.pre.node.as_str(), w.pre.line), ("IntegerLiteral", 3), "mark at d");
        assert_eq!((w.post.node.as_str(), w.post.line), ("DeclRefExpr", 3), "mark before d");
        assert_eq!(w.pre.file, b"t.cpp");
        assert_eq!(w.pre.what, "");
        assert_eq!(first_difference(&stream_a, &stream_b), 5);
        // One a prefix of the other: the length of the shorter.
        assert_eq!(first_difference(&[1, 2], &[1, 2, 3]), 2);
        assert_eq!(first_difference(&[], &[1]), 0);
    }

    // §6.1: `what` is `refers to <name>` when `d` lies inside a reference
    // of the trace (its first and last byte), the name in that image, and
    // the key in hexadecimal when the image has no name for it; outside
    // every reference it is empty.
    #[test]
    fn s6_1_what_names_the_reference_at_the_difference() {
        let mut pre = vec![0u8; 40];
        pre[0] = 7;
        let marks = || vec![mark(0, "function", 1), mark(1, "CallExpr", 2)];
        let refs = |key: u8| vec![RefAt { offset: 4, len: 32, key: d(key) }];
        for (at, inside) in [(4usize, true), (35, true), (3, false), (36, false)] {
            let mut post = pre.clone();
            post[at] = 1;
            let pre_side = with_unit(
                side(&[(20, "lib::f(long)")]),
                1,
                10,
                GroupClass::Declared,
                &pre,
                marks(),
                refs(20),
            );
            let post_side =
                with_unit(side(&[]), 1, 11, GroupClass::Declared, &post, marks(), refs(21));
            let mut found = vec![changed(1, 10, 11)];
            fill(&mut found, 1, Some(&pre_side), &post_side);
            let w = found[0].location.clone().expect("a location");
            if inside {
                assert_eq!(w.pre.what, "refers to lib::f(long)", "byte {at}");
                assert_eq!(w.post.what, format!("refers to {}", d(21)), "byte {at}");
            } else {
                assert_eq!((w.pre.what.as_str(), w.post.what.as_str()), ("", ""), "byte {at}");
            }
            assert_eq!(w.pre.node, "CallExpr");
        }
    }

    // `spec/landed/migrate/WP-578.md`: the names of all units of a key, as
    // counts; a unit without a trace, or no pre-image, is a row with neither
    // side; equal names are no row, whatever else changed.
    #[test]
    fn wp578_renamed_compares_what_each_image_names() {
        let unit = |s: Side, digest: u8, named: &[(u8, u8, u64)]| {
            let marks = vec![mark(0, "function", 3)];
            let mut s = with_unit(s, 1, digest, GroupClass::Derived, &[digest], marks, vec![]);
            let trace = s.traces.iter_mut().find(|t| t.digest == d(digest)).unwrap();
            let to = |&(key, home, times)| slip_digest::trace::Named {
                key: d(key),
                home: d(home),
                times,
            };
            trace.named = named.iter().map(to).collect();
            s
        };
        let names = [(1, "call<A>()"), (20, "f(A)"), (30, "g()")];
        let pre = unit(side(&names), 10, &[(20, 20, 1), (30, 30, 1)]);
        let to = |key: u8, home: u8, name: &str| Referent {
            key: d(key),
            home: d(home),
            name: name.into(),
        };
        let read = |pre: Option<&Side>, post: &Side| {
            let mut rows = renamed(&[d(1)], pre, post);
            assert!(rows.len() < 2);
            let row = rows.pop()?;
            assert_eq!((row.unit.0, row.file.as_slice(), row.line), (d(1), &b"t.cpp"[..], 3));
            Some((row.before, row.after))
        };
        let other = unit(side(&names), 11, &[(21, 22, 1), (30, 30, 1)]);
        assert_eq!(
            read(Some(&pre), &other),
            Some((vec![to(20, 20, "f(A)")], vec![to(21, 22, "")]))
        );
        assert_eq!(read(Some(&pre), &unit(side(&[]), 11, &[(20, 20, 1), (30, 30, 1)])), None);
        // A second call of `g` in the place of `f`'s.
        let twice = unit(side(&names), 11, &[(30, 30, 2)]);
        let (f, g) = (vec![to(20, 20, "f(A)")], vec![to(30, 30, "g()")]);
        assert_eq!(read(Some(&pre), &twice), Some((f, g)));
        // Two units of one key: the most of either.
        let both = unit(unit(side(&names), 11, &[(20, 20, 1)]), 12, &[(20, 20, 1), (30, 30, 1)]);
        assert_eq!(read(Some(&pre), &both), None);
        assert_eq!(read(None, &other), Some((vec![], vec![])));
        let mut lost = unit(side(&names), 11, &[(20, 20, 1), (30, 30, 1)]);
        lost.units.push(UnitAt { digest: d(12), ..lost.units[0] });
        assert_eq!(read(Some(&pre), &lost), Some((vec![], vec![])));
        let mut derived = finding(FindingKind::DerivedChanged, Some(d(5)));
        derived.name = "n".into();
        let found = [changed(1, 10, 11), derived.clone(), derived];
        assert_eq!(derived_changed(&found), [d(5)]);
    }

    // §6.1 "Other findings": removed and added take the unit's first mark
    // and the empty site; a changed finding with `pre` absent takes both
    // first marks of the smallest digest; a changed finding of §4 step 4
    // (declared on one side, derived on the other) takes both first marks,
    // `what` empty; an indeterminate one the first mark of the
    // indeterminate unit with the walk's cause; a unit without a trace
    // gives no location.
    #[test]
    fn s6_1_other_findings() {
        let unit = |s: Side, key: u8, digest: u8, class: GroupClass, line: u64| {
            with_unit(
                s,
                key,
                digest,
                class,
                &[digest, 1, 2],
                vec![mark(0, "function", line), mark(1, "CallExpr", line + 1)],
                vec![],
            )
        };
        let pre = unit(side(&[]), 1, 10, GroupClass::Declared, 5);
        let pre = unit(pre, 2, 12, GroupClass::Declared, 7);
        let pre = unit(pre, 2, 11, GroupClass::Declared, 9);
        let post = unit(side(&[]), 3, 13, GroupClass::Declared, 20);
        let post = unit(post, 2, 14, GroupClass::Declared, 30);
        let post = unit(post, 4, 15, GroupClass::Derived, 40);
        let pre = unit(pre, 4, 16, GroupClass::Declared, 50);

        let mut f = vec![
            finding(FindingKind::Removed, Some(d(1))),
            finding(FindingKind::Added, Some(d(3))),
            Finding { post: Some(d(14)), ..finding(FindingKind::Changed, Some(d(2))) },
            changed(4, 16, 15),
        ];
        fill(&mut f, 4, Some(&pre), &post);
        let at = |w: &Option<Where>| {
            let w = w.clone().expect("a location");
            ((w.pre.node, w.pre.line, w.pre.what), (w.post.node, w.post.line, w.post.what))
        };
        let first = |l: u64| ("function".to_owned(), l, String::new());
        let empty = (String::new(), 0, String::new());
        assert_eq!(at(&f[0].location), (first(5), empty.clone()));
        assert_eq!(at(&f[1].location), (empty.clone(), first(20)));
        assert_eq!(at(&f[2].location), (first(9), first(30)), "the smallest digest");
        assert_eq!(at(&f[3].location), (first(50), first(40)), "step 4: first marks");
        assert_eq!(f[1].location.clone().unwrap().pre, Site::default());

        // Indeterminate: the pre side has an indeterminate unit, the post
        // side none.
        let mut pre_i = unit(side(&[]), 6, 17, GroupClass::Declared, 60);
        pre_i.units[0].indeterminate = true;
        pre_i.causes = vec![(d(6), "unsupported ExprKind/CXXReflectExpr".to_owned())];
        let post_i = unit(side(&[]), 6, 18, GroupClass::Declared, 70);
        let mut g = vec![finding(FindingKind::Indeterminate, Some(d(6)))];
        fill(&mut g, 1, Some(&pre_i), &post_i);
        let w = g[0].location.clone().expect("a location");
        assert_eq!(
            (w.pre.node.as_str(), w.pre.line, w.pre.what.as_str()),
            ("function", 60, "unsupported ExprKind/CXXReflectExpr")
        );
        assert_eq!(w.post, Site::default());

        // A unit without a trace: no location.
        let mut bare = side(&[]);
        bare.units.push(UnitAt {
            key: d(1),
            digest: d(10),
            class: GroupClass::Declared,
            indeterminate: false,
        });
        let mut h = vec![finding(FindingKind::Removed, Some(d(1)))];
        fill(&mut h, 1, Some(&bare), &post);
        assert!(h[0].location.is_none());
        let mut h = vec![changed(1, 10, 11)];
        fill(&mut h, 1, Some(&bare), &unit(side(&[]), 1, 11, GroupClass::Declared, 1));
        assert!(h[0].location.is_none());
    }

    // §4 step 5 "Blame" (WP-287): `traced` is `wanted` over the first
    // `limit` findings, and the keys of the first `BLAME_KEYS` pair
    // findings among all of them; with `locate` 0, nothing.
    #[test]
    fn wp287_traced_adds_the_pair_findings() {
        let mut f = vec![finding(FindingKind::Added, Some(d(9))), changed(7, 1, 2)];
        f.push(Finding { post: None, ..changed(8, 1, 2) });
        f.push(finding(FindingKind::Removed, Some(d(6))));
        f.push(Finding { kind: FindingKind::DerivedChanged, ..changed(5, 1, 2) });
        assert_eq!(traced(&f, 1, 1), [d(5), d(7), d(9)], "beyond limit and locate");
        assert_eq!(traced(&f, 99, 99), [d(5), d(6), d(7), d(8), d(9)]);
        assert!(traced(&f, 99, 0).is_empty());
        let many: Vec<Finding> = (0..=255u8).chain([0; 10]).map(|k| changed(k, 1, 2)).collect();
        assert_eq!(traced(&many, 1, 1).len(), BLAME_KEYS);
        // A key past the first `BLAME_KEYS` pair findings is not traced.
        let mut past: Vec<Finding> =
            (0..BLAME_KEYS).map(|k| changed(u8::try_from(k % 200).unwrap(), 1, 2)).collect();
        past.push(changed(250, 1, 2));
        assert!(!traced(&past, 1, 1).contains(&d(250)));
    }

    /// A pair of sides with one unit of key 1 each, `class_pre` and
    /// `class_post`, streams differing at offset `at`, the pre side's
    /// trace with `sections`.
    fn pair(
        at: usize,
        sections: Vec<(&'static str, u64)>,
        class_pre: GroupClass,
        class_post: GroupClass,
    ) -> (Side, Side) {
        let a = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let mut b = a;
        b[at] = 99;
        let marks = || vec![mark(0, "class", 1), mark(3, "CallExpr", 2), mark(6, "ReturnStmt", 3)];
        let mut pre = with_unit(side(&[]), 1, 10, class_pre, &a, marks(), vec![]);
        pre.traces[0].sections = sections;
        let post = with_unit(side(&[]), 1, 11, class_post, &b, marks(), vec![]);
        (pre, post)
    }

    // §4 step 5 "Blame": the field of a pair is the pre-image trace's last
    // mark at or before the first difference, or, when the unit has
    // sections, the last section at or before it (a section or mark at the
    // offset itself counts); a one-sided or many-unit difference has none;
    // a missing trace is `untraced`; §4 step 4 is `declared_and_derived`.
    #[test]
    fn wp287_field_is_the_mark_or_section_of_the_first_difference() {
        use GroupClass::{Declared, Derived};
        let f = changed(1, 10, 11);
        for (at, node) in
            [(0, "class"), (2, "class"), (3, "CallExpr"), (5, "CallExpr"), (7, "ReturnStmt")]
        {
            let (pre, post) = pair(at, vec![], Declared, Declared);
            assert_eq!(field(&f, Some(&pre), Some(&post)), node, "byte {at}");
        }
        let sections = vec![("head", 1), ("slots", 2), ("rows", 4), ("edges", 7)];
        for (at, label) in
            [(0, "class"), (1, "head"), (2, "slots"), (3, "slots"), (6, "rows"), (7, "edges")]
        {
            let (pre, post) = pair(at, sections.clone(), Derived, Derived);
            let g = Finding { kind: FindingKind::DerivedChanged, ..f.clone() };
            assert_eq!(field(&g, Some(&pre), Some(&post)), label, "byte {at}");
        }
        let (pre, post) = pair(5, vec![], Declared, Derived);
        assert_eq!(field(&f, Some(&pre), Some(&post)), DECLARED_AND_DERIVED);
        let (pre, post) = pair(5, vec![], Declared, Declared);
        assert_eq!(field(&f, None, Some(&post)), UNTRACED);
        assert_eq!(field(&f, Some(&pre), None), UNTRACED);
        assert_eq!(field(&f, Some(&side(&[])), Some(&post)), UNTRACED);
        assert_eq!(field(&changed(1, 10, 12), Some(&pre), Some(&post)), UNTRACED);
        assert_eq!(field(&Finding { pre: None, ..f.clone() }, Some(&pre), Some(&post)), NO_PAIR);
        for kind in [FindingKind::Removed, FindingKind::Added, FindingKind::DerivedOnlyPre] {
            let g = Finding { kind, ..f.clone() };
            assert_eq!(field(&g, Some(&pre), Some(&post)), NO_PAIR, "{kind:?}");
        }
    }
}
