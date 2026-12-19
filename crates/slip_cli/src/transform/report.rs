//! The lines of `spec/edits.md` §10.5 that describe a result: the summary
//! (`verify:` to `state`) and the `finding`, `stale`, `spelling` and
//! `residue` details. Every write ignores its error (`crate::commands`).
//! The records hold everything; the lines are bounded (64 `finding`
//! groups, [`DETAIL_MAX`] lines of each other kind, each cut announced).

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use slip_exec::store::Store;
use slip_model::declared::Declared;
use slip_model::editset::EditSet;
use slip_model::json::Value;
use slip_model::result::{Category, Residue, TransformResult};
use slip_model::{Digest, Overlay, Plan};
use slip_verify::run::Report;

use super::lines::{
    edit_set_exempt_details, edit_set_head_details, printable, shown_path, write_capped,
};
use super::store::DiskFiles;

/// The most `finding` groups printed (§10.5).
pub const FINDING_GROUPS_MAX: usize = 64;

/// The summary lines from `verify:` to `state` (§10.5). `scanned`: the scan
/// step ran (a rename's run that was not cut short); the `verify:`,
/// `agreement:` and `spellings:` lines are those of a verify phase that
/// finished (a verdict).
///
/// `report`, the verify phase's, gives the `rebuilt`, `unused rebuilt`,
/// `rebuilt file` and `hint:` lines after the `agreement:` line (WP-118,
/// `spec/verify.md` §9.4): the result does not record them (limit L9).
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
        let _ = writeln!(
            out,
            "agreement: stale {}, unused rules {}",
            result.agreement.len(),
            result.unused.len()
        );
        if let Some(r) = report {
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
            let _ = out.write_all(r.rebuilt_lines().as_bytes());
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
        let _ = writeln!(
            out,
            "residue: dependent {}, not_compiled {}, not_planned {}; mentions {}",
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
    state: slip_model::result::State,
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
        State::VerifiedWithResidue => {
            let residue = result.residue.iter().filter(|r| r.category != Category::Mention).count();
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
    state: slip_model::result::State,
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
}

/// The detail lines of §10.5 in its order: `refusal`, `report`, `failed
/// run` (the edit set's), `finding`, `stale`, `spelling`, `exempt`, the
/// `instances:` heading and `instance` lines (the edit set's), `residue`.
pub fn details(d: &Details<'_>, out: &mut dyn Write) {
    let rel = d.relative_to;
    edit_set_head_details(d.set, d.plan, rel, &DiskFiles, d.set_record, out);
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
    edit_set_exempt_details(d.set, d.plan, rel, &DiskFiles, d.set_record, out);
    let residue = d.result.residue.iter().map(|r| {
        let mut line = format!("residue {}: ", r.category.name()).into_bytes();
        line.extend_from_slice(shown_path(&r.file, rel));
        line.extend_from_slice(format!(":{}:{}", r.line, r.column).as_bytes());
        line
    });
    write_capped("residue", residue, d.result_record, out);
    if let Some(r) = d.report {
        let at_residue =
            not_parsed_at_residue_lines(r, d.plan, &d.result.residue, d.overlay, d.store, rel);
        write_capped("not_parsed at residue", at_residue.into_iter(), d.result_record, out);
    }
}

/// Parses `<file>:<line>:<col>: ...` from the first line of a `not_parsed`
/// diagnostic message (`slip_kiln::parse`), returning `(file, line, col)` with
/// positive 1-based line and column numbers.
fn parse_first_error_pos(message: &str) -> Option<(&str, u64, u64)> {
    let first = message.lines().next()?;
    let mut start = 0;
    while let Some(rel) = first[start..].find(": ") {
        let end = start + rel;
        let loc = &first[..end];
        if let Some((rest, col_s)) = loc.rsplit_once(':')
            && let Some((file, line_s)) = rest.rsplit_once(':')
            && !file.is_empty()
            && let (Ok(line), Ok(col)) = (line_s.parse::<u64>(), col_s.parse::<u64>())
            && line > 0
            && col > 0
        {
            return Some((file, line, col));
        }
        start = end + 2;
    }
    None
}

/// Resolves a diagnostic file path against the observer's compilation
/// directory (if relative) and canonicalizes it when it exists on disk.
fn resolve_error_file(file: &str, directory: Option<&[u8]>) -> Vec<u8> {
    let p = Path::new(file);
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(dir) = directory.filter(|d| !d.is_empty()) {
        Path::new(OsStr::from_bytes(dir)).join(p)
    } else {
        p.to_path_buf()
    };
    let resolved = slip_spelling::real_path(&joined).unwrap_or(joined);
    resolved.as_os_str().as_bytes().to_vec()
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
    col: u64,
    len: u64,
    category: Category,
}

/// For `not_parsed` observers whose first error position lands on a token the
/// run listed as `dependent` or `not_compiled` residue, formats one line per
/// site (`spec/edits.md` §10.5).
fn not_parsed_at_residue_lines(
    report: &Report,
    plan: &Plan,
    residue: &[Residue],
    overlay: Option<&Overlay>,
    store: &Store,
    rel: Option<&[u8]>,
) -> Vec<Vec<u8>> {
    let errors: Vec<(u64, &str)> = report.not_parsed_messages().collect();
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

    // Index residue tokens by canonical file and post-image line so shifted
    // columns in edited files still match the post-image diagnostic position.
    let overlay_by_path: HashMap<&[u8], usize> = overlay
        .map(|o| o.files.iter().enumerate().map(|(i, f)| (f.path.as_slice(), i)).collect())
        .unwrap_or_default();
    let mut posts = overlay.map(|o| PostLines { store, overlay: o, newlines: HashMap::new() });
    let mut by_file_line: HashMap<(&[u8], u64), Vec<ResidueToken>> = HashMap::new();
    for r in &relevant {
        let len = r.hi.saturating_sub(r.lo).max(1);
        let (post_line, post_col) = if let (Some(o), Some(posts)) = (overlay, posts.as_mut())
            && let Some(&fi) = overlay_by_path.get(r.file.as_slice())
            && let Some((post_lo, _)) = o.files[fi].kept_post_range(r.lo, r.hi)
            && let Some(nl) = posts.newlines_of(fi as u64)
            && post_lo <= o.files[fi].post.size
        {
            offset_line_col(nl, post_lo)
        } else {
            (r.line, r.column)
        };
        by_file_line.entry((r.file.as_slice(), post_line)).or_default().push(ResidueToken {
            col: post_col,
            len,
            category: r.category,
        });
    }

    let mut counts: BTreeMap<(Vec<u8>, u64, u64), (Category, u64)> = BTreeMap::new();
    for (pos, msg) in errors {
        let Some((file, line, col)) = parse_first_error_pos(msg) else { continue };
        let dir = usize::try_from(pos)
            .ok()
            .and_then(|i| plan.observers.get(i))
            .map(|o| o.command.directory.as_slice());
        let canon = resolve_error_file(file, dir);
        let hits = by_file_line
            .get(&(canon.as_slice(), line))
            .or_else(|| by_file_line.get(&(file.as_bytes(), line)));
        let Some(tokens) = hits else { continue };
        if let Some(&tok) = tokens.iter().find(|t| col >= t.col && col < t.col + t.len) {
            let key_file = if by_file_line.contains_key(&(canon.as_slice(), line)) {
                canon
            } else {
                file.as_bytes().to_vec()
            };
            counts
                .entry((key_file, line, tok.col))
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

    #[test]
    fn parse_first_error_pos_reads_first_line_location() {
        assert_eq!(
            parse_first_error_pos(
                "/src/set.h:12:34: use of undeclared identifier 'f'\nsecond line"
            ),
            Some(("/src/set.h", 12, 34))
        );
        assert_eq!(parse_first_error_pos("rel/h.h:1:1: err"), Some(("rel/h.h", 1, 1)));
        assert_eq!(parse_first_error_pos("/src/set.h:0:1: bad line"), None);
        assert_eq!(parse_first_error_pos("/src/set.h:1:0: bad col"), None);
        assert_eq!(parse_first_error_pos("plain error without location"), None);
    }

    fn diagnosed_verify_shard(
        observer: Digest,
        binding: slip_model::Binding,
        message: String,
    ) -> slip_model::Shard {
        slip_model::Shard {
            observer,
            phase: slip_model::Phase::Verify,
            round: 1,
            outcome: slip_model::Outcome {
                status: slip_model::Status::Diagnosed,
                errors: 1,
                warnings: 0,
                message,
            },
            inputs: None,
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
            rebuilt_use: None,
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
            pins: None,
            cmdline_skipped: None,
            read_only_cuts: None,
            made_by: None,
            by_outcome: None,
        }
    }

    fn test_plan_for_dir(dir: &Path, count: u8) -> Plan {
        use slip_model::{Command, FileRef, Language, Observer, Origin};
        let observers = (1..=count)
            .map(|tag| Observer {
                id: Digest([tag; 32]),
                main: FileRef {
                    path: format!("/src/u{tag}.cpp").into_bytes(),
                    size: 0,
                    content: Digest([tag; 32]),
                },
                language: Language::Cxx,
                command: Command {
                    directory: dir.as_os_str().as_bytes().to_vec(),
                    argv: vec![b"clang++".to_vec()],
                    env: Vec::new(),
                },
                cost_hint: 0,
                origins: vec![Origin { configuration: 0, entry: u64::from(tag) }],
            })
            .collect();
        Plan {
            tool_slip: "0".to_owned(),
            tool_kiln: "0".to_owned(),
            closed_world: false,
            configurations: Vec::new(),
            observers,
            excluded: Vec::new(),
        }
    }

    #[test]
    fn not_parsed_at_residue_reports_dependent_not_compiled_and_shifted_columns() {
        use slip_exec::store::{Access, Store};
        use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
        use slip_model::{Binding, Status};
        use slip_verify::run::{Header, MapShard};

        let scratch =
            crate::case_scratch::Scratch::in_temp("slip-report-not-parsed-residue").unwrap();
        let dir = scratch.path();
        let store = Store::open(&dir.join("store"), Access::Exclusive).unwrap();

        let (h_dep, h_nc) = (dir.join("dep.h"), dir.join("nc.h"));
        std::fs::write(&h_dep, b"void g(); void x() { f(); }\n").unwrap();
        std::fs::write(&h_nc, b"#if 0\nf();\n#endif\n").unwrap();
        let h_dep_real = slip_spelling::real_path(&h_dep).unwrap();
        let h_nc_real = slip_spelling::real_path(&h_nc).unwrap();
        let h_dep_bytes = h_dep_real.as_os_str().as_bytes().to_vec();
        let h_nc_bytes = h_nc_real.as_os_str().as_bytes().to_vec();

        // Pre-image of dep.h had "void f(); void x() { f(); }\n" (28 bytes),
        // edited to "void long_name(); void x() { f(); }\n" (36 bytes): the
        // second `f` shifts from pre byte 21 (1:22) to post byte 29 (1:30).
        let post_bytes = b"void long_name(); void x() { f(); }\n";
        let post_digest = store.publish_blob(post_bytes).unwrap();
        let pre_digest = slip_model::hash::content_digest(b"void f(); void x() { f(); }\n");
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

        let plan = test_plan_for_dir(dir, 4);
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
        let mut report = Report::new(header, &declared);
        for (pos, msg) in [
            (0u64, format!("{}:1:30: use of undeclared identifier 'f'", h_dep_real.display())),
            (1, "dep.h:1:30: undeclared 'f'".to_owned()),
            (2, format!("{}:2:1: use of undeclared identifier 'f'", h_nc_real.display())),
            (3, format!("{}:9:1: unrelated error", h_nc_real.display())),
        ] {
            let obs = &plan.observers[pos as usize];
            let shard = diagnosed_verify_shard(obs.id, binding, msg);
            report.add_at(pos, &obs.id, &obs.main.path, Some(&shard), Some(map));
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
            mk_res(Category::Mention, h_nc_bytes, 0, 9, 1),
        ];

        let dir_real = slip_spelling::real_path(dir).unwrap();
        let lines = not_parsed_at_residue_lines(
            &report,
            &plan,
            &residue,
            Some(&overlay),
            &store,
            Some(dir_real.as_os_str().as_bytes()),
        );
        let text: Vec<String> = lines.into_iter().map(|b| String::from_utf8(b).unwrap()).collect();
        assert_eq!(
            text,
            vec![
                "not_parsed at residue dependent: dep.h:1:30 (2 command(s); --dependent offer)"
                    .to_owned(),
                "not_parsed at residue not_compiled: nc.h:2:1 (1 command(s); --db)".to_owned(),
            ]
        );
    }
}
