//! The lines of `spec/edits.md` §10.5 that describe a result: the summary
//! (`verify:` to `state`) and the `finding`, `stale`, `spelling` and
//! `residue` details. Every write ignores its error (`crate::commands`).
//! The records hold everything; the lines are bounded (64 `finding`
//! groups, [`DETAIL_MAX`] lines of each other kind, each cut announced).

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::Path;

use slip_exec::store::Store;
use slip_model::declared::Declared;
use slip_model::editset::EditSet;
use slip_model::json::Value;
use slip_model::result::{Category, Residue, State, TransformResult, residue_reasons};
use slip_model::{Digest, Overlay, Plan};
use slip_verify::run::Report;

use super::lines::{
    edit_set_exempt_details, edit_set_head_details, printable, shown_path, write_capped,
};
use super::store::PreImage;

/// The most `finding` groups printed (§10.5).
pub const FINDING_GROUPS_MAX: usize = 64;

/// The summary lines from `verify:` to `state` (§10.5). `scanned`: the scan
/// step ran (a rename's run that was not cut short); the `verify:`,
/// `agreement:` and `spellings:` lines are those of a verify phase that
/// finished (a verdict).
///
/// `report`, the verify phase's, gives the `tier` line after the
/// `verify:` line (`spec/verify.md` §7.4, WP-284), the `not accepted:`
/// line after it when an observer has a consequence, and the `note:
/// stringised argument changed` lines after the `identical:` line
/// (WP-285): the result does not record them (limit L9).
pub fn result_summary(
    result_id: Digest,
    result: &TransformResult,
    report: Option<&Report>,
    scanned: bool,
    out: &mut dyn Write,
) {
    if result.verdict.is_some() {
        let t = &result.tally;
        let _ = writeln!(
            out,
            "verify: verified {}, unchanged {}, mismatch {}, not_parsed {}, unverifiable {}, \
             never_parsed {}, failed {}",
            t.verified,
            t.unchanged,
            t.mismatch,
            t.not_parsed,
            t.unverifiable,
            t.never_parsed,
            t.failed
        );
        if let Some(r) = report {
            let acceptance = r.acceptance();
            let _ = writeln!(out, "{}", acceptance.tier_line());
            let mut records = String::new();
            r.decided_by_records_text(&mut records);
            let _ = out.write_all(records.as_bytes());
            if let Some(line) = acceptance.consequence_line() {
                let _ = writeln!(out, "{line}");
            }
        }
        let _ = writeln!(
            out,
            "agreement: stale {}, unused rules {}",
            result.agreement.len(),
            result.unused.len()
        );
        if let Some(r) = report {
            let _ = out.write_all(r.identical_lines().as_bytes());
            // WP-285: every changed string literal step 2r accepted.
            let _ = out.write_all(r.strings_lines().as_bytes());
            if let Some(o) = r.ownership()
                && (o.total_conflicts > 0 || o.total_unkeyable > 0)
            {
                let _ = writeln!(
                    out,
                    "ownership: conflicts {}, unkeyable {} (folded {} observer(s))",
                    o.total_conflicts, o.total_unkeyable, o.folded_observers
                );
            }
            let pending = r.ownership_pending().count();
            if pending > 0 {
                let _ = writeln!(out, "ownership pending: {pending} observer(s)");
            }
        }
        let _ = writeln!(
            out,
            "spellings: passed {}, failed {}",
            result.spellings.passed,
            result.spellings.failed.len()
        );
    }
    if scanned {
        let n = |c: Category| result.residue.iter().filter(|r| r.category == c).count();
        // WP-294: the dependent tokens no observer instantiates, a label.
        let labels = result.residue.iter().filter(|r| r.is_label()).count() - n(Category::Mention);
        let not_instantiated =
            if labels == 0 { String::new() } else { format!(" (not_instantiated {labels})") };
        let _ = writeln!(
            out,
            "residue: dependent {}{not_instantiated}, not_compiled {}, not_planned {}; mentions {}",
            n(Category::Dependent),
            n(Category::NotCompiled),
            n(Category::NotPlanned),
            n(Category::Mention)
        );
    }
    let _ = writeln!(out, "result {result_id}");
    let _ = writeln!(out, "state {}", result.state.name());
}

