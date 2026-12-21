//! Review probe (WP-525 r2): parse real LLVM lib/Support units with keys on
//! (`written: true`), discard marks on vs off, interleaved, and compare the
//! process CPU of each parse plus the recorded keys/rows/spec_misses/certified.
//! Ignored unless `ZZ_WP525_CORPUS` names the corpus root (the dir holding
//! `build/compile_commands.json`).

use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn cpu_ticks() -> u64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap();
    let rest = &s[s.rfind(')').unwrap() + 2..];
    let f: Vec<&str> = rest.split(' ').collect();
    // fields 14 and 15 (utime, stime) are at index 11 and 12 after the comm.
    f[11].parse::<u64>().unwrap() + f[12].parse::<u64>().unwrap()
}

fn seen(unit: &Unit<'_>) -> (usize, String, usize) {
    let refs = &unit.ast().written_refs;
    let keys: Vec<String> = refs
        .subst_keys()
        .map(|(id, k)| {
            format!(
                "{k:?} rows={:?} root={:?} places={:?}",
                refs.subst_rows(id),
                refs.subst_root(id),
                refs.subst_attempt_places(id)
            )
        })
        .collect();
    let text = format!(
        "{}\n{:?}\n{:?}",
        keys.join("\n"),
        refs.spec_misses(),
        refs.subst_certified(unit.ast())
    );
    let dnk =
        refs.spec_misses().iter().filter(|m| format!("{:?}", m.frame) == "DiscardedNoKey").count();
    (refs.subst_discard_marked_len(), text, dnk)
}

#[test]
fn zz_wp525_r2_marks_cost_on_llvm_units() {
    let Ok(corpus) = std::env::var("ZZ_WP525_CORPUS") else {
        eprintln!("ZZ_WP525_CORPUS not set: skipped");
        return;
    };
    let units = std::env::var("ZZ_WP525_UNITS")
        .unwrap_or_else(|_| "lib/Support/CommandLine.cpp".to_owned());
    let pairs: usize =
        std::env::var("ZZ_WP525_PAIRS").ok().and_then(|p| p.parse().ok()).unwrap_or(3);
    let db = std::fs::read(format!("{corpus}/build/compile_commands.json")).unwrap();
    let entries = slip_cdb::database::read_json(&db).map_err(|e| e.detail).unwrap();
    let entries: Vec<_> = entries.into_iter().flatten().collect();
    for unit in units.split(',') {
        let e = entries.iter().find(|e| e.file.ends_with(unit)).expect(unit);
        let obs = Observer {
            id: Digest([7; 32]),
            command: Command {
                directory: e.directory.as_bytes().to_vec(),
                argv: e.arguments.iter().map(|a| a.as_bytes().to_vec()).collect(),
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let run = |marks: bool| {
            let mut opts = ParseOptions::default();
            opts.written = true;
            opts.discard_marks = marks;
            let t0 = cpu_ticks();
            let (shard, v) = parse_observer_with(&obs, Phase::Map, 1, opts, seen).unwrap();
            let t = cpu_ticks() - t0;
            assert_eq!(shard.outcome.status, Status::Ok, "{unit}: {:?}", shard.outcome);
            (t, v.unwrap())
        };
        let mut on_t = Vec::new();
        let mut off_t = Vec::new();
        let mut first: Option<(usize, String, usize)> = None;
        for _ in 0..pairs {
            let (a, on) = run(true);
            let (b, off) = run(false);
            on_t.push(a);
            off_t.push(b);
            assert_eq!(off.0, 0, "{unit}: marks off records no mark");
            assert_eq!(on.1, off.1, "{unit}: keys/rows/places/spec_misses/certified identical");
            assert_eq!(on.2, off.2);
            first.get_or_insert(on);
        }
        on_t.sort_unstable();
        off_t.sort_unstable();
        let f = first.unwrap();
        println!(
            "ZZ {unit}: marks_on={} dnk={} keys_text_len={} cpu_ticks on={on_t:?} off={off_t:?} median on={} off={} ratio_off_on={:.3}",
            f.0,
            f.2,
            f.1.len(),
            on_t[pairs / 2],
            off_t[pairs / 2],
            off_t[pairs / 2] as f64 / on_t[pairs / 2] as f64
        );
    }
}
