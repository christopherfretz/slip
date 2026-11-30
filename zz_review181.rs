//! Reviewer probes for WP-181 (not part of the change).

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_script::kiln_subject::KilnSubject;
use slip_script::subject::{Reference, Subject, Value};
use slip_script::tree::{Part, Syntax};

fn text_of(s: &KilnSubject<'_>, v: Value) -> String {
    match s.extent(v) {
        Ok(Some(r)) => String::from_utf8_lossy(s.text(r)).replace('\n', " "),
        Ok(None) => "<null>".to_owned(),
        Err(e) => format!("<err {e:?}>"),
    }
}

fn label(s: &KilnSubject<'_>, v: Value) -> String {
    let sort = match v {
        Value::Entity(_) => "E",
        Value::Declaration(_) => "D",
        Value::Reference(_) => "R",
        Value::Expression(_) => "X",
    };
    format!("{sort} {:?} op={:?} `{}`", s.syntax_of(v), s.operator_of_any(v), text_of(s, v))
}

trait OpAny {
    fn operator_of_any(&self, v: Value) -> slip_script::tree::Op;
}
impl OpAny for KilnSubject<'_> {
    fn operator_of_any(&self, v: Value) -> slip_script::tree::Op {
        match v {
            Value::Expression(x) => self.operator_of(x),
            _ => slip_script::tree::Op::None,
        }
    }
}

pub struct Probe {
    pub dump: String,
    pub problems: Vec<String>,
    pub nodes: usize,
}

pub fn probe(src: &str, std: &str, extra: &[(String, String)]) -> Probe {
    let mut files: Vec<(&str, &str)> = vec![("main.cpp", src)];
    for (n, t) in extra {
        files.push((n.as_str(), t.as_str()));
    }
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std };
    let mut out = None;
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let owned = |_: &[u8]| true;
        let s = KilnSubject::from_snippet(p, &owned).expect("subject");
        out = Some(walk(&s));
    })
    .unwrap();
    out.unwrap()
}