/// Causes why `state` did not permit `--write` or `--patch` (WP-180 re-check e,
/// N-E2; N-F4): names the concrete counts/reasons on stderr alongside the state
/// name. `extra_pending` supplies the pending observer count when no in-memory
/// [`Report`] is available (as in `slip apply`).
pub fn not_permitted_causes(
    state: State,
    result: &TransformResult,
    report: Option<&Report>,
    extra_pending: usize,
    allow: slip_verify::conclude::Allow,
) -> Vec<String> {
    use slip_model::result::State;
    let t = &result.tally;
    let mut causes = Vec::new();
    match state {
        State::NotVerified => {
            if t.mismatch > 0 {
                causes.push(format!("mismatch {}", t.mismatch));
            }
            if t.not_parsed > 0 {
                causes.push(format!("not_parsed {}", t.not_parsed));
            }
            if !result.agreement.is_empty() {
                causes.push(format!("stale {}", result.agreement.len()));
            }
            if !result.spellings.failed.is_empty() {
                causes.push(format!("spellings failed {}", result.spellings.failed.len()));
            }
            if !result.tokens.failed.is_empty() {
                causes.push(format!("tokens failed {}", result.tokens.failed.len()));
            }
            if let Some(r) = report {
                if let Some(o) = r.ownership() {
                    if o.total_conflicts > 0 {
                        causes.push(format!("ownership conflicts {}", o.total_conflicts));
                    }
                    if o.total_unkeyable > 0 {
                        causes.push(format!("ownership unkeyable {}", o.total_unkeyable));
                    }
                }
                let pending = r.ownership_pending().count();
                if pending > 0 {
                    causes.push(format!("ownership pending {pending}"));
                }
            } else if extra_pending > 0 {
                causes.push(format!("ownership pending {extra_pending}"));
            } else if causes.is_empty() {
                causes.push("ownership check".to_owned());
            }
        }
        State::Incomplete => {
            if t.unverifiable > 0 {
                causes.push(format!("unverifiable {}", t.unverifiable));
            }
            if t.never_parsed > 0 {
                causes.push(format!("never_parsed {}", t.never_parsed));
            }
            if t.failed > 0 {
                causes.push(format!("failed {}", t.failed));
            }
            if t.unparsed > 0 && !result.allow_unparsed {
                causes.push(format!("unparsed {}", t.unparsed));
            }
            if t.failed_runs > 0 {
                causes.push(format!("failed_runs {}", t.failed_runs));
            }
            if result.verdict.is_none() && causes.is_empty() {
                causes.push("verify incomplete".to_owned());
            }
        }
        State::VerifiedWithResidue | State::VerifiedByOutcome => {
            let residue = result.residue.iter().filter(|r| !r.is_label()).count();
            if residue > 0 && !allow.residue {
                causes.push(format!("residue {residue}"));
            }
            if result.partial && !allow.partial {
                causes.push("partial selection".to_owned());
            }
            if t.error_reports > 0 && !allow.errors {
                causes.push(format!("error_reports {}", t.error_reports));
            }
        }
        State::Verified => {
            if result.partial && !allow.partial {
                causes.push("partial selection".to_owned());
            }
            if t.error_reports > 0 && !allow.errors {
                causes.push(format!("error_reports {}", t.error_reports));
            }
        }
        State::Refused => {
            causes.push("edit set refused".to_owned());
        }
    }
    causes
}

/// Formats the stderr refusal line when `apply_result` returns
/// `Applied::NotPermitted` (WP-180 re-check e, N-E2; N-F4).
pub fn not_permitted_message(
    result_id: Digest,
    state: State,
    asked: &str,
    result: &TransformResult,
    report: Option<&Report>,
    extra_pending: usize,
    allow: slip_verify::conclude::Allow,
) -> String {
    let causes = not_permitted_causes(state, result, report, extra_pending, allow);
    if causes.is_empty() {
        format!(
            "slip: result {result_id}: its state `{}` does not permit `{asked}` with the options \
             given; nothing was written",
            state.name()
        )
    } else {
        format!(
            "slip: result {result_id}: its state `{}` ({}) does not permit `{asked}` with the \
             options given; nothing was written",
            state.name(),
            causes.join(", ")
        )
    }
}

