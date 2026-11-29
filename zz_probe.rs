// Review probe harness (untracked; review-122c). Not part of the product.
use std::collections::BTreeMap;

use slip_model::keys::RuleTable;

use crate::reach::{SPELLING_UNREACHED, audit};
use crate::{Detail, Input, Options, ReadOnly};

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

type Units = BTreeMap<String, (String, u64, String)>;

fn units(o: &crate::Output) -> Units {
    let mut m = BTreeMap::new();
    for g in &o.digests.groups {
        for u in g.units.iter().flatten() {
            let n = o
                .names
                .iter()
                .find(|(k, _)| *k == u.key)
                .map(|(_, n)| n.clone())
                .unwrap_or_else(|| format!("{:?}", u.key));
            let c = o
                .causes
                .iter()
                .find(|(k, _)| *k == u.key)
                .map(|(_, c)| format!("{c:?}"))
                .unwrap_or_default();
            m.insert(n, (format!("{:?} key={:?}", u.digest, u.key), u.flags, c));
        }
    }
    m
}

fn split_files(src: &str) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = vec![("main.cpp".into(), String::new())];
    for line in src.split_inclusive('\n') {
        if let Some(name) = line.strip_prefix("//@file ") {
            files.push((name.trim().to_owned(), String::new()));
            continue;
        }
        files.last_mut().unwrap().1.push_str(line);
    }
    files
}

fn run_side(
    name: &str,
    files: &[(String, String)],
    b: bool,
    tables: bool,
    r13_off: bool,
    log: &mut String,
) -> (Units, Units, Vec<u8>, Vec<u8>) {
    let mut fs: Vec<(String, String)> = files.to_vec();
    fs[0].1 = format!("{}{}", if b { "#define B 1\n" } else { "\n" }, fs[0].1);
    let refs: Vec<(&str, &str)> = fs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let snippet =
        slip_kiln::snippet::Snippet { files: &refs, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra::default();
    let body = |p: &slip_kiln::snippet::Parsed<'_>| {
        if std::env::var("ZZ_ALLOW_ERR").is_err() { assert_eq!(p.errors, 0, "{name}: {}", p.diagnostics); } else { eprintln!("ERRORS {name}: {} {}", p.errors, p.diagnostics); }
        let path = |fid| p.path(fid).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
        let rules = RuleTable::empty();
        crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(r13_off));
        let rep = audit(&input, &opts(&rules, false));
        let off = crate::digest(&input, &opts(&rules, false));
        let on = crate::digest(&input, &opts(&rules, true));
        crate::own_spelling::NO_REDECL_SPELLINGS.with(|c| c.set(false));
        let mut s = format!(
            "-- {name} side={} tables={tables} r13_off={r13_off} extents={} audited={} unreached={} unaccounted={} rec_same_bytes={} net_refusals={}\n",
            if b { "B" } else { "A" },
            p.ast.decl_extents.is_on(),
            rep.total_audited,
            rep.unreached.len(),
            rep.unaccounted().count(),
            rep.output == off,
            on.causes.iter().filter(|(_, c)| *c == SPELLING_UNREACHED).count()
        );
        for u in &rep.unreached {
            s.push_str(&format!("   {} same_loc={:?}\n", u.describe(), u.same_loc_reached));
        }
        for c in on.counters.iter().filter(|c| c.name.starts_with("digest.reach")) {
            s.push_str(&format!("   counter {}={}\n", c.name, c.value));
        }
        (s, units(&off), units(&on), format!("{off:?}").into_bytes(), format!("{:?}", rep.output).into_bytes())
    };
    let r = if tables {
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, body)
    } else {
        slip_kiln::snippet::parse_with(&snippet, &extra, body)
    }
    .expect("parse");
    log.push_str(&r.0);
    (r.1, r.2, r.3, r.4)
}

fn verdicts(name: &str, tag: &str, a: &Units, b: &Units, log: &mut String) {
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        let v = match (a.get(k), b.get(k)) {
            (Some(x), Some(y)) => {
                let ind = !x.2.is_empty() || !y.2.is_empty();
                if ind {
                    format!("INDET[{}|{}]", x.2, y.2)
                } else if x.0 == y.0 && x.1 == y.1 {
                    "equal".into()
                } else {
                    "CHANGED".into()
                }
            }
            (Some(_), None) => "removed".into(),
            (None, Some(_)) => "added".into(),
            (None, None) => unreachable!(),
        };
        log.push_str(&format!("   VERDICT {name} {tag}: {k} => {v}\n"));
    }
}

#[test]
fn zz_probe() {
    let dir = std::env::var("ZZ_DIR").expect("ZZ_DIR");
    let only = std::env::var("ZZ_ONLY").unwrap_or_default();
    let modes = std::env::var("ZZ_MODES").unwrap_or_else(|_| "t1,r0,r1".into());
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "cpp"))
        .collect();
    names.sort();
    for p in names {
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        if !only.split(',').any(|o| n.contains(o)) {
            continue;
        }
        let files = split_files(&std::fs::read_to_string(&p).unwrap());
        for tables in [false, true] {
            if !modes.contains(if tables { "t1" } else { "t0" }) {
                continue;
            }
            for r13 in [false, true] {
                if !modes.contains(if r13 { "r1" } else { "r0" }) {
                    continue;
                }
                let mut log = String::new();
                let (aoff, aon, _, _) = run_side(&n, &files, false, tables, r13, &mut log);
                let (boff, bon, _, _) = run_side(&n, &files, true, tables, r13, &mut log);
                let tag = format!("tables={tables} r13_off={r13}");
                verdicts(&n, &format!("{tag} net=off"), &aoff, &boff, &mut log);
                verdicts(&n, &format!("{tag} net=on"), &aon, &bon, &mut log);
                eprint!("{log}");
            }
        }
    }
}
