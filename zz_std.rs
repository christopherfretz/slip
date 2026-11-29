//! zz review probe (untracked)
mod common;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use slip_digest::reach::{Class, Construct, REACH_NO_EXTENTS, SPELLING_UNREACHED, audit};
use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};
fn opts(rules: &RuleTable, reach_net: bool) -> Options<'_> {
    Options {
        rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        detail: Detail::All,
        names: true,
        rule_use: false,
        reach_net,
        owned_lists: false,
    }
}
struct UnaccountedInfo {
    file: String,
    line: u64,
    column: u64,
    kind: slip_kiln::kiln::ast::expr::ExprKind,
    unit_name: Option<String>,
    describe: String,
}

struct StdlibSummary {
    exprs: usize,
    reached: usize,
    audited: usize,
    unreached: usize,
    total_units: usize,
    unaccounted: Vec<UnaccountedInfo>,
    unowned_unaccounted: usize,
    tu_wide_triggers: u64,
    net_refusals: Vec<String>,
    bitset_bytes: usize,
    dt_off: Duration,
    dt_on: Duration,
    dt_net: Duration,
    buckets: BTreeMap<(Class, Construct), (usize, String)>,
}

fn run_stdlib_tu(
    tag: &str,
    main_src: &str,
    extra_files: &[(&str, &str)],
    written: bool,
) -> StdlibSummary {
    let dir = common::work_root().join(format!("reach-stdlib-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    for &(name, body) in extra_files {
        std::fs::write(dir.join(name), body).unwrap();
    }
    std::fs::write(dir.join("main.cpp"), main_src).unwrap();
    let argv =
        ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| s.as_bytes().to_vec()).collect();
    let observer = Observer {
        id: Digest([9; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv,
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut popts = ParseOptions::default();
    popts.written = written;
    let (shard, res) = parse_observer_with(&observer, Phase::Map, 1, popts, |unit| {
        let (ast, sm) = (unit.ast(), unit.sm());
        let paths: Vec<Vec<u8>> =
            sm.file_ids().map(|f| sm.file_name(f).as_bytes().to_vec()).collect();
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let rules = RuleTable::empty();
            let input = Input { ast, sm, subject_path: &path };

            let t0 = Instant::now();
            let base = slip_digest::digest(&input, &opts(&rules, false));
            let dt_off = t0.elapsed();

            let t1 = Instant::now();
            let rep = audit(&input, &opts(&rules, false));
            let dt_on = t1.elapsed();

            let t2 = Instant::now();
            let net = slip_digest::digest(&input, &opts(&rules, true));
            let dt_net = t2.elapsed();

            assert!(rep.output == base, "record changed digest on stdlib TU {tag}");

            let name_map: BTreeMap<Digest, &str> =
                net.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
            let net_refusals: Vec<String> = net
                .causes
                .iter()
                // FR3 SF4: a parse without `decl_extents` (tables off) is
                // refused under `reach/no-extents`.
                .filter(|(_, c)| *c == SPELLING_UNREACHED || *c == REACH_NO_EXTENTS)
                .map(|(k, _)| name_map.get(k).copied().unwrap_or("<unnamed>").to_owned())
                .collect();

            let tu_wide_triggers = net
                .counters
                .iter()
                .find(|c| c.name == "digest.reach.tu_wide_triggers")
                .map_or(0, |c| c.value);

            let mut buckets: BTreeMap<(Class, Construct), (usize, String)> = BTreeMap::new();
            let mut unaccounted = Vec::new();
            for u in &rep.unreached {
                if u.class == Class::Unaccounted {
                    unaccounted.push(UnaccountedInfo {
                        file: String::from_utf8_lossy(&u.file).into_owned(),
                        line: u.line,
                        column: u.column,
                        kind: u.kind,
                        unit_name: u.unit_name.clone(),
                        describe: u.describe(),
                    });
                }
                let ex = format!("{} unit={:?}", u.place(), u.unit_name);
                let e = buckets.entry((u.class, u.construct)).or_insert((0, ex));
                e.0 += 1;
            }
            let total_units = net.names.len();
            StdlibSummary {
                exprs: ast.exprs.len(),
                reached: rep.reach.reached_count(),
                audited: rep.total_audited,
                unreached: rep.unreached.len(),
                total_units,
                unaccounted,
                unowned_unaccounted: rep.unowned_unaccounted,
                tu_wide_triggers,
                net_refusals,
                bitset_bytes: rep.reach.byte_len(),
                dt_off,
                dt_on,
                dt_net,
                buckets,
            }
        })
    })
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    res.expect("parse ran")
}


#[test]
fn zz_std() {
    let main = std::env::var("ZZ_MAIN").unwrap_or_else(|_| "#include <bits/stdc++.h>\nint main() { return 0; }\n".into());
    let s = run_stdlib_tu("zzstd", &main, &[], true);
    eprintln!("=== exprs={} audited={} unreached={} unaccounted={} unowned={} tu_wide={} refusals={} units={}", s.exprs, s.audited, s.unreached, s.unaccounted.len(), s.unowned_unaccounted, s.tu_wide_triggers, s.net_refusals.len(), s.total_units);
    for (&(cls, con), (cnt, ex)) in &s.buckets { eprintln!("  {:20} {:28} {:5}  {ex}", cls.as_str(), con.as_str(), cnt); }
    for info in &s.unaccounted { eprintln!("  UNACCOUNTED: {}", info.describe); }
    for r in &s.net_refusals { eprintln!("  REFUSED: {r}"); }
}
