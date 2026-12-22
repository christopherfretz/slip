//! `cargo xtask corpus migrate-plot <corpus>` (`spec/harness.md` §6.6,
//! `docs/wp/WP-272.md` Scope 3): renders `bench/history/<corpus>.migrate.history.jsonl`
//! as a hand-written self-contained SVG (zero third-party plotting crates) to
//! `bench/results/<corpus>.migrate.history.svg` and prints a plain-text table on stdout.

use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use slip_model::json::{self, Value};

use crate::corpus::migrate::{self, OutcomeTotals, history_path};
use crate::corpus::no_verdict;

pub const USAGE: &str = "usage: cargo xtask corpus migrate-plot <corpus>";

/// One parsed line from `<corpus>.migrate.history.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryPoint {
    pub date: String,
    pub commit: String,
    pub kiln_pin: String,
    pub from: String,
    pub to: String,
    pub rounds: u64,
    pub totals: OutcomeTotals,
    pub plan_state: Option<String>,
    pub clang_failed: u64,
    pub s8_units: u64,
    pub wall_ns: u64,
    pub peak_rss: u64,
    /// A registry target's line (`spec/harness.md` §6.6.1) names its target.
    pub target: Option<String>,
    /// Round 1's movers and the last round's (WP-295); 0 on a line without.
    pub movers_round1: u64,
    pub movers_final: u64,
    /// WP-466. Final (movers, stayers) pairs have distinct denominators.
    pub owned: Option<(u64, u64)>,
    pub written: Option<(u64, u64)>,
    /// A `--plan-only` target run: no judge ran.
    pub plan_only: bool,
    /// WP-574: the published image's readers without a verdict; absent on a line
    /// written before the count, and when no gate read the image.
    pub no_verdict: Option<u64>,
    /// WP-463. Absent on historical and default runs.
    pub site_ladders: Option<bool>,
    pub old_spelling_aliases: Option<bool>,
    pub alias_count: Option<u64>,
    pub judge_rounds: Option<u64>,
}

impl HistoryPoint {
    pub(super) fn judge_label(&self) -> String {
        let mut label = self.site_ladders.map_or_else(String::new, |enabled| {
            let used = self.judge_rounds.map_or_else(|| "-".into(), |n| n.to_string());
            format!(" site_ladders={enabled} judge_rounds={used}")
        });
        if let (Some(enabled), Some(count)) = (self.old_spelling_aliases, self.alias_count) {
            let _ = write!(label, " old_spelling_aliases={enabled} alias_count={count}");
        }
        if let (Some((m, s)), Some((wm, ws))) = (self.owned, self.written) {
            let _ = write!(
                label,
                " moved_owned={} moved_written={}",
                migrate::moved_text(m, s),
                migrate::moved_text(wm, ws)
            );
        }
        label
    }

    #[allow(clippy::cast_precision_loss, reason = "display percentage over TU counts")]
    pub fn pct(&self, count: u64) -> f64 {
        if self.totals.total == 0 {
            0.0
        } else {
            (count as f64) * 100.0 / (self.totals.total as f64)
        }
    }

    /// `moved %`: the share of round 1's movers that still move at the end
    /// (`movers_final / movers_round1`); `None` when round 1 moved none.
    #[allow(clippy::cast_precision_loss, reason = "display percentage over entity counts")]
    pub fn moved_pct(&self) -> Option<f64> {
        (self.movers_round1 > 0)
            .then(|| (self.movers_final as f64) * 100.0 / (self.movers_round1 as f64))
    }

    #[allow(clippy::cast_precision_loss, reason = "display duration in seconds")]
    pub fn wall_secs(&self) -> f64 {
        (self.wall_ns as f64) / 1e9
    }

    #[allow(clippy::cast_precision_loss, reason = "display peak RSS in MiB")]
    pub fn peak_rss_mib(&self) -> f64 {
        (self.peak_rss as f64) / (1024.0 * 1024.0)
    }
}

/// Output SVG path (`bench/results/<corpus>.migrate.history.svg`).
pub fn svg_path(repo: &Path, corpus: &str) -> PathBuf {
    repo.join("bench").join("results").join(format!("{corpus}.migrate.history.svg"))
}