/// What [`details`] prints from.
#[derive(Debug, Clone, Copy)]
pub struct Details<'a> {
    pub store: &'a Store,
    pub plan: &'a Plan,
    pub set: &'a EditSet,
    pub set_record: &'a Path,
    /// The files as they were before a write.
    pub files: &'a PreImage,
    pub declared: Option<&'a Declared>,
    pub result: &'a TransformResult,
    pub result_record: &'a Path,
    pub overlay: Option<&'a Overlay>,
    /// The verify phase's report, if it finished.
    pub report: Option<&'a Report>,
    /// `--report <file>`, named when the `finding` lines are cut.
    pub report_file: Option<&'a Path>,
    /// A canonical directory (`--relative-to`).
    pub relative_to: Option<&'a [u8]>,
    /// The run is over every build there is (`spec/edits.md` §8.4, WP-947):
    /// the places no observer judged are listed first, in one list.
    pub listed: bool,
    /// The scan step ran.
    pub scanned: bool,
}

/// What the run did and what it left (`spec/edits.md` §8.4, §10.5; WP-947):
/// `renamed <n> places; <m> written unjudged; <k> left`, then a line for
/// each place not judged. `n` is the judged edits, `k` every residue that is
/// neither a label nor edited.
fn listed(d: &Details<'_>, out: &mut dyn Write) {
    let judged = d.set.edits.iter().filter(|e| !e.is_unjudged()).count();
    let places: Vec<&Residue> = d.result.residue.iter().filter(|r| !r.is_label()).collect();
    let is_written = |r: &Residue| {
        r.category == Category::NotCompiled && r.reasons & residue_reasons::UNJUDGED != 0
    };
    let written = places.iter().filter(|r| is_written(r)).count();
    let _ = writeln!(
        out,
        "renamed {judged} places; {written} written unjudged; {} left",
        places.len() - written
    );
    let lines = places.iter().map(|r| {
        let mut line = b"place ".to_vec();
        line.extend_from_slice(shown_path(&r.file, d.relative_to));
        let what = if is_written(r) { "not judged, compiled in no build" } else { "left" };
        line.extend_from_slice(
            format!(":{}:{}: {}, {what}", r.line, r.column, class_name(r)).as_bytes(),
        );
        line
    });
    write_capped("place", lines, d.result_record, out);
}

/// The class of a place in its line: its category, or what the readers'
/// records say of a `not_compiled` one.
fn class_name(r: &Residue) -> &'static str {
    match r.category {
        Category::NotCompiled if r.reasons & residue_reasons::MADE_OPERAND != 0 => "made_operand",
        Category::NotCompiled if r.reasons & residue_reasons::DROPPED_ARGUMENT != 0 => {
            "dropped_argument"
        }
        Category::NotCompiled if r.reasons & residue_reasons::RECEIVED != 0 => "received",
        Category::NotCompiled if r.reasons & residue_reasons::OTHER != 0 => "other",
        Category::NotCompiled => "not_classified",
        c => c.name(),
    }
}

