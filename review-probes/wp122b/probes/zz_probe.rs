mod common;
use common::Side;
use slip_digest::reach::{SPELLING_UNREACHED, audit};
use slip_digest::{Detail, Options, ReadOnly};
use slip_model::keys::RuleTable;

fn opts(rules: &RuleTable, reach_net: bool) -> Options<'_> {
    Options { rules, read_only: ReadOnly::NO_FILE, existing: &[], existing_local: &[],
        detail: Detail::All, names: true, rule_use: false, reach_net }
}

#[test]
fn zz_probe() {
    let only = std::env::var("ZZ_ONLY").unwrap_or_else(|_| "zz_".into());
    let mut dirs = Vec::new();
    for root in ["equal", "differ", "indeterminate"] {
        dirs.extend(common::dirs(root).into_iter().filter(|d| d.file_name().unwrap().to_string_lossy().starts_with(&only)));
    }
    for d in dirs {
        for side in [Side::A, Side::B] {
            let r = common::with_side(&d, side, |input| {
                let rules = RuleTable::empty();
                let rep = audit(input, &opts(&rules, false));
                let base = slip_digest::digest(input, &opts(&rules, false));
                let net = slip_digest::digest(input, &opts(&rules, true));
                let mut s = format!("== {} {side:?}: audited={} unreached={} same_bytes={} net_refusals={}\n",
                    common::rel(&d), rep.total_audited, rep.unreached.len(), rep.output == base,
                    net.causes.iter().filter(|(_, c)| *c == SPELLING_UNREACHED).count());
                for u in &rep.unreached { s.push_str(&format!("   {}\n", u.describe())); }
                let mut causes: Vec<String> = base.causes.iter().map(|(k, c)| {
                    let n = base.names.iter().find(|(kk, _)| kk == k).map(|(_, n)| n.clone()).unwrap_or_default();
                    format!("{n}: {c:?}")
                }).collect();
                causes.sort();
                for c in causes { s.push_str(&format!("   cause {c}\n")); }
                s
            });
            match r { Ok(s) => eprint!("{s}"), Err(e) => eprintln!("== {} {side:?}: ERR {e}", common::rel(&d)) }
        }
    }
}

fn side_src(src: &str, b: bool) -> String {
    let mut s = String::new();
    if b { s.push_str("#define B 1\n"); } else { s.push('\n'); }
    s.push_str(src);
    s
}

fn run_inline(name: &str, src: &str, tables: bool, net: bool) -> std::collections::BTreeMap<String, (String, u64)> {
    let mut sides = Vec::new();
    for b in [false, true] {
        let text = side_src(src, b);
        let files = [("main.cpp", text.as_str())];
        let snippet = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        let extra = slip_kiln::snippet::Extra { args: &[], target: None };
        let body = |p: &slip_kiln::snippet::Parsed<'_>| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let paths: Vec<Vec<u8>> = p.sm.file_ids().map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default()).collect();
            let (ast, sm) = (p.ast, p.sm);
            common::on_walk_stack(|| {
                let path = |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
                let input = slip_digest::Input { ast, sm, subject_path: &path };
                let rules = RuleTable::empty();
                let rep = audit(&input, &opts(&rules, false));
                let out = slip_digest::digest(&input, &opts(&rules, net));
                let mut log = format!("-- {name} side={} tables={tables} net={net} extents_on={} audited={} unreached={} unaccounted={}\n",
                    if b {"B"} else {"A"}, ast.decl_extents.is_on(), rep.total_audited, rep.unreached.len(), rep.unaccounted().count());
                for u in &rep.unreached { log.push_str(&format!("   {}\n", u.describe())); }
                let mut m = std::collections::BTreeMap::new();
                for g in &out.digests.groups { for u in g.units.iter().flatten() {
                    let n = out.names.iter().find(|(k, _)| *k == u.key).map(|(_, n)| n.clone()).unwrap_or_else(|| format!("{:?}", u.key));
                    m.insert(n, (format!("{:?}", u.digest), u.flags));
                }}
                for (k, c) in &out.causes { let n = out.names.iter().find(|(kk, _)| kk == k).map(|(_, n)| n.clone()).unwrap_or_default(); log.push_str(&format!("   cause {n}: {c:?}\n")); }
                for c in out.counters.iter().filter(|c| c.name.starts_with("digest.reach")) { log.push_str(&format!("   counter {}={}\n", c.name, c.value)); }
                eprint!("{log}");
                m
            })
        };
        let r = if tables { slip_kiln::snippet::parse_with_tables(&snippet, &extra, body) } else { slip_kiln::snippet::parse_with(&snippet, &extra, body) };
        sides.push(r.expect("parse"));
    }
    let (a, b) = (&sides[0], &sides[1]);
    let mut verdict = std::collections::BTreeMap::new();
    for (k, va) in a { match b.get(k) { Some(vb) if vb == va => { verdict.insert(k.clone(), ("equal".into(), va.1)); } Some(vb) => { verdict.insert(k.clone(), ("CHANGED".into(), va.1 | vb.1)); } None => { verdict.insert(k.clone(), ("removed".into(), va.1)); } } }
    for (k, vb) in b { if !a.contains_key(k) { verdict.insert(k.clone(), ("added".into(), vb.1)); } }
    for (k, (v, f)) in &verdict { eprintln!("   VERDICT {name} tables={tables} net={net}: {k} => {v} flags={f}"); }
    verdict
}

#[test]
fn zz_inline() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/zz_inline");
    let only = std::env::var("ZZ_INLINE").unwrap_or_default();
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
    names.sort();
    for p in names {
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        if !n.contains(&only) { continue; }
        let src = std::fs::read_to_string(&p).unwrap();
        for tables in [false, true] { for net in [false, true] { run_inline(&n, &src, tables, net); } }
    }
}
