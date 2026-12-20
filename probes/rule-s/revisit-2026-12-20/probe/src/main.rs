// Throwaway probe: prototype of the ownership ("taint") pack guard.
use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeView;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

fn is_pack(ast: &Ast, d: DeclId) -> bool {
    ast.template_parm(d).is_some_and(|p| p.pack)
        || ast
            .decls
            .get(d)
            .ty()
            .is_some_and(|t| matches!(ast.types.view(t.ty()), TypeView::PackExpansion { .. }))
}

/// Kiln's owner edges of `d`, as a set (the union).
fn abl(k: &str) -> bool {
    std::env::var("PROBE_ABLATE").is_ok_and(|v| v.split(',').any(|x| x == k))
}

fn owners(ast: &Ast, d: DeclId) -> Vec<DeclId> {
    let mut v = Vec::new();
    let to = ast.written_refs.text_owner(d);
    if to != d && !abl("text_owner") {
        v.push(to);
    }
    if let Some(o) = ast.closure_owner(d)
        && !abl("closure_owner")
    {
        v.push(o);
    }
    if let Some(c) = ast.decls.get(d).ctx()
        && !abl("ctx")
    {
        v.push(c);
    }
    if let Some(c) = ast.decls.lexical_ctx(d)
        && !abl("lexical")
    {
        v.push(c);
    }
    v.sort();
    v.dedup();
    v
}

#[derive(Default)]
struct Taint {
    tainted: HashMap<DeclId, String>,
    seen: HashSet<DeclId>,
    poison: Vec<String>,
}

impl Taint {
    fn up(&mut self, ast: &Ast, start: DeclId, cause: &str) {
        let mut stack = vec![start];
        while let Some(x) = stack.pop() {
            if !self.seen.insert(x) {
                continue;
            }
            if ast.template_parm(x).is_some() {
                self.poison.push(format!("walk arrives at template parameter #{}: {cause}", x.index()));
                continue;
            }
            let key = if abl("first") { x } else { ast.first(x) };
            self.tainted.entry(key).or_insert_with(|| cause.to_string());
            let o = owners(ast, x);
            if o.is_empty() && ast.decls.get(x).kind() != DeclKind::TranslationUnit {
                self.poison.push(format!("walk ends at #{} (no owner): {cause}", x.index()));
            }
            stack.extend(o);
        }
    }
}

fn pattern_chain(ast: &Ast, mut d: DeclId) -> Vec<DeclId> {
    let mut out = vec![d];
    for _ in 0..64 {
        if let Some(p) = ast.templates.instantiated_from_map(d)
            && p != d
        {
            d = p;
            out.push(d);
            continue;
        }
        if let Some((_, info)) = ast.spec_info(d) {
            let pat = ast.template_info(info.from).and_then(|t| t.pattern).unwrap_or(info.from);
            if pat != d {
                d = pat;
                out.push(d);
                continue;
            }
        }
        if let Some((_, info)) = ast.member_spec_info(d)
            && info.instantiated_from != d
        {
            d = info.instantiated_from;
            out.push(d);
            continue;
        }
        break;
    }
    out
}

