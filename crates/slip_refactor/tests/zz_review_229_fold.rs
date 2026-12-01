//! Review-229 probe (not for merge): the pre-WP-229 wall-clock form of
//! `fold_mf2_openings_linear_growth_1600_vs_6400`, run next to the new
//! work-count form against planted quadratic paths the counters may miss.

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

/// The base's test body, renamed.
#[test]
fn zz_review_229_old_wallclock_growth_1600_vs_6400() {
    use std::time::{Duration, Instant};

    let measure_best_of_5 = |tag: &str, n: usize| -> f64 {
        let mut src = String::new();
        for i in 0..n {
            let _ = writeln!(src, "#define MF2_MACRO_{i} {i}");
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
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let r = rule();
        let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut best = Duration::MAX;
                let _ =
                    slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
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
                        for _ in 0..5 {
                            let t_ext = Instant::now();
                            let _f =
                                extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path)
                                    .unwrap();
                            best = best.min(t_ext.elapsed());
                        }
                    })
                    .unwrap();
                best.as_secs_f64()
            })
            .unwrap()
            .join()
            .unwrap()
    };

    let facts_1600 = measure_best_of_5("mf2_growth_1600", 1600);
    let facts_6400 = measure_best_of_5("mf2_growth_6400", 6400);
    let growth = facts_6400 / facts_1600.max(1e-6);
    eprintln!(
        "MF-D growth (4x openings): 1600={:.2}ms, 6400={:.2}ms, growth={:.2}x",
        facts_1600 * 1000.0,
        facts_6400 * 1000.0,
        growth,
    );
    // Exact linear scaling is ~4.0x for 4x openings; quadratic scaling grows ~6.3-16x.
    assert!(
        growth <= 5.2,
        "MF-D quadratic regression: 1600->6400 openings grew {:.2}x ({:.2}ms -> {:.2}ms; limit 5.2x)",
        growth,
        facts_1600 * 1000.0,
        facts_6400 * 1000.0,
    );
}

