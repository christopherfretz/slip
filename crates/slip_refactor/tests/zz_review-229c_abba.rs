//! Review 229c probe (not for merge): the spread of the per-round ABBA CPU ratio of
//! `fold_mf2_openings_linear_growth_1600_vs_25600` over 12 rounds, and three estimators
//! (median of 4, pooled sum ratio, AB/BA pair means).
#![allow(clippy::too_many_lines, clippy::cast_precision_loss, clippy::cast_possible_truncation)]

mod common;

use std::fmt::Write as _;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::MigrateRule;
use slip_model::transform::Ownership;
use slip_refactor::relocate::{digest_options, extract_facts_from_digest};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

/// Reads on-CPU `utime + stime` ticks from a Linux `/proc/*/stat` file
/// (immune to host-load scheduler preemption, zero `unsafe`; WP-229 FR1).
fn proc_cpu_ticks(path: &str) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    let rest = text.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace().skip(11);
    let utime: u64 = fields.next()?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    Some(utime.saturating_add(stime))
}

#[test]
fn zz_review_229c_abba_spread() {
    use slip_refactor::relocate::ExtractWork;

    const SMALL_N: usize = 1_600;
    const LARGE_N: usize = 25_600;
    const LIMIT: f64 = 20.8; // 1.3 * (25_600 / 1_600)
    const ABBA_ROUNDS: usize = 12;

    let spawn_worker = |tag: &str, n: usize| {
        let mut src = String::new();
        for i in 0..n {
            // 4 macros per opening (6,400 vs 102,400 file `#define`s across
            // 1,600 vs 25,600 openings) so an uncounted linear scan of
            // `defs_undefs` (`R1b`) and small-constant uncounted inner loops
            // (`A1`, `A2`, and other pass loops) unambiguously exceed `20.8x`
            // on-CPU time while binary search stays O(N log N).
            for k in 0..4 {
                let _ = writeln!(src, "#define MF2_MACRO_{i}_{k} {i}");
            }
            let _ = writeln!(src, "namespace legacy {{ struct S{i} {{ int v; }}; }}");
        }
        src.push_str("int main() { return 0; }\n");
        let tree = Tree::new(&common::work_root(), tag, &[("a.cpp", src.as_bytes())]).unwrap();
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership {
            owned: vec![root_str.as_bytes().to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        };
        let obs = tree.observer("a.cpp", "c++20", &[]);
        let r = rule();
        let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<usize>();
        let (res_tx, res_rx) = std::sync::mpsc::channel::<Option<u64>>();
        let (work_tx, work_rx) = std::sync::mpsc::channel::<(ExtractWork, Option<u64>)>();

        let handle = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let _keep_tree = tree;
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                let _ = slip_kiln::parse_observer_with(
                    &obs,
                    slip_model::Phase::Map,
                    1,
                    opts,
                    move |unit| {
                        let subject_path = |f: FileId| -> Vec<u8> {
                            unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                        };
                        let ro = slip_digest::ReadOnlyFiles::new(
                            Some(&ownership),
                            unit.sm(),
                            &subject_path,
                        );
                        let input = slip_digest::Input {
                            ast: unit.ast(),
                            sm: unit.sm(),
                            subject_path: &subject_path,
                            inclusions: unit.inclusions(),
                        };
                        let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
                        // Warm one run and send exact deterministic `ExtractWork` + warm ticks.
                        let t0 = proc_cpu_ticks("/proc/thread-self/stat");
                        let f = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path)
                            .unwrap();
                        let warm_ticks = t0
                            .zip(proc_cpu_ticks("/proc/thread-self/stat"))
                            .map(|(a, b)| b.saturating_sub(a));
                        let _ = work_tx.send((f.work, warm_ticks));
                        // Wait for interleaved commands from the coordinator (`reps` calls each).
                        while let Ok(reps) = cmd_rx.recv() {
                            let t0 = proc_cpu_ticks("/proc/thread-self/stat");
                            for _ in 0..reps {
                                let _ = extract_facts_from_digest(
                                    unit,
                                    &d,
                                    &r,
                                    &ownership,
                                    &subject_path,
                                )
                                .unwrap();
                            }
                            let dt = t0
                                .zip(proc_cpu_ticks("/proc/thread-self/stat"))
                                .map(|(a, b)| b.saturating_sub(a));
                            if res_tx.send(dt).is_err() {
                                break;
                            }
                        }
                    },
                )
                .unwrap();
            })
            .unwrap();
        let (work, warm_ticks) = work_rx.recv().expect("worker produced ExtractWork");
        (work, warm_ticks, cmd_tx, res_rx, handle)
    };

    // Start both workers and let each finish its one-time parse + warm run
    // sequentially so neither competes with the other during warm-up.
    let (w_small, warm_small_ticks, cmd_s, res_s, handle_s) =
        spawn_worker("zz229c_1600", SMALL_N);
    let (w_large, _warm_large_ticks, cmd_l, res_l, handle_l) =
        spawn_worker("zz229c_25600", LARGE_N);

    // Interleaved ABBA on-CPU measurement (N-A): only one worker runs at a time,
    // alternating (small x small_reps, large x 1) and (large x 1, small x small_reps)
    // so host-load and frequency drift hit both sizes symmetrically.
    let mut round_ratios = Vec::with_capacity(ABBA_ROUNDS);
    let mut sum_small_ticks = 0u64;
    let mut sum_large_ticks = 0u64;
    let mut total_small_calls = 0u64;
    let mut total_large_calls = 0u64;

    if let Some(warm_s) = warm_small_ticks {
        let small_reps = usize::try_from((40 / warm_s.max(1)).clamp(2, 50)).unwrap_or(2);
        for round in 0..ABBA_ROUNDS {
            let run_small = || -> Option<u64> {
                cmd_s.send(small_reps).unwrap();
                res_s.recv().unwrap()
            };
            let run_large = || -> Option<u64> {
                cmd_l.send(1).unwrap();
                res_l.recv().unwrap()
            };
            let (dt_s, dt_l) = if round % 2 == 0 {
                (run_small(), run_large())
            } else {
                let l = run_large();
                let s = run_small();
                (s, l)
            };
            if let (Some(ds), Some(dl)) = (dt_s, dt_l) {
                sum_small_ticks = sum_small_ticks.saturating_add(ds);
                sum_large_ticks = sum_large_ticks.saturating_add(dl);
                total_small_calls += small_reps as u64;
                total_large_calls += 1;
                #[allow(
                    clippy::cast_precision_loss,
                    reason = "tick and rep counts are tiny integers"
                )]
                {
                    let per_s = (ds.max(1) as f64) / (small_reps as f64);
                    let per_l = dl as f64;
                    round_ratios.push(per_l / per_s);
                    let rss = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
                    let rss = rss.lines().find(|l| l.starts_with("VmRSS")).unwrap_or("").to_owned();
                    eprintln!("ZZ229C round {round}: {rss}");
                }
            }
        }
    }

    drop(cmd_s);
    drop(cmd_l);
    handle_s.join().unwrap();
    handle_l.join().unwrap();
    let _ = (w_small, w_large, LIMIT);
    let med = |v: &[f64]| {
        let mut s = v.to_vec();
        s.sort_by(f64::total_cmp);
        f64::midpoint(s[s.len() / 2 - 1], s[s.len() / 2])
    };
    #[allow(clippy::cast_precision_loss)]
    let pooled = (sum_large_ticks as f64 / total_large_calls as f64)
        / (sum_small_ticks as f64 / total_small_calls as f64);
    let first4 = med(&round_ratios[..4]);
    let mut med4s = Vec::new();
    for w in round_ratios.chunks(4) {
        if w.len() == 4 {
            med4s.push(med(w));
        }
    }
    // AB/BA pair means (drift-cancelling estimator)
    let pairs: Vec<f64> = round_ratios.chunks(2).map(|p| f64::midpoint(p[0], p[1])).collect();
    eprintln!(
        "ZZ229C rounds={round_ratios:.2?} med4_windows={med4s:.2?} first4={first4:.2} pooled={pooled:.2} pairs={pairs:.2?} small_reps_ticks={sum_small_ticks}/{total_small_calls} large={sum_large_ticks}/{total_large_calls}"
    );
}
