//! Reviewer probes for WP-181 (not part of the change).

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_script::kiln_subject::KilnSubject;
use slip_script::subject::{Range, Reference, Subject, Value};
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
    let extra = match v {
        Value::Expression(x) => match s.callee_or_operator(x) {
            Ok(Some(e)) => format!(" callee={}", s.display(Value::Entity(e))),
            Ok(None) => " callee=null".to_owned(),
            Err(_) => String::new(),
        },
        Value::Reference(r) => format!(" -> {}", s.display(Value::Entity(s.referent(r)))),
        Value::Declaration(d) => {
            let nm = match s.name_range(v) {
                Ok(Some(r)) => format!("{}@{}", String::from_utf8_lossy(s.text(r)), r.lo),
                _ => "-".to_owned(),
            };
            format!(" #{} name={nm}", d.0)
        }
        _ => String::new(),
    };
    format!("{sort} {:?} op={:?} `{}`{extra}", s.syntax_of(v), s.operator_of_any(v), text_of(s, v))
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
        out = Some(walk(&s, p.ast.decls.len() as u32, p.ast.exprs.len() as u32));
    })
    .unwrap();
    out.unwrap()
}

fn walk(s: &KilnSubject<'_>, ndecl: u32, nexpr: u32) -> Probe {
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
        let mut last_key: Option<(u32, u32, Value)> = None;
        for &c in &kids {
            let key = match c {
                Value::Declaration(_) => s.name_range(c).ok().flatten(),
                _ => s.extent(c).ok().flatten(),
            };
            if let Some(k) = key {
                if let Some((f, lo, pv)) = last_key
                    && f == k.file.0
                    && k.lo < lo
                {
                    problems.push(format!("name-order: {} after {} under {}", label(s, c), label(s, pv), label(s, n)));
                }
                last_key = Some((k.file.0, k.lo, c));
            }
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
    // Every live declaration and expression handle must be a tree node.
    use slip_script::subject::{Declaration, Expression};
    for n in 0..ndecl {
        let v = Value::Declaration(Declaration(n));
        if s.is_live(v) && !seen.contains_key(&v) {
            problems.push(format!("live decl not in tree: {} ({})", label(s, v), s.display(v)));
        }
    }
    for n in 0..nexpr {
        let v = Value::Expression(Expression(n));
        if s.is_live(v) && !seen.contains_key(&v) {
            problems.push(format!("live expr not in tree: {}", label(s, v)));
        }
    }
    // Every written declaration of a referent is a tree node.
    for v in seen.keys() {
        if let Value::Reference(r) = v {
            let e = s.referent(*r);
            if let Ok(ds) = s.declarations(e) {
                for d in ds {
                    if !seen.contains_key(&Value::Declaration(d)) {
                        problems.push(format!("referent decl not in tree: {} -> {}", label(s, *v), label(s, Value::Declaration(d))));
                    }
                }
            }
        }
        if let Value::Declaration(d) = v
            && let Some(e) = s.entity_of_opt(*d)
            && let Ok(ds) = s.declarations(e)
            && !ds.contains(d)
            && s.part_of(*v) != Part::Pattern
        {
            problems.push(format!("entity_of/declarations_of no round trip: {}", label(s, *v)));
        }
    }
    // parameters_of(entity) -> declarations_of(param) must be tree nodes.
    for n in 0..ndecl {
        let e = Value::Entity(slip_script::subject::Entity(n));
        if !s.is_live(e) {
            continue;
        }
        if let Some(ps) = s.parameters(e) {
            for p in ps {
                if let Ok(ds) = s.declarations(p) {
                    for d in ds {
                        if !seen.contains_key(&Value::Declaration(d)) {
                            let tiers = s.name_range(Value::Declaration(d)).ok().flatten().map(|r| s.tiers(r));
                            problems.push(format!(
                                "param decl via parameters() not in tree: fn {} param {} decl {} tiers={tiers:?}",
                                s.display(e), s.display(Value::Entity(p)), label(s, Value::Declaration(d))
                            ));
                        }
                    }
                }
            }
        }
    }
    for n in 0..ndecl {
        let v = Value::Declaration(Declaration(n));
        if s.is_live(v) && !seen.contains_key(&v) {
            let tiers = s.name_range(v).ok().flatten().map(|r| (s.tiers(r), s.declarations_named_at(r).len()));
            let ent = s.entity_of_opt(Declaration(n)).map(|e| s.display(Value::Entity(e)));
            problems.push(format!("non-node live decl detail: #{n} entity={ent:?} tiers/named_at={tiers:?}"));
        }
    }
    // Expressions with a null extent (allowed only for macro nodes).
    for v in seen.keys() {
        if matches!(v, Value::Expression(_)) && matches!(s.extent(*v), Ok(None)) {
            problems.push(format!("null-extent expr: {} parent {}", label(s, *v), s.parent_node_of(*v).map_or("-".into(), |p| label(s, p))));
        }
    }
    // nodes_of order agrees with extent_of order (lo asc, hi desc) within a file.
    for &syn in &Syntax::ALL[1..] {
        let ns = s.nodes_of(syn, None);
        let mut prev: Option<(Value, Range)> = None;
        for &n in &ns {
            if let Ok(Some(r)) = s.extent(n) {
                if let Some((pv, pr)) = prev
                    && pr.file == r.file
                    && (r.lo < pr.lo || (r.lo == pr.lo && r.hi > pr.hi))
                {
                    problems.push(format!("nodes_of order {syn:?}: {} before {}", label(s, pv), label(s, n)));
                }
                prev = Some((n, r));
            }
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
    let Ok(dir) = std::env::var("ZZ_CASES") else { return };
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
    let Ok(dir) = std::env::var("ZZ_DIR") else { return };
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
        let (nb, tb) = s.tree_retained_bytes();
        println!("ZZBYTES nodes_bytes={nb} retained_bytes={tb} B/node={:.1} retained_B/node={:.1}", nb as f64 / n.max(1) as f64, tb as f64 / n.max(1) as f64);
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

#[test]
fn zz_concept_refs() {
    let src = "template <class T> concept Pos = sizeof(T) > 0;\n\
template <Pos T> void c1(T);\n\
void c3(Pos auto x);\n\
template <class T> concept D = requires(T a) { { a } -> Pos; };\n\
template <class T> requires Pos<T> void c5(T);\n\
void c6() { Pos auto v = 1; (void)v; }\n";
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let owned = |_: &[u8]| true;
        let s = KilnSubject::from_snippet(p, &owned).expect("subject");
        let pos = s.lookup(true, &[b"Pos"]);
        for e in pos {
            let refs = s.references_to(e);
            println!("ZZCONCEPT Pos refs={}", refs.len());
            for r in refs {
                println!("ZZCONCEPT  ref `{}`", text_of(&s, Value::Reference(r)));
            }
        }
    })
    .unwrap();
}

#[test]
fn zz_gen() {
    use std::fmt::Write as _;
    use std::time::Instant;
    for n in std::env::var("ZZ_GEN").unwrap_or_else(|_| "5000".into()).split(',').map(|x| x.parse::<usize>().unwrap()) {
        // Shape 1: one function, n statements. Shape 2: n functions with nested blocks and macros.
        for shape in std::env::var("ZZ_SHAPES").unwrap_or_else(|_| "0,1".into()).split(',').map(|x| x.parse::<usize>().unwrap()) {
            let mut src = String::from("#define ADD(a, b) ((a) + (b))\nstruct P { int v; P* n; };\nint f(int a) {\n  int x = 0;\n");
            if shape == 0 {
                for i in 0..n {
                    let _ = writeln!(src, "  x = x + a * {i};");
                }
                src.push_str("  return x;\n}\n");
            } else if shape == 3 {
                src.push_str("  return x;\n}\n");
                for i in 0..n {
                    let _ = writeln!(src, "int g{i}(P* p, int k) {{ if (int y = f(k)) {{ k = y + p->n->v; }} for (int j = 0; j < k; ++j) {{ k += f(j + {i}); }} return k ? k : 0; }}");
                }
            } else if shape == 2 {
                src.push_str("  return x;\n}\n");
                for i in 0..n {
                    let _ = writeln!(src, "int g{i}(P* p, int k) {{ if (int y = f(k)) {{ k = y + p->n->v; }} for (int j = 0; j < k; ++j) {{ k += f(j + {i}); }} return k; }}");
                }
            } else {
                src.push_str("  return x;\n}\n");
                for i in 0..n {
                    let _ = writeln!(src, "int g{i}(P* p, int k) {{ if (int y = f(k)) {{ k = ADD(y, p->n->v); }} for (int j = 0; j < k; ++j) {{ k += f(ADD(j, {i})); }} return k; }}");
                }
            }
            let files = [("main.cpp", src.as_str())];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
            let t_parse = Instant::now();
            parse_with_tables(&snippet, &Extra::default(), |p| {
                let parse_dt = t_parse.elapsed();
                println!("ZZGEN shape={shape} n={n} parse-done {parse_dt:?}");
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let owned = |_: &[u8]| true;
                let s = KilnSubject::from_snippet(p, &owned).expect("subject");
                println!("ZZGEN shape={shape} n={n} parsed in {parse_dt:?} subject at {:?}", t_parse.elapsed());
                let t0 = Instant::now();
                let nodes = s.tree_node_count();
                let build_dt = t0.elapsed();
                println!("ZZGEN shape={shape} n={n} nodes={nodes} parse={parse_dt:?} build={build_dt:?} ns/node={:.0}", build_dt.as_nanos() as f64 / nodes as f64);
            })
            .unwrap();
        }
    }
}

#[test]
fn zz_alias_pattern_links() {
    let src = "template <class T> using AL = T*;\ntemplate <class T> int vt = 1;\n";
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        let ast = p.unit().ast();
        for d in ast.decls.ids() {
            let i = d.index();
            let dt = ast.described_template(d);
            let ti = ast.template_info(d).map(|t| {
                let l = ast.templates.param_list(t.params);
                (t.pattern.map(|x| x.index()), l.r_angle.is_valid(), l.r_angle.to_raw())
            });
            let ext = ast.decl_extent(d).map(|e| (e.full.lo.to_raw(), e.own.lo.to_raw()));
            println!("ZZAL #{i} {:?} described_template={:?} template_info={:?} ext={:?} loc={}", ast.decls.get(d).kind(), dt.map(|x| x.index()), ti, ext, ast.decls.get(d).loc().to_raw());
        }
    })
    .unwrap();
}