/// Parses a JSONL convergence history file into [`HistoryPoint`]s.
pub fn parse_history_jsonl(text: &str) -> Result<Vec<HistoryPoint>, String> {
    let mut points = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let val = json::parse(line.as_bytes())
            .map_err(|e| format!("history line {}: invalid JSON: {e}", idx + 1))?;
        let date = get_str(&val, "date").unwrap_or("unknown").to_owned();
        let commit = get_str(&val, "commit").unwrap_or("unknown").to_owned();
        let kiln_pin = get_str(&val, "kiln_pin").unwrap_or("unknown").to_owned();
        let from = get_str(&val, "from").unwrap_or("").to_owned();
        let to = get_str(&val, "to").unwrap_or("").to_owned();
        let rounds = get_u64(&val, "rounds").unwrap_or(0);
        let totals_v = get_field(&val, "totals")
            .ok_or_else(|| format!("history line {}: missing `totals`", idx + 1))?;
        let required = |key| {
            get_u64(totals_v, key).ok_or_else(|| {
                format!("history line {}: missing or invalid `totals.{key}`", idx + 1)
            })
        };
        let added_total = |key| {
            if get_field(totals_v, key).is_some() { required(key) } else { Ok(0) }
        };
        let totals = OutcomeTotals {
            total: required("total")?,
            wrong: required("wrong")?,
            broken: added_total("broken")?,
            frozen: added_total("frozen")?,
            verified: required("verified")?,
            // WP-342: a line written before the outcome tier has none.
            verified_by_outcome: added_total("verified_by_outcome")?,
            refused: required("refused")?,
            verify_rejected: required("verify_rejected")?,
            clang_rejected: required("clang_rejected")?,
            unchanged: required("unchanged")?,
            indeterminate: required("indeterminate")?,
            // A `--plan-only` target run (`spec/harness.md` §6.6.1).
            unjudged: added_total("unjudged")?,
            unverified: added_total("unverified")?,
        };
        let sum = [
            totals.wrong,
            totals.broken,
            totals.frozen,
            totals.verified,
            totals.verified_by_outcome,
            totals.refused,
            totals.verify_rejected,
            totals.clang_rejected,
            totals.unchanged,
            totals.indeterminate,
            totals.unjudged,
            totals.unverified,
        ]
        .into_iter()
        .try_fold(0_u64, u64::checked_add);
        if sum != Some(totals.total) {
            return Err(format!("history line {}: outcome counts do not sum to total", idx + 1));
        }
        // A run that failed before any unit could be judged has no plotted
        // denominator. Fold failures and wrong images carry measured totals.
        if get_str(&val, "status") == Some("error") && totals.total == 0 {
            continue;
        }
        // A run stopped by `max_rounds` never reached its fixed point (WP-295, part C):
        // its totals are a measurement of wherever the cap cut the loop, not a result,
        // so it is not a point on the convergence curve. The history keeps the line.
        if get_str(&val, "status") == Some("unfinished") {
            continue;
        }
        let wall_ns = get_u64(&val, "wall_ns").unwrap_or(0);
        let peak_rss = get_u64(&val, "peak_rss").unwrap_or(0);
        points.push(HistoryPoint {
            date,
            commit,
            kiln_pin,
            from,
            to,
            rounds,
            totals,
            plan_state: get_str(&val, "plan_state").map(str::to_owned),
            clang_failed: get_u64(&val, "clang_failed").unwrap_or(0),
            s8_units: get_u64(&val, "s8_units").unwrap_or(0),
            wall_ns,
            peak_rss,
            target: get_str(&val, "target").map(str::to_owned),
            movers_round1: get_u64(&val, "movers_round1").unwrap_or(0),
            movers_final: get_u64(&val, "movers_final").unwrap_or(0),
            owned: migrate::movement(&val),
            written: val.get("written_declarations").and_then(migrate::movement),
            no_verdict: get_u64(&val, "no_verdict_readers"),
            plan_only: matches!(get_field(&val, "plan_only"), Some(Value::Bool(true))),
            site_ladders: val.get("site_ladders").and_then(Value::as_bool),
            old_spelling_aliases: val.get("old_spelling_aliases").and_then(Value::as_bool),
            alias_count: get_u64(&val, "alias_count"),
            judge_rounds: get_u64(&val, "judge_rounds"),
        });
    }
    Ok(points)
}