fn load(dir: &std::path::Path, prefix: &str, out: &mut Vec<(String, String)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().into_string().unwrap_or_default();
        let v = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        let Ok(md) = std::fs::metadata(&p) else { continue };
        if md.is_dir() {
            load(&p, &v, out);
        } else if let Ok(s) = std::fs::read_to_string(&p) {
            out.push((v, s));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let std_ = &args[1];
    let dir = &args[2];
    let verbose = std::env::var("PROBE_VERBOSE").is_ok();
    let mut files: Vec<(String, String)> = Vec::new();
    load(std::path::Path::new(dir), "", &mut files);
    let mut inc: Vec<String> = Vec::new();
    for (i, sys) in args[3..].iter().enumerate() {
        let p = format!("sys{i}");
        load(std::path::Path::new(sys), &p, &mut files);
        inc.push(p);
    }
    files.sort();
    let fr: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let incr: Vec<&str> = inc.iter().map(String::as_str).collect();
    let snippet = Snippet { files: &fr, main: "m.cpp", include: &incr, std: std_ };
    let defs_text = std::env::var("PROBE_DEFINES").ok().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let defs: Vec<&str> = defs_text.lines().filter(|l| !l.is_empty()).collect();
    let extra = Extra { defines: &defs, ..Extra::default() };
    parse_with_tables(&snippet, &extra, |parsed| {
        let ast = parsed.ast;
        let sm = parsed.sm;
        println!("errors {} {}", parsed.errors, parsed.diagnostics.lines().take(12).collect::<Vec<_>>().join("\n"));
        let at = |loc| {
            let loc = sm.expansion_loc(loc);
            match (sm.offset_of(loc), sm.line_col(loc)) {
                (Some((f, _)), Some(lc)) => {
                    format!("{}:{}:{}", parsed.path(f).unwrap_or("?"), lc.line, lc.col)
                }
                _ => "?".to_string(),
            }
        };
        let desc = |d: DeclId| {
            let n = ast.decls.get(d);
            format!("#{} {} `{}` @{}", d.index(), n.kind().name(), slip_digest::display_name(ast, d), at(n.loc()))
        };
        let mut t = Taint::default();
        let (mut rows, mut rows_none, mut m1a, mut m1b, mut m1c, mut tp_noctx) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
        // M2: rows naming a pack.
        for (_, r) in ast.written_refs.iter() {
            if r.entity.is_some_and(|d| is_pack(ast, d)) && !abl("row") {
                rows += 1;
                match r.enclosing {
                    None => {
                        rows_none += 1;
                        t.poison.push(format!("row without enclosing @{}", at(r.range.lo)));
                    }
                    Some(h) => t.up(ast, h, &format!("M2 row @{}", at(r.range.lo))),
                }
            }
        }
        // M1: declarations.
        let mut listed: HashSet<DeclId> = HashSet::new();
        for d in ast.decls.ids() {
            if is_pack(ast, d) {
                if ast.template_parm(d).is_some() {
                    m1b += 1;
                    let n = ast.decls.get(d);
                    let mut any = false;
                    for o in [n.ctx(), ast.decls.lexical_ctx(d)].into_iter().flatten() {
                        any = true;
                        if std::env::var("PROBE_CTX_ROUTE").is_err() { continue; }
                        t.up(ast, o, &format!("M1 template parameter pack (context) {}", desc(d)));
                    }
                    if !any {
                        tp_noctx += 1;
                        t.poison.push(format!("template parameter pack without context {}", desc(d)));
                    }
                } else if !abl("decl") {
                    m1a += 1;
                    t.up(ast, d, &format!("M1 pack declaration {}", desc(d)));
                }
            }
            // The head of `d` declares a pack: `d`'s owners hold it.
            let head = ast
                .described_template(d)
                .and_then(|tm| ast.template_info(tm))
                .map(|i| i.params)
                .or_else(|| ast.partial_spec_info(d).map(|(_, i)| i.params));
            if let Some(head) = head
                && !abl("head")
            {
                let mut ps: Vec<DeclId> = ast.lists.iter::<DeclId>(ast.templates.param_list(head).params).collect();
                let mut i = 0;
                while i < ps.len() {
                    if let Some(l) = ast.template_parm(ps[i]).and_then(|p| p.params)
                        && !abl("nested")
                    {
                        ps.extend(ast.lists.iter::<DeclId>(ast.templates.param_list(l).params));
                    }
                    i += 1;
                }
                listed.extend(ps.iter().copied());
                if ps.iter().any(|&p| ast.template_parm(p).is_some_and(|i| i.pack)) {
                    m1c += 1;
                    for o in owners(ast, d) {
                        t.up(ast, o, &format!("M1 head of {} declares a pack", desc(d)));
                    }
                }
            }
        }
        let unlisted: Vec<DeclId> = ast
            .decls
            .ids()
            .filter(|&d| ast.template_parm(d).is_some_and(|p| p.pack) && !listed.contains(&d))
            .collect();
        println!(
            "census: rows={rows} rows_without_enclosing={rows_none} pack_decls={m1a} tparm_packs={m1b} tparm_no_ctx={tp_noctx} heads_with_pack={m1c} tparm_packs_not_in_a_described_head={} tainted={} poison={}",
            unlisted.len(),
            t.tainted.len(),
            t.poison.len()
        );
        for p in t.poison.iter().take(20) {
            println!("  POISON {p}");
        }
        if verbose {
            for d in unlisted.iter().take(40) {
                let n = ast.decls.get(*d);
                println!("  unlisted {} ctx={}", desc(*d), n.ctx().map(desc).unwrap_or_default());
            }
        }
        let (mut acc, mut refd, mut specs) = (0u32, 0u32, 0u32);
        for d in ast.decls.ids() {
            let n = ast.decls.get(d);
            if !n.kind().is_function() && n.kind() != DeclKind::CXXRecord {
                continue;
            }
            let mut chain = pattern_chain(ast, d);
            let is_spec = chain.len() > 1;
            if abl("e_only") {
                chain.truncate(1);
            }
            if abl("pattern_only") && chain.len() > 1 {
                chain.remove(0);
            }
            if abl("origin_only") && chain.len() > 1 {
                chain = vec![*chain.last().unwrap()];
            }
            let cause = chain.iter().find_map(|&c| t.tainted.get(&if abl("first") { c } else { ast.first(c) }).map(|s| (c, s)));
            if is_spec && n.misc().is_definition() {
                specs += 1;
                if cause.is_some() || !t.poison.is_empty() { refd += 1 } else { acc += 1 }
            }
            let in_main = sm.offset_of(sm.expansion_loc(n.loc())).is_some_and(|(f, _)| parsed.path(f).is_some_and(|p| !p.starts_with("sys")));
            if in_main && (is_spec || verbose) {
                let v = match cause {
                    Some((c, s)) => format!("REFUSE pack (root #{}: {s})", c.index()),
                    None if !t.poison.is_empty() => "REFUSE pack (poison)".to_string(),
                    None => "accept".to_string(),
                };
                println!("  {} spec={} def={} -> {v}", desc(d), is_spec, n.misc().is_definition());
            }
        }
        println!("specialised function definitions: {specs} accepted {acc} refused {refd}");
    })
    .unwrap();
}