/// The detail lines of §10.5 in its order: `refusal`, `report`, `failed
/// run` (the edit set's), `finding`, `stale`, `spelling`, `exempt`, the
/// `instances:` heading and `instance` lines (the edit set's), `residue`.
pub fn details(d: &Details<'_>, out: &mut dyn Write) {
    let rel = d.relative_to;
    // Without a scan (a refused set, a run cut short) nothing is known to
    // be left: `state` says so.
    let listed_first = d.listed && d.scanned;
    if listed_first {
        listed(d, out);
    }
    edit_set_head_details(d.set, d.plan, rel, d.files, d.set_record, out);
    let pasted = d.set.edits.iter().filter(|e| e.is_pasted()).count();
    if pasted > 0 && matches!(d.result.state, State::NotVerified | State::Incomplete) {
        let _ = writeln!(
            out,
            "pasted arguments: {pasted} edited argument(s) are also pasted by a macro; the \
             `report note` at each names the macro and the made token"
        );
    }
    if let Some(r) = d.report {
        findings(r, rel, d.report_file, out);
        if let Some(o) = r.ownership()
            && (o.total_conflicts > 0 || o.total_unkeyable > 0)
        {
            let _ = out.write_all(r.ownership_lines().as_bytes());
        }
        // WP-180 fix round 4 (MF-D1): the observers whose walk dropped a
        // skipped-group finding (section 44), each of which makes the
        // result not verified.
        let mut pending = String::new();
        r.ownership_pending_text(&mut pending);
        let _ = out.write_all(pending.as_bytes());
        // WP-180 limit (iii) option (c): informational count and per-site
        // notes of command-line-hidden read-only skipped groups (section 47).
        let mut cmdline = String::new();
        r.cmdline_skipped_text(&mut cmdline);
        let _ = out.write_all(cmdline.as_bytes());
        let mut cuts = String::new();
        r.read_only_cuts_text(&mut cuts);
        let _ = out.write_all(cuts.as_bytes());
        // WP-294: the cover check of the dependent tokens compared mapped.
        let mut cover = String::new();
        r.token_cover_text(&mut cover);
        let _ = out.write_all(cover.as_bytes());
        let mut one_sided = String::new();
        r.one_sided_derived_text(&mut one_sided);
        let _ = out.write_all(one_sided.as_bytes());
        // WP-948: why the records of the front end did not decide a reader.
        let mut fresh = String::new();
        r.fresh_name_text(&mut fresh);
        let _ = out.write_all(fresh.as_bytes());
    }
    let mains: HashMap<Digest, &[u8]> =
        d.plan.observers.iter().map(|o| (o.id, o.main.path.as_slice())).collect();
    let rules = d.declared.map_or(&[][..], |x| x.rules().rules());
    let stale = d.result.agreement.iter().map(|s| {
        let rule = usize::try_from(s.rule).ok().and_then(|i| rules.get(i));
        let display = rule
            .and_then(|r| d.set.subjects.iter().find(|x| x.rule.as_ref() == Some(r)))
            .map_or_else(|| format!("rule {}", s.rule), |x| printable(x.display.as_bytes()));
        let mut line =
            format!("stale {display}: still declared under its old name in ").into_bytes();
        match mains.get(&s.observer) {
            Some(m) => line.extend_from_slice(shown_path(m, rel)),
            None => line.extend_from_slice(s.observer.to_string().as_bytes()),
        }
        line
    });
    write_capped("stale", stale, d.result_record, out);
    if let Some(o) = d.overlay {
        let mut posts = PostLines { store: d.store, overlay: o, newlines: HashMap::new() };
        let spellings = d.result.spellings.failed.iter().map(|f| {
            let ob = usize::try_from(f.obligation).ok().and_then(|i| o.spellings.get(i));
            let mut line = format!("spelling {}: ", f.why.name()).into_bytes();
            if let Some(ob) = ob {
                line.extend_from_slice(&posts.place(ob.file, ob.lo, rel));
                let key = ob.key.to_string();
                line.extend_from_slice(format!(": meant {}", &key[..16]).as_bytes());
            }
            if !f.name.is_empty() {
                line.extend_from_slice(
                    format!(", found {}", printable(f.name.as_bytes())).as_bytes(),
                );
            } else if let Some(k) = f.found {
                line.extend_from_slice(format!(", found {}", &k.to_string()[..16]).as_bytes());
            }
            line.extend_from_slice(format!(" ({} observer(s))", f.observers).as_bytes());
            line
        });
        write_capped("spelling", spellings, d.result_record, out);
    }
    edit_set_exempt_details(d.set, d.plan, rel, d.files, d.set_record, out);
    let residue: Vec<&Residue> =
        d.result.residue.iter().filter(|r| !listed_first || r.is_label()).collect();
    let residue = residue.into_iter().map(|r| {
        let mut line = format!("residue {}: ", r.category.name()).into_bytes();
        line.extend_from_slice(shown_path(&r.file, rel));
        line.extend_from_slice(format!(":{}:{}", r.line, r.column).as_bytes());
        if r.is_label() && r.category != Category::Mention {
            line.extend_from_slice(b" (not_instantiated)");
        }
        line
    });
    write_capped("residue", residue, d.result_record, out);
    if let Some(r) = d.report {
        let at_residue = not_parsed_at_residue_lines(r, &d.result.residue, d.overlay, d.store, rel);
        write_capped("not_parsed at residue", at_residue.into_iter(), d.result_record, out);
    }
}