/// Renders a clean plain-text convergence table for `points`.
pub fn render_table(corpus: &str, points: &[HistoryPoint]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "corpus: {corpus} ({} run(s))", points.len());
    let _ = writeln!(
        out,
        "{:<20} {:<10} {:>3} {:>6} {:>5} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>5} {:>5} {:>5} {:>8} {:>8}",
        "date",
        "commit",
        "rnd",
        "total",
        "wrong",
        "brk%",
        "frz%",
        "ver%",
        "vbo%",
        "ref%",
        "vrej%",
        "crej%",
        "unch",
        "indet",
        "nover",
        "wall_s",
        "rss_MiB"
    );
    for p in points {
        let short_commit: String = p.commit.chars().take(10).collect();
        let _ = writeln!(
            out,
            "{:<20} {:<10} {:>3} {:>6} {:>5} {:>5.1}% {:>5.1}% {:>5.1}% {:>5.1}% {:>5.1}% {:>5.1}% {:>5.1}% {:>5} {:>5} {:>5} {:>8.2} {:>8.1}{}",
            p.date,
            short_commit,
            p.rounds,
            p.totals.total,
            p.totals.wrong,
            p.pct(p.totals.broken),
            p.pct(p.totals.frozen),
            p.pct(p.totals.verified),
            p.pct(p.totals.verified_by_outcome),
            p.pct(p.totals.refused),
            p.pct(p.totals.verify_rejected),
            p.pct(p.totals.clang_rejected),
            p.totals.unchanged,
            p.totals.indeterminate,
            no_verdict::field(p.no_verdict),
            p.wall_secs(),
            p.peak_rss_mib(),
            p.judge_label(),
        );
    }
    out
}

/// Renders a hand-written, self-contained 3-panel SVG chart showing over time:
/// - Panel 1: `% broken`, `% frozen`, `% verified`, `% refused`,
///   `% verify_rejected`, `% clang_rejected`,
///   plus per-run `wrong` count annotation.
/// - Panel 2: wall time (seconds).
/// - Panel 3: peak RSS (MiB).
type PctSeries = (&'static str, &'static str, fn(&HistoryPoint) -> f64);