fn walk(s: &KilnSubject<'_>) -> Probe {
    let mut problems = Vec::new();
    let mut all: Vec<Value> = Vec::new();
    for &syn in &Syntax::ALL[1..] {
        all.extend(s.nodes_of(syn, None));
    }
    // References: every live reference number.
    let mut i = 0u32;
    loop {
        let r = Value::Reference(Reference(i));
        if !s.is_live(r) {
            break;
        }
        all.push(r);
        i += 1;
    }
    let mut roots: Vec<Value> = all.iter().copied().filter(|&v| s.parent_node_of(v).is_none()).collect();
    roots.sort_by_key(|&v| s.extent(v).ok().flatten().map_or((u32::MAX, 0), |r| (r.lo, u32::MAX - r.hi)));
    let mut dump = String::new();
    let mut seen: HashMap<Value, usize> = HashMap::new();
    let mut stack: Vec<(Value, usize)> = roots.iter().rev().map(|&r| (r, 0)).collect();
    while let Some((n, depth)) = stack.pop() {
        *seen.entry(n).or_default() += 1;
        let _ = writeln!(dump, "{}{:?} {}", "  ".repeat(depth), s.part_of(n), label(s, n));
        if s.parent_node_of(n).is_none() {
            if matches!(n, Value::Reference(_)) {
                problems.push(format!("root reference: {}", label(s, n)));
            }
        }
        let kids = s.children_of(n);
        let pe = s.extent(n).ok().flatten();
        let mut last_lo = 0u32;
        for &c in &kids {
            if s.parent_node_of(c) != Some(n) {
                problems.push(format!("parent mismatch: {} under {}", label(s, c), label(s, n)));
            }
            let p = s.part_of(c);
            let syn = s.syntax_of(n);
            if syn.has_singular_part(p) {
                if s.child_of(n, p) != Some(c) {
                    problems.push(format!("child_of mismatch {p:?}: {} under {}", label(s, c), label(s, n)));
                }
            } else if syn.has_list_part(p) {
                if s.children_of_part(n, p).iter().filter(|&&x| x == c).count() != 1 {
                    problems.push(format!("list mismatch {p:?}: {}", label(s, c)));
                }
            } else {
                problems.push(format!("part {p:?} not in table of {syn:?}: {} under {}", label(s, c), label(s, n)));
            }
            let ce = s.extent(c).ok().flatten();
            if let (Some(pe), Some(ce)) = (pe, ce) {
                if ce.file == pe.file && (ce.lo < pe.lo || ce.hi > pe.hi) {
                    problems.push(format!("child outside parent: {} under {}", label(s, c), label(s, n)));
                }
                if ce == pe
                    && matches!(n, Value::Expression(_))
                    && matches!(c, Value::Expression(_))
                {
                    problems.push(format!("same extent expr child: {} under {}", label(s, c), label(s, n)));
                }
            }
            if let Some(ce) = ce {
                if ce.lo < last_lo {
                    problems.push(format!("order: {} under {}", label(s, c), label(s, n)));
                }
                last_lo = ce.lo;
            }
        }
        for &c in kids.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    let set: HashSet<Value> = all.iter().copied().collect();
    for &v in &all {
        match seen.get(&v) {
            None => problems.push(format!("unreachable from roots: {}", label(s, v))),
            Some(&k) if k > 1 => problems.push(format!("reached {k} times: {}", label(s, v))),
            _ => {}
        }
    }
    for v in seen.keys() {
        if !set.contains(v) {
            problems.push(format!("child not in nodes_of: {}", label(s, *v)));
        }
    }
    let _ = Part::None;
    Probe { dump, problems, nodes: seen.len() }
}

fn show(name: &str, src: &str, std: &str, extra: &[(String, String)]) {
    let p = probe(src, std, extra);
    println!("===== {name} ({} nodes)\n{}", p.nodes, p.dump);
    for pr in &p.problems {
        println!("PROBLEM {name}: {pr}");
    }
}

#[test]
fn zz_dump_cases() {
    let dir = std::env::var("ZZ_CASES").expect("ZZ_CASES");
    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    let only = std::env::var("ZZ_ONLY").ok();
    let extra: Vec<(String, String)> = entries
        .iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("h"))
        .map(|p| (p.file_name().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(p).unwrap()))
        .collect();
    for path in entries {
        if path.extension().and_then(|e| e.to_str()) != Some("cpp") {
            continue;
        }
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        if let Some(o) = &only
            && !name.contains(o.as_str())
        {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        let std = if src.contains("// std=c++26") { "c++26" } else { "c++20" };
        show(&name, &src, std, &extra);
    }
}

fn rss_kb(field: &str) -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    s.lines()
        .find(|l| l.starts_with(field))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

#[test]
fn zz_cost() {
    use std::time::Instant;

    use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
    let dir = std::env::var("ZZ_DIR").expect("ZZ_DIR");
    let argv = std::env::var("ZZ_ARGV").expect("ZZ_ARGV");
    let observer = Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: dir.into_bytes(),
            argv: argv.split('\x1f').map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut options = slip_kiln::ParseOptions::default();
    options.written = true;
    let t0 = Instant::now();
    let r = slip_kiln::parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        let parsed = t0.elapsed();
        let owned = |_: &[u8]| true;
        let s = KilnSubject::new(unit, &owned).expect("a unit with tables");
        let refs_t = Instant::now();
        let mut nrefs = 0u32;
        while s.is_live(Value::Reference(Reference(nrefs))) {
            nrefs += 1;
        }
        let refs_e = refs_t.elapsed();
        println!("ZZPRE decls={} exprs={} refs={nrefs} parse={parsed:?} at={:?}", unit.ast().decls.len(), unit.ast().exprs.len(), std::time::SystemTime::now());
        let rss0 = rss_kb("VmRSS:");
        let hwm0 = rss_kb("VmHWM:");
        let t1 = Instant::now();
        let n = s.tree_node_count();
        let built = t1.elapsed();
        let rss1 = rss_kb("VmRSS:");
        let hwm1 = rss_kb("VmHWM:");
        let t2 = Instant::now();
        let calls = s.nodes_of(Syntax::Call, None).len();
        let q = t2.elapsed();
        println!(
            "ZZCOST decls={} exprs={} refs={nrefs} nodes={n} calls={calls} parse={parsed:?} refs_live_scan={refs_e:?} build={built:?} query={q:?} rss_before={rss0}kB rss_after={rss1}kB hwm_before={hwm0}kB hwm_after={hwm1}kB",
            unit.ast().decls.len(),
            unit.ast().exprs.len(),
        );
    });
    match r {
        Ok(_) => {}
        Err(e) => panic!("{e}"),
    }
}
