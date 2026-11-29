mod common;
use common::Side;
use slip_digest::reach::SPELLING_UNREACHED;
use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_model::keys::RuleTable;
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

fn opts(rules: &RuleTable, net: bool) -> Options<'_> {
    Options { rules, read_only: ReadOnly::NO_FILE, existing: &[], existing_local: &[],
        detail: Detail::All, names: true, rule_use: false, reach_net: net }
}
fn ctr(o: &slip_digest::Output, n: &str) -> u64 { o.counters.iter().find(|c| c.name == n).map_or(0, |c| c.value) }

#[test]
fn zz_net_pairs() {
    let mut dirs = Vec::new();
    for root in ["equal", "differ", "demand", "indeterminate", "resolved", "rules"] { dirs.extend(common::dirs(root)); }
    let threads = common::pool_size().unwrap();
    let res = common::pool_map(&dirs, threads, |d| {
        let mut v = Vec::new();
        if common::is_pending(d) { return v; }
        for side in [Side::A, Side::B] { for tables in [false, true] {
            let f = |input: &Input<'_>| { let rules = RuleTable::empty(); let o = slip_digest::digest(input, &opts(&rules, true));
                let units: usize = o.digests.groups.iter().map(|g| g.units.iter().flatten().count()).sum();
                (o.causes.iter().filter(|(_, c)| *c == SPELLING_UNREACHED).count(), ctr(&o, "digest.reach.tu_wide_triggers"), ctr(&o, "digest.reach.unowned_unaccounted"), units) };
            let r = if tables { common::with_side_tables(d, side, f) } else { common::with_side(d, side, f) };
            if let Ok((n, tw, un, units)) = r { v.push((tables, n, tw, un, units, format!("{} {side:?}", common::rel(d)))); }
        }}
        v
    });
    let mut tot = [[0usize; 4]; 2];
    let mut ex: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    for r in res.into_iter().flatten() { for (t, n, tw, un, units, name) in r {
        let i = usize::from(t);
        tot[i][0] += 1; tot[i][1] += n; tot[i][2] += tw as usize; tot[i][3] += un as usize;
        if n > 0 { ex[i].push(format!("{name}: refused {n}/{units} tu_wide={tw} unowned={un}")); }
        let _ = units;
    }}
    for i in 0..2 {
        eprintln!("ZZNET tables={} sides={} refusals={} tu_wide_sides={} unowned={} refusing_sides={}", i == 1, tot[i][0], tot[i][1], tot[i][2], tot[i][3], ex[i].len());
        for e in ex[i].iter().take(40) { eprintln!("   {e}"); }
    }
}

const BROAD: &str = "#include <vector>\n#include <string>\n#include <algorithm>\n#include <memory>\n#include <map>\n#include <functional>\nint main() {\n std::vector<std::string> v;\n v.push_back(\"hello\");\n std::sort(v.begin(), v.end());\n auto p = std::make_unique<int>(42);\n std::map<std::string, int> m;\n m[\"a\"] = *p;\n std::function<int(int)> fn = [](int x) { return x + 1; };\n return fn(m[\"a\"]);\n}\n";
const SMALL: &str = "#include <vector>\n#include <string>\nint main() { std::vector<std::string> v; v.push_back(\"x\"); return 0; }\n";

#[test]
fn zz_net_stdlib() {
    for (tag, src) in [("small", SMALL), ("broad", BROAD)] { for written in [false, true] {
        let dir = common::work_root().join(format!("zz-net-{tag}-{written}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        std::fs::write(dir.join("main.cpp"), src).unwrap();
        let argv = ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| s.as_bytes().to_vec()).collect();
        let observer = Observer { id: Digest([9; 32]), command: Command { directory: dir.to_str().unwrap().as_bytes().to_vec(), argv, env: Vec::new() },
            language: Language::Cxx, main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) }, cost_hint: 1, origins: vec![Origin { configuration: 0, entry: 0 }] };
        let mut popts = ParseOptions::default();
        popts.written = written;
        let (_s, res) = parse_observer_with(&observer, Phase::Map, 1, popts, |unit| {
            let (ast, sm) = (unit.ast(), unit.sm());
            let paths: Vec<Vec<u8>> = sm.file_ids().map(|f| sm.file_name(f).as_bytes().to_vec()).collect();
            common::on_walk_stack(|| {
                let path = |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
                let rules = RuleTable::empty();
                let input = Input { ast, sm, subject_path: &path };
                let o = slip_digest::digest(&input, &opts(&rules, true));
                let units: usize = o.digests.groups.iter().map(|g| g.units.iter().flatten().count()).sum();
                let rep = slip_digest::reach::audit(&input, &opts(&rules, false));
                let mut un: Vec<String> = rep.unaccounted().map(|u| u.describe()).collect(); un.truncate(10);
                (o.causes.iter().filter(|(_, c)| *c == SPELLING_UNREACHED).count(), units, ctr(&o, "digest.reach.tu_wide_triggers"), ctr(&o, "digest.reach.unowned_unaccounted"), rep.unaccounted().count(), un)
            })
        }).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (n, units, tw, uo, ua, un) = res.unwrap();
        eprintln!("ZZNETSTD {tag} written={written}: refused={n}/{units} tu_wide={tw} unowned={uo} unaccounted={ua}");
        for u in un { eprintln!("    {u}"); }
    }}
}
