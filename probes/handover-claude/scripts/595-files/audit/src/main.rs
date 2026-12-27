// Throwaway: the audit of tests/subject_tree.rs over a real unit, counting.
use slip_kiln::kiln::ast::expr_extent::WrittenExtents;
use slip_kiln::kiln::ast::stmt_extent::StmtExtents;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
use slip_script::kiln_subject::KilnSubject;
use slip_script::subject::{Declaration, Expression, Range, Statement, Subject, Value};
use slip_script::syntax::{Part, Syntax};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

fn rss() -> u64 {
    std::fs::read_to_string("/proc/self/status").unwrap().lines().find(|l| l.starts_with("VmRSS")).unwrap().split_whitespace().nth(1).unwrap().parse().unwrap()
}
fn peak() -> u64 {
    std::fs::read_to_string("/proc/self/status").unwrap().lines().find(|l| l.starts_with("VmHWM")).unwrap().split_whitespace().nth(1).unwrap().parse().unwrap()
}
type Tally = HashMap<String, (u32, Vec<String>)>;
fn hit(t: &mut Tally, k: String, s: impl FnOnce() -> String) {
    let e = t.entry(k).or_default();
    e.0 += 1;
    if e.1.len() < 12 { e.1.push(s()); }
}
fn show(title: &str, t: Tally) {
    println!("-- {title}:");
    let mut v: Vec<_> = t.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    for (k, (n, s)) in v.iter().take(40) { println!("  {n:6} {k}"); for s in s { println!("           {s}"); } }
}
fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let clauses = args[0] != "off";
    let parse_only = args[0] == "parse";
    let quick = args[0] == "quick" || args[0] == "off";
    let dir = args[1].clone();
    args.drain(0..2);
    let observer = Observer { id: Digest([5; 32]),
        command: Command { directory: dir.into_bytes(), argv: args.iter().map(|a| a.as_bytes().to_vec()).collect(), env: vec![] },
        language: Language::Cxx, main: FileRef { path: vec![], size: 0, content: Digest([0; 32]) }, cost_hint: 1, origins: vec![Origin { configuration: 0, entry: 0 }] };
    let mut o = slip_kiln::ParseOptions::default();
    o.written = true; o.pp_record = true; o.lookups = true; o.clause_extents = clauses;
    let t0 = Instant::now();
    slip_kiln::parse_observer_with(&observer, Phase::Map, 0, o, |unit| {
        let parse = t0.elapsed();
        let owned = |_: &[u8]| true;
        let r0 = rss();
        println!("parse {parse:?} rss {r0} kB peak {} kB clauses {clauses}", peak());
        if !clauses || parse_only { return; }
        let t = Instant::now();
        let s = KilnSubject::new(unit, &owned).expect("tables");
        let t_new = t.elapsed();
        let t = Instant::now();
        let c = s.tree_census();
        let t_tree = t.elapsed();
        let r1 = rss();
        println!("subject {t_new:?} tree {t_tree:?} rss {r1} kB (+{}) census {c:?}", r1 - r0);
        let all: Vec<Value> = Syntax::ALL.iter().flat_map(|&x| s.nodes(x, None)).collect();
        let t = Instant::now();
        let mut exact = 0;
        for &v in &all { if let Ok(Some(_)) = s.extent(v) { exact += 1; } }
        println!("extents {:?} exact {exact} of {}", t.elapsed(), all.len());
        let t = Instant::now();
        let mut n = 0;
        for &v in &all { n += s.children(v, None).len(); let _ = (s.parent_node(v), s.part(v)); }
        println!("children of all {:?} ({n})", t.elapsed());
        if quick { return; }
        let ast = unit.ast();
        let text = |r: Range| { let t = String::from_utf8_lossy(s.text(r)).replace('\n', "\\n"); if t.chars().count() > 100 { format!("{} ... {}", t.chars().take(60).collect::<String>(), t.chars().rev().take(30).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { t } };
        let toks = unit.tokens();
        let sp = |x: slip_kiln::kiln::source::Span| slip_kiln::ranges::file_range_of_tokens(&toks, x.lo, x.hi).map(|r| r.lo..r.hi);
        if std::env::var("DECLS").is_ok() {
            let _ = sp;
            for (d, x) in ast.decl_extents.iter() {
                println!("{:?} full==own {} full.lo==own.lo {} full.hi==own.hi {} end {:?} ctx {:?} body {} node {} {}", ast.decls.get(d).kind(), x.full == x.own, x.full.lo == x.own.lo, x.full.hi == x.own.hi, x.end, ast.decls.get(d).ctx().map(|c| c.index()), x.body.lo.is_valid(), Syntax::ALL.iter().any(|&q| s.nodes(q, None).contains(&Value::Declaration(Declaration(d.index())))), s.display(Value::Declaration(Declaration(d.index()))));
            }
        }
        let mut viol = Tally::new();
        let name = |v: Value| format!("{}/{}", s.syntax(v).name(), s.part(v).name());
        let mut nulls = Tally::new();
        for &v in &all {
            let own = s.extent(v).unwrap();
            if own.is_none() { hit(&mut nulls, s.syntax(v).name().to_string(), || s.display(v)); }
            let mut single: HashSet<Part> = HashSet::new();
            let mut before: Option<(Range, Value)> = None;
            for c in s.children(v, None) {
                if s.parent_node(c) != Some(v) { hit(&mut viol, format!("PARENT {}", name(c)), || s.display(v)); }
                if !s.part(c).is_list() && !single.insert(s.part(c)) { hit(&mut viol, format!("TWO {} in {}", name(c), name(v)), || s.display(v)); }
                if s.syntax(c) == Syntax::Attribute { continue; }
                let Some(r) = s.extent(c).unwrap() else { continue };
                if s.tiers(r).is_none() { hit(&mut viol, format!("TIERS {}", name(c)), || text(r)); }
                if let Some(p) = own { if p.file != r.file || r.lo < p.lo || p.hi < r.hi { hit(&mut viol, format!("OUTSIDE {} in {}", name(c), name(v)), || format!("{} ## {}   @{}", text(r), text(p), s.display(v))); } }
                if let Some((b, x)) = before && b.file == r.file && r.lo < b.hi { hit(&mut viol, format!("ORDER {} after {} in {}", name(c), name(x), name(v)), || format!("{} ## {}  @{}", text(b), text(r), s.display(c))); }
                before = Some((r, c));
            }
        }
        show("violations", viol);
        show("no extent", nulls);
        let have: HashSet<Value> = all.iter().copied().collect();
        let ex = StmtExtents::from_exprs(ast, WrittenExtents::new(ast));
        let toks = unit.tokens();
        let at = |a, b| slip_kiln::ranges::file_range_of_tokens(&toks, a, b).map(|r| { let sm = toks.sm(); let t = &sm.text(r.file)[r.lo as usize..r.hi as usize]; let lc = r.lo; let pre: String = sm.text(r.file)[..lc as usize].chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect(); let post: String = sm.text(r.file)[r.hi as usize..].chars().take(50).collect(); format!("{}:{}  {}<<{}>>{}", sm.file_name(r.file).rsplit('/').next().unwrap(), sm.text(r.file)[..lc as usize].matches('\n').count() + 1, pre.replace('\n', "\\n"), t.chars().take(80).collect::<String>().replace('\n', "\\n"), post.replace('\n', "\\n")) }).unwrap_or_else(|| "?".into());
        let mut miss = Tally::new();
        let fr = |e| ex.exprs().get(e).and_then(|(a, b)| slip_kiln::ranges::file_range_of_tokens(&toks, a, b)).map(|r| (r.file, r.lo, r.hi));
        let node_ranges: HashSet<_> = all.iter().filter_map(|v| if let Value::Expression(x) = v { slip_kiln::kiln::ast::ExprId::try_new(x.0).and_then(fr) } else { None }).collect();
        let names: HashSet<_> = ast.decl_extents.iter().filter_map(|(_, x)| slip_kiln::ranges::file_range_of_tokens(&toks, x.name.lo, x.name.lo)).map(|r| (r.file, r.lo)).collect();
        let mut n_e = 0;
        for e in slip_kiln::kiln::ast::dump::written_exprs(ast) {
            let Some((a, b)) = ex.exprs().get(e) else { continue };
            n_e += 1;
            let w = Some(e.index());
            if w.is_some_and(|w| have.contains(&Value::Expression(Expression(w)))) { continue }
            let r = fr(e);
            let tag = match r { None => "NO RANGE ", Some(r) if node_ranges.contains(&r) => "SAME RANGE ", Some(r) if names.contains(&(r.0, r.1)) => "NAME OF A DECLARATION ", _ => "" };
            hit(&mut miss, format!("{}expr {:?}{}", tag, ast.exprs.get(e).kind(), if w.is_none() { " (unwritten)" } else { "" }), || at(a, b));
        }
        for x in slip_kiln::kiln::ast::dump::written_stmts(ast) {
            let Some((a, b)) = ex.get(x) else { continue };
            if !have.contains(&Value::Statement(Statement(x.index()))) { hit(&mut miss, format!("stmt {:?}", ast.stmts.get(x).kind()), || at(a, b)); }
        }
        for (d, x) in ast.decl_extents.iter() {
            if have.contains(&Value::Declaration(Declaration(d.index()))) { continue }
            hit(&mut miss, format!("decl {:?}", ast.decls.get(d).kind()), || at(x.full.lo, x.full.lo));
        }
        println!("listed exprs {n_e}");
        show("listed, not reached", miss);
    }).expect("parse").1.expect("ran");
}