/// 1-based `(line, column)` of byte offset `lo` in a file whose `\n` offsets
/// are `nl`.
fn offset_line_col(nl: &[u64], lo: u64) -> (u64, u64) {
    let before = nl.partition_point(|&n| n < lo);
    let start = if before == 0 { 0 } else { nl[before - 1] + 1 };
    ((before + 1) as u64, lo - start + 1)
}

#[derive(Clone, Copy)]
struct ResidueToken {
    post_lo: u64,
    post_hi: u64,
    line: u64,
    col: u64,
    category: Category,
}

/// For `not_parsed` observers whose first error position (from Kiln's
/// structured diagnostic point) lands on a token the run listed as `dependent`
/// or `not_compiled` residue, formats one line per site (`spec/edits.md`
/// §10.5).
fn not_parsed_at_residue_lines(
    report: &Report,
    residue: &[Residue],
    overlay: Option<&Overlay>,
    store: &Store,
    rel: Option<&[u8]>,
) -> Vec<Vec<u8>> {
    let errors: Vec<(u64, &[u8], u64)> = report.not_parsed_first_errors().collect();
    if errors.is_empty() {
        return Vec::new();
    }
    let relevant: Vec<&Residue> = residue
        .iter()
        .filter(|r| matches!(r.category, Category::Dependent | Category::NotCompiled))
        .collect();
    if relevant.is_empty() {
        return Vec::new();
    }

    // Index residue tokens by file and post-image byte span `[post_lo, post_hi)`
    // so shifted byte offsets in edited files match Kiln's post-image caret
    // offset directly without text parsing or path re-resolution.
    let overlay_by_path: HashMap<&[u8], usize> = overlay
        .map(|o| o.files.iter().enumerate().map(|(i, f)| (f.path.as_slice(), i)).collect())
        .unwrap_or_default();
    let mut posts = overlay.map(|o| PostLines { store, overlay: o, newlines: HashMap::new() });
    let mut by_file: HashMap<&[u8], Vec<ResidueToken>> = HashMap::new();
    for r in &relevant {
        let (post_lo, post_hi, line, col) = if let (Some(o), Some(posts)) =
            (overlay, posts.as_mut())
            && let Some(&fi) = overlay_by_path.get(r.file.as_slice())
        {
            let Some((post_lo, post_hi)) = o.files[fi].kept_post_range(r.lo, r.hi) else {
                continue;
            };
            if post_lo > o.files[fi].post.size {
                continue;
            }
            let (line, col) = posts
                .newlines_of(fi as u64)
                .map_or((r.line, r.column), |nl| offset_line_col(nl, post_lo));
            (post_lo, post_hi.max(post_lo + 1), line, col)
        } else {
            (r.lo, r.hi.max(r.lo + 1), r.line, r.column)
        };
        by_file.entry(r.file.as_slice()).or_default().push(ResidueToken {
            post_lo,
            post_hi,
            line,
            col,
            category: r.category,
        });
    }

    let mut counts: BTreeMap<(Vec<u8>, u64, u64), (Category, u64)> = BTreeMap::new();
    for (_pos, file, offset) in errors {
        let Some(tokens) = by_file.get(file) else { continue };
        if let Some(&tok) = tokens.iter().find(|t| offset >= t.post_lo && offset < t.post_hi) {
            counts
                .entry((file.to_vec(), tok.line, tok.col))
                .and_modify(|(_, n)| *n += 1)
                .or_insert((tok.category, 1));
        }
    }

    counts
        .into_iter()
        .map(|((file, line, col), (category, n))| {
            let option = match category {
                Category::Dependent => "--dependent offer",
                Category::NotCompiled => "--db",
                Category::NotPlanned | Category::Mention => unreachable!(),
            };
            let mut out = format!("not_parsed at residue {}: ", category.name()).into_bytes();
            out.extend_from_slice(shown_path(&file, rel));
            out.extend_from_slice(format!(":{line}:{col} ({n} command(s); {option})").as_bytes());
            out
        })
        .collect()
}