#[allow(
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    reason = "self-contained SVG renderer with integer indices mapped to pixel coordinates"
)]
pub fn render_svg(corpus: &str, points: &[HistoryPoint]) -> String {
    let width = 920.0_f64;
    let height = 700.0_f64;
    let left = 72.0_f64;
    let right = 30.0_f64;
    let plot_w = width - left - right;

    let x_at = |i: usize| -> f64 {
        if points.len() <= 1 {
            left + plot_w * 0.5
        } else {
            left + plot_w * (i as f64) / ((points.len() - 1) as f64)
        }
    };

    let mut s = String::with_capacity(8192);
    let _ = writeln!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.0} {height:.0}\" \
         width=\"{width:.0}\" height=\"{height:.0}\" font-family=\"monospace\" font-size=\"11\">"
    );
    let _ = writeln!(
        s,
        "  <rect x=\"0\" y=\"0\" width=\"{width:.0}\" height=\"{height:.0}\" fill=\"#ffffff\"/>"
    );
    let _ = writeln!(
        s,
        "  <text x=\"{left:.0}\" y=\"26\" font-size=\"15\" font-weight=\"bold\" fill=\"#111827\">\
         Migration convergence: {} ({} run(s))</text>",
        xml_escape(corpus),
        points.len()
    );

    // ----- Panel 1: outcome percentages + wrong count ------------------------
    let p1_top = 56.0_f64;
    let p1_h = 220.0_f64;
    let p1_bot = p1_top + p1_h;
    draw_panel_frame(&mut s, left, p1_top, plot_w, p1_h, "Outcome % &amp; wrong count");
    for tick in [0, 25, 50, 75, 100] {
        let y = p1_bot - p1_h * (f64::from(tick) / 100.0);
        let _ = writeln!(
            s,
            "  <line x1=\"{left:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"#e5e7eb\" stroke-width=\"1\"/>",
            left + plot_w
        );
        let _ = writeln!(
            s,
            "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#4b5563\">{tick}%</text>",
            left - 8.0,
            y + 4.0
        );
    }

    let series_pct: [PctSeries; 6] = [
        ("broken%", "#b91c1c", |p| p.pct(p.totals.broken)),
        ("frozen%", "#0891b2", |p| p.pct(p.totals.frozen)),
        ("verified%", "#16a34a", |p| p.pct(p.totals.verified)),
        ("refused%", "#d97706", |p| p.pct(p.totals.refused)),
        ("verify_rejected%", "#2563eb", |p| p.pct(p.totals.verify_rejected)),
        ("clang_rejected%", "#dc2626", |p| p.pct(p.totals.clang_rejected)),
    ];

    // Legend row for Panel 1.
    let mut lx = left + 202.0;
    let ly = p1_top - 8.0;
    for (label, color, _) in &series_pct {
        let _ = writeln!(
            s,
            "  <rect x=\"{lx:.1}\" y=\"{:.1}\" width=\"10\" height=\"10\" fill=\"{color}\"/>",
            ly - 9.0
        );
        let _ = writeln!(
            s,
            "  <text x=\"{:.1}\" y=\"{ly:.1}\" fill=\"#111827\">{label}</text>",
            lx + 14.0
        );
        lx += 28.0 + (label.len() as f64) * 7.0;
    }

    for (_, color, extractor) in series_pct {
        let coords: Vec<(f64, f64)> = points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let pct = extractor(p).clamp(0.0, 100.0);
                (x_at(i), p1_bot - p1_h * (pct / 100.0))
            })
            .collect();
        draw_polyline_and_dots(&mut s, &coords, color);
    }

    // Wrong count badge per run at the top of Panel 1.
    for (i, p) in points.iter().enumerate() {
        let x = x_at(i);
        let badge_color = if p.totals.wrong > 0 { "#b91c1c" } else { "#15803d" };
        let _ = writeln!(
            s,
            "  <text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" \
             font-weight=\"bold\" fill=\"{badge_color}\">wrong={}</text>",
            p1_top + 14.0,
            p.totals.wrong
        );
    }

    // ----- Panel 2: wall time (s) --------------------------------------------
    let p2_top = 326.0_f64;
    let p2_h = 135.0_f64;
    let p2_bot = p2_top + p2_h;
    let max_wall = points.iter().map(HistoryPoint::wall_secs).fold(0.0_f64, f64::max).max(1.0);
    draw_panel_frame(&mut s, left, p2_top, plot_w, p2_h, "Wall time (s)");
    draw_y_ticks(&mut s, left, p2_top, plot_w, p2_h, max_wall, "s");
    let wall_coords: Vec<(f64, f64)> = points
        .iter()
        .enumerate()
        .map(|(i, p)| (x_at(i), p2_bot - p2_h * (p.wall_secs() / max_wall).clamp(0.0, 1.0)))
        .collect();
    draw_polyline_and_dots(&mut s, &wall_coords, "#7c3aed");

    // ----- Panel 3: peak RSS (MiB) -------------------------------------------
    let p3_top = 508.0_f64;
    let p3_h = 135.0_f64;
    let p3_bot = p3_top + p3_h;
    let max_rss = points.iter().map(HistoryPoint::peak_rss_mib).fold(0.0_f64, f64::max).max(1.0);
    draw_panel_frame(&mut s, left, p3_top, plot_w, p3_h, "Peak RSS (MiB)");
    draw_y_ticks(&mut s, left, p3_top, plot_w, p3_h, max_rss, "MiB");
    let rss_coords: Vec<(f64, f64)> = points
        .iter()
        .enumerate()
        .map(|(i, p)| (x_at(i), p3_bot - p3_h * (p.peak_rss_mib() / max_rss).clamp(0.0, 1.0)))
        .collect();
    draw_polyline_and_dots(&mut s, &rss_coords, "#0891b2");

    // X-axis run labels beneath Panel 3 (thin out if many runs).
    let step = (points.len() / 8).max(1);
    for (i, p) in points.iter().enumerate() {
        if i % step != 0 && i + 1 != points.len() {
            continue;
        }
        let x = x_at(i);
        let short_date: String = p.date.chars().take(10).collect();
        let short_sha: String = p.commit.chars().take(7).collect();
        let _ = writeln!(
            s,
            "  <text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"#374151\">{}</text>",
            p3_bot + 16.0,
            xml_escape(&short_date)
        );
        let _ = writeln!(
            s,
            "  <text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"9\" fill=\"#6b7280\">{}</text>",
            p3_bot + 29.0,
            xml_escape(&short_sha)
        );
    }

    let _ = writeln!(s, "</svg>");
    s
}

