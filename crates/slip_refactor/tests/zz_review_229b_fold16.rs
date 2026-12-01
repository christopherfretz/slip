//! Review probe (re-check b of WP-229): the fold growth test at a wider
//! size gap. 1,600 vs 12,800 openings (8x): linear work grows ~8x, a
//! quadratic 64x, so a small-constant quadratic (mutant A2) that hides
//! under 5.2x at 4x shows at 8x. Not part of the product.

mod common;

use std::fmt::Write as _;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::MigrateRule;
use slip_model::transform::Ownership;
use slip_refactor::relocate::{digest_options, extract_facts_from_digest};

fn proc_cpu_ticks(path: &str) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    let rest = text.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace().skip(11);
    let utime: u64 = fields.next()?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    Some(utime + stime)
}

#[allow(clippy::cast_precision_loss)]
fn measure(tag: &str, n: usize) -> (u64, f64) {
    let mut src = String::new();
    for i in 0..n {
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
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let r = MigrateRule::parse("legacy", "acme").unwrap();
    let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut out = (0, 0.0);
            let _ = slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                let subject_path =
                    |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &subject_path,
                    inclusions: unit.inclusions(),
                };
                let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
                let f = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path).unwrap();
                let t0 = proc_cpu_ticks("/proc/thread-self/stat").unwrap();
                let mut iters = 0u64;
                let dt = loop {
                    let _ = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path).unwrap();
                    iters += 1;
                    let e = proc_cpu_ticks("/proc/thread-self/stat").unwrap() - t0;
                    if iters >= 3 && e >= 40 {
                        break e;
                    }
                };
                out = (f.work.total(), dt as f64 / iters as f64);
            });
            out
        })
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn zz_review_229b_fold_growth_1600_vs_12800() {
    let (w1, c1) = measure("zz229b_1600", 1600);
    let (w8, c8) = measure("zz229b_12800", 12800);
    #[allow(clippy::cast_precision_loss)]
    let wg = w8 as f64 / w1 as f64;
    let cg = c8 / c1;
    eprintln!("zz229b growth 8x: work {w1}->{w8} ({wg:.2}x), cpu {c1:.1}->{c8:.1} ticks/call ({cg:.2}x)");
    assert!(cg <= 10.4, "on-CPU growth {cg:.2}x > 10.4x at 8x openings");
}