/// Line and column of an offset of an overlay file's post-image, from its
/// blob, read once per file.
struct PostLines<'a> {
    store: &'a Store,
    overlay: &'a Overlay,
    newlines: HashMap<u64, Option<Vec<u64>>>,
}

impl PostLines<'_> {
    fn newlines_of(&mut self, file: u64) -> Option<&[u64]> {
        let f = usize::try_from(file).ok().and_then(|i| self.overlay.files.get(i))?;
        let store = self.store;
        self.newlines
            .entry(file)
            .or_insert_with(|| {
                let bytes = store.read_blob(&f.post.content).ok()??;
                Some(newlines(&bytes))
            })
            .as_deref()
    }

    fn place(&mut self, file: u64, lo: u64, rel: Option<&[u8]>) -> Vec<u8> {
        let Some(f) = usize::try_from(file).ok().and_then(|i| self.overlay.files.get(i)) else {
            return format!("<file {file}>:@{lo}").into_bytes();
        };
        let path = f.path.clone();
        let size = f.post.size;
        let nl = self.newlines_of(file);
        let mut out = shown_path(&path, rel).to_vec();
        out.extend_from_slice(&line_column(nl, lo, size));
        out
    }
}

/// The offsets of the `\n` bytes of `bytes`.
pub(crate) fn newlines(bytes: &[u8]) -> Vec<u64> {
    bytes.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(i, _)| i as u64).collect()
}

/// `:<line>:<column>` (1-based, the column in bytes) of offset `lo` of a
/// file of `size` bytes whose `\n` offsets are `nl`; `:@<lo>` when the
/// file could not be read.
fn line_column(nl: Option<&[u64]>, lo: u64, size: u64) -> Vec<u8> {
    match nl {
        Some(nl) if lo <= size => {
            let before = nl.partition_point(|&n| n < lo);
            let start = if before == 0 { 0 } else { nl[before - 1] + 1 };
            format!(":{}:{}", before + 1, lo - start + 1).into_bytes()
        }
        _ => format!(":@{lo}").into_bytes(),
    }
}