fn draw_panel_frame(s: &mut String, left: f64, top: f64, width: f64, height: f64, title: &str) {
    let _ = writeln!(
        s,
        "  <text x=\"{left:.1}\" y=\"{:.1}\" font-size=\"12\" font-weight=\"bold\" fill=\"#1f2937\">{title}</text>",
        top - 8.0
    );
    let _ = writeln!(
        s,
        "  <rect x=\"{left:.1}\" y=\"{top:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" \
         fill=\"#f9fafb\" stroke=\"#d1d5db\" stroke-width=\"1\"/>"
    );
}

fn draw_y_ticks(
    s: &mut String,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    max_v: f64,
    unit: &str,
) {
    let bot = top + height;
    for frac in [0.0_f64, 0.5, 1.0] {
        let y = bot - height * frac;
        let val = max_v * frac;
        let _ = writeln!(
            s,
            "  <line x1=\"{left:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"#e5e7eb\" stroke-width=\"1\"/>",
            left + width
        );
        let _ = writeln!(
            s,
            "  <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#4b5563\">{val:.1}{unit}</text>",
            left - 8.0,
            y + 4.0
        );
    }
}

fn draw_polyline_and_dots(s: &mut String, coords: &[(f64, f64)], color: &str) {
    if coords.len() >= 2 {
        let pts: String =
            coords.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ");
        let _ = writeln!(
            s,
            "  <polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" points=\"{pts}\"/>"
        );
    }
    for (x, y) in coords {
        let _ = writeln!(s, "  <circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"3.5\" fill=\"{color}\"/>");
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Runs `cargo xtask corpus migrate-plot <corpus>` into `out`, writing the SVG file.
pub fn run(repo: &Path, args: &[String], out: &mut dyn Write) -> Result<(), (u8, String)> {
    let corpus = match args {
        [name] if !name.starts_with('-') => name.as_str(),
        [] => return Err((2, "missing corpus".to_owned())),
        _ => return Err((2, "expected a single <corpus> argument".to_owned())),
    };
    let hist = history_path(repo, corpus);
    let text = fs::read_to_string(&hist)
        .map_err(|e| (1, format!("cannot read history {}: {e}", hist.display())))?;
    let points = parse_history_jsonl(&text).map_err(|e| (1, e))?;
    if points.is_empty() {
        return Err((1, format!("{}: history has no entries", hist.display())));
    }

    let svg = render_svg(corpus, &points);
    let svg_file = svg_path(repo, corpus);
    if let Some(parent) = svg_file.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| (1, format!("cannot create {}: {e}", parent.display())))?;
    }
    let mut tmp = svg_file.as_os_str().to_owned();
    tmp.push(format!(".tmp.{}", std::process::id()));
    let tmp_path = PathBuf::from(tmp);
    fs::write(&tmp_path, svg.as_bytes())
        .map_err(|e| (1, format!("cannot write {}: {e}", tmp_path.display())))?;
    if let Err(e) = fs::rename(&tmp_path, &svg_file) {
        let _ = fs::remove_file(&tmp_path);
        return Err((1, format!("cannot rename {}: {e}", svg_file.display())));
    }

    let table = render_table(corpus, &points);
    let _ = out.write_all(table.as_bytes());
    let _ = writeln!(out, "svg {}", svg_file.strip_prefix(repo).unwrap_or(&svg_file).display());
    let _ = out.flush();
    Ok(())
}

/// Entry point for `cargo xtask corpus migrate-plot`.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let mut stdout = std::io::stdout();
    match run(repo, args, &mut stdout) {
        Ok(()) => ExitCode::SUCCESS,
        Err((2, e)) => {
            eprintln!("xtask corpus migrate-plot: {e}\n{USAGE}");
            ExitCode::from(2)
        }
        Err((code, e)) => {
            eprintln!("xtask corpus migrate-plot: {e}");
            ExitCode::from(code)
        }
    }
}

fn get_field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(entries) = v else { return None };
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    match get_field(v, key) {
        Some(Value::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn get_u64(v: &Value, key: &str) -> Option<u64> {
    match get_field(v, key) {
        Some(Value::Int(n)) => u64::try_from(*n).ok(),
        _ => None,
    }
}