/// The bytes of a path in the report's JSON: a string, or `{"hex": …}`.
fn json_bytes(v: Option<&Value>) -> Vec<u8> {
    match v {
        Some(Value::Str(s)) => s.as_bytes().to_vec(),
        Some(o @ Value::Object(_)) => {
            let hex = o.get("hex").and_then(Value::as_str).unwrap_or("");
            (0..hex.len() / 2)
                .filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The `finding` lines: the report's groups (`spec/verify.md` §7.1), at
/// most [`FINDING_GROUPS_MAX`]; the place is the pre-image's, else the
/// post-image's, when the finding has one.
fn findings(report: &Report, rel: Option<&[u8]>, file: Option<&Path>, out: &mut dyn Write) {
    let json = report.to_json();
    // An invalid place can leave no concrete mismatch to carry the
    // reason, including when the only findings would be waived.
    let invalid = json
        .get("not_verified")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter(|n| n.get("message").and_then(Value::as_str) == Some("unmappable_place"))
        .count();
    if invalid > 0 {
        let _ = writeln!(out, "declared site refused unmappable_place: {invalid} observer(s)");
    }
    let groups =
        json.get("findings").and_then(|f| f.get("groups")).and_then(Value::as_array).unwrap_or(&[]);
    for g in groups.iter().take(FINDING_GROUPS_MAX) {
        let text = |k: &str| g.get(k).and_then(Value::as_str).unwrap_or("");
        let n = g.get("observers").and_then(Value::as_u64).unwrap_or(0);
        let mut line = format!(
            "finding {} {}: {n} observer(s), first ",
            text("kind"),
            printable(text("name").as_bytes())
        )
        .into_bytes();
        line.extend_from_slice(shown_path(&json_bytes(g.get("first")), rel));
        let site = ["pre", "post"].into_iter().find_map(|side| {
            let s = g.get("where")?.get(side)?;
            let l = s.get("line")?.as_u64().filter(|&l| l > 0)?;
            Some((json_bytes(s.get("file")), l, s.get("column")?.as_u64()?))
        });
        if let Some((path, l, c)) = site {
            line.extend_from_slice(b": ");
            line.extend_from_slice(shown_path(&path, rel));
            line.extend_from_slice(format!(":{l}:{c}").as_bytes());
        }
        if let Some(what) = g
            .get("where")
            .and_then(|w| w.get("pre"))
            .and_then(|p| p.get("what"))
            .and_then(Value::as_str)
            && what.starts_with("declared site refused")
        {
            line.extend_from_slice(b" ");
            line.extend_from_slice(printable(what.as_bytes()).as_bytes());
        }
        let _ = out.write_all(&line);
        let _ = out.write_all(b"\n");
    }
    if groups.len() > FINDING_GROUPS_MAX {
        let _ = write!(out, "finding: {} more (", groups.len() - FINDING_GROUPS_MAX);
        match file {
            Some(f) => {
                let _ = write!(out, "the report {}", f.display());
            }
            None => {
                let _ = write!(out, "--report <file> writes them all");
            }
        }
        let _ = writeln!(out, ")");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_and_column() {
        let nl = newlines(b"ab\ncd\n\nx");
        assert_eq!(line_column(Some(&nl), 0, 8), b":1:1");
        assert_eq!(line_column(Some(&nl), 4, 8), b":2:2");
        assert_eq!(line_column(Some(&nl), 7, 8), b":4:1");
        assert_eq!(line_column(None, 7, 8), b":@7");
    }

    #[test]
    fn bytes_of_json() {
        assert_eq!(json_bytes(Some(&Value::Str("/a".into()))), b"/a");
        let hex = Value::Object(vec![("hex".into(), Value::Str("2fff".into()))]);
        assert_eq!(json_bytes(Some(&hex)), b"/\xff");
    }

    fn diagnosed_verify_shard(
        observer: Digest,
        binding: slip_model::Binding,
        inputs: Vec<slip_model::FileRef>,
    ) -> slip_model::Shard {
        slip_model::Shard {
            observer,
            phase: slip_model::Phase::Verify,
            round: 1,
            outcome: slip_model::Outcome {
                status: slip_model::Status::Diagnosed,
                errors: 1,
                warnings: 0,
                message: "ignored display text".to_owned(),
            },
            inputs: Some(inputs),
            counters: Vec::new(),
            digests: None,
            verdict: None,
            edits: None,
            binding: Some(binding),
            rule_use: None,
            spellings: None,
            names: None,
            negatives: None,
            found: None,
            surplus: None,
            existing_use: None,
            ownership: None,
            token_use: None,
            watched_rows: None,
            facts: None,
            consulted: None,
            relaxed: None,
            owned_lists: None,
            ownership_pending: None,
            pending_sites: None,
            differing_rows: None,
            outcome_digest: None,
            spelling_answers: None,
            symbols: None,
            pins: None,
            cmdline_skipped: None,
            read_only_cuts: None,
            made_by: None,
            token_homes: None,
            by_outcome: None,
            causes: None,
            blame: None,
            one_sided_derived: None,
            uncovered: None,
            fresh_name: None,
            fresh_names: None,
            line_edits: None,
            base_image: None,
        }
    }

    #[test]
    fn not_parsed_at_residue_reports_dependent_not_compiled_and_shifted_columns() {
        use slip_exec::store::{Access, Store};
        use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
        use slip_model::{Binding, DiagnosticPoint, FileRef, MigrationDiagnostic, Status};
        use slip_verify::run::{Header, MapShard};
        use std::os::unix::ffi::OsStrExt;

        let scratch =
            crate::case_scratch::Scratch::in_temp("slip-report-not-parsed-residue").unwrap();
        let dir = scratch.path();
        let store = Store::open(&dir.join("store"), Access::Exclusive).unwrap();

        // Include `:1:2: ` in a file name to prove matching never parses display text.
        let h_dep_bytes = dir.join("dep:1:2: .h").as_os_str().as_bytes().to_vec();
        let h_nc_bytes = dir.join("nc.h").as_os_str().as_bytes().to_vec();

        // Pre-image of dep.h had "void f(); void x() { f(); }\n" (28 bytes),
        // edited to "void long_name(); void x() { f(); }\n" (36 bytes): the
        // second `f` shifts from pre byte 21 (1:22) to post byte 29 (1:30).
        let post_bytes = b"void long_name(); void x() { f(); }\n";
        let post_digest = store.publish_blob(post_bytes).unwrap();
        let pre_digest = slip_model::hash::content_digest(b"void f(); void x() { f(); }\n");
        let nc_bytes = b"#if 0\nf();\n#endif\n";
        let nc_digest = slip_model::hash::content_digest(nc_bytes);
        let overlay = Overlay {
            edits: Digest([1; 32]),
            files: vec![OverlayFile {
                path: h_dep_bytes.clone(),
                pre: Content { size: 28, content: pre_digest },
                post: Content { size: post_bytes.len() as u64, content: post_digest },
                spans: vec![OverlaySpan { pre_lo: 5, pre_hi: 6, post_lo: 5, post_hi: 14 }],
            }],
            spellings: Vec::new(),
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };

        let declared = Declared::none();
        let header = Header {
            plan: Digest([9; 32]),
            round: 1,
            declared: Digest([2; 32]),
            rules: Digest([3; 32]),
            image: Vec::new(),
            limit: 64,
            locate: 0,
            plan_observers: 4,
            run: Vec::new(),
        };
        let binding = Binding { overlay: None, declared: Digest([2; 32]), pre: 0 };
        let map = MapShard::Read { status: Status::Ok, id: Digest([7; 32]) };
        let inputs = vec![
            FileRef {
                path: h_dep_bytes.clone(),
                size: post_bytes.len() as u64,
                content: post_digest,
            },
            FileRef { path: h_nc_bytes.clone(), size: nc_bytes.len() as u64, content: nc_digest },
        ];
        let mut report = Report::new(header, &declared);
        for (pos, input_idx, offset) in [(0u64, 0usize, 29u32), (1, 0, 29), (2, 1, 6), (3, 1, 0)] {
            let obs_id = Digest([(pos + 1) as u8; 32]);
            let main = format!("/src/u{}.cpp", pos + 1).into_bytes();
            let shard = diagnosed_verify_shard(obs_id, binding, inputs.clone());
            report.add_at(pos, &obs_id, &main, Some(&shard), Some(map));
            report.record_first_error_point(
                pos,
                &shard,
                &[MigrationDiagnostic {
                    primary: DiagnosticPoint { input: input_idx, offset },
                    candidates: Vec::new(),
                }],
            );
        }

        let mk_res = |category, file: Vec<u8>, lo, line, column| Residue {
            category,
            file,
            lo,
            hi: lo + 1,
            line,
            column,
            reasons: 0,
        };
        let residue = vec![
            mk_res(Category::Dependent, h_dep_bytes, 21, 1, 22),
            mk_res(Category::NotCompiled, h_nc_bytes.clone(), 6, 2, 1),
            mk_res(Category::Mention, h_nc_bytes, 0, 1, 1),
        ];

        let lines = not_parsed_at_residue_lines(
            &report,
            &residue,
            Some(&overlay),
            &store,
            Some(dir.as_os_str().as_bytes()),
        );
        let text: Vec<String> = lines.into_iter().map(|b| String::from_utf8(b).unwrap()).collect();
        assert_eq!(
            text,
            vec![
                "not_parsed at residue dependent: dep:1:2: .h:1:30 (2 command(s); --dependent offer)"
                    .to_owned(),
                "not_parsed at residue not_compiled: nc.h:2:1 (1 command(s); --db)".to_owned(),
            ]
        );
    }
}
