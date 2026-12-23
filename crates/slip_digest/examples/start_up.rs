//! Measurement tool, not for review: the instantiated variables of static or
//! thread storage duration of each unit of a compilation database.
//! usage: `start_up <compile_commands.json>`; one JSON line per unit.
//! With `SLIP_MEASURE_START_UP` set the parse records Kiln's start-up facts.
#![allow(clippy::all, clippy::pedantic, missing_docs)]

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use slip_kiln::kiln::abi::mangle::{self, AnonIds};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind, TlsKind, VarEvalState, VarStorage};
use slip_kiln::kiln::ast::static_init::{StaticDestruction, StaticInit};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::{KilnCheck, ParseOptions, Unit, parse_observer_with};
use slip_model::Phase;

fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                o.push('\\');
                o.push(c);
            }
            c if (c as u32) < 32 => o.push(' '),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// How `d` itself came to be, when it has a template link that says so.
fn link(ast: &Ast, d: DeclId) -> Option<(&'static str, SpecKind)> {
    match ast.templ_link(d).get()? {
        (TemplLinkKind::Specialization, _) => Some(("Specialization", ast.spec_info(d)?.1.kind)),
        (TemplLinkKind::MemberOfSpecialization, _) => {
            Some(("MemberOfSpecialization", ast.member_spec_info(d)?.1.kind))
        }
        _ => None,
    }
}

/// In a template's pattern or a dependent context: no variable of its own.
fn templated(ast: &Ast, d: DeclId) -> bool {
    let mut c = Some(d);
    while let Some(x) = c {
        let n = ast.decls.get(x);
        if n.has(DeclFlags::DEPENDENT_CTX)
            || ast.described_template(x).is_some()
            || matches!(
                n.kind(),
                DeclKind::ClassTemplatePartialSpecialization
                    | DeclKind::VarTemplatePartialSpecialization
            )
        {
            return true;
        }
        c = n.ctx();
    }
    false
}

/// The record that makes `d` instantiated: its own link or the nearest one
/// on the way out. An explicit specialization on the way ends the search.
fn origin(ast: &Ast, d: DeclId) -> Option<String> {
    let mut c = Some(d);
    let mut up = 0;
    while let Some(x) = c {
        for r in ast.redecls_of(x).chain([x]) {
            if let Some((l, k)) = link(ast, r) {
                if k == SpecKind::ExplicitSpecialization {
                    return None;
                }
                let at = if up == 0 { "own".to_owned() } else { format!("{:?}", ast.decls.get(x).kind()) };
                return Some(format!("{at}:{l}/{k:?}"));
            }
        }
        c = ast.decls.get(x).ctx();
        up += 1;
    }
    None
}

fn unit(u: &Unit<'_>) -> String {
    let ast = u.ast();
    let facts = ast.static_init_facts;
    let mut done: HashSet<DeclId> = HashSet::new();
    let (mut rows, mut ordinary, mut ordinary_local) = (Vec::new(), Vec::new(), 0);
    let mut anon = AnonIds::new();
    let mut nth: HashMap<(Option<DeclId>, String), u32> = HashMap::new();
    for d in ast.decls.ids() {
        if !matches!(ast.decls.get(d).kind(), DeclKind::Var | DeclKind::VarTemplateSpecialization) {
            continue;
        }
        let Some(v) = ast.decls.var(d) else { continue };
        let local = ast.is_function_local(d);
        let tls = v.spec.tls() != TlsKind::None;
        if local && !tls && !matches!(v.spec.storage(), VarStorage::Static | VarStorage::Extern) {
            continue;
        }
        if templated(ast, d) || !done.insert(ast.first(d)) {
            continue;
        }
        let all: Vec<DeclId> = ast.redecls_of(d).chain([d]).collect();
        let def = all.iter().copied().find(|&r| ast.is_var_definition(r));
        let ty = ast.decls.get(def.unwrap_or(d)).ty();
        let dep = ty.is_none_or(|t| ast.types.is_dependent(t));
        let fact = ast.static_init_fact(d);
        let used = all.iter().any(|&r| ast.decls.get(r).has(DeclFlags::USED));
        let named = all.iter().any(|&r| ast.decls.get(r).has(DeclFlags::REFERENCED));
        let has_init = all.iter().any(|&r| ast.decls.var(r).is_some_and(|v| v.init.is_some()));
        let empty = matches!(
            fact.map(|f| (f.init, f.destruction)),
            Some((
                StaticInit::Constant | StaticInit::EarlyStatic,
                Some(StaticDestruction::Trivial | StaticDestruction::Constant)
            ))
        );
        let Some(o) = origin(ast, d) else {
            if facts && def.is_some() && !empty {
                if local {
                    ordinary_local += 1;
                    if std::env::var_os("START_UP_CHAIN").is_some() {
                        let mut c = Some(d);
                        while let Some(x) = c {
                            eprint!(" <- {:?} {:?} lambda {}", ast.decls.get(x).kind(), ast.templ_link(x).get(), ast.instantiated_from(x).is_some());
                            c = ast.decls.get(x).ctx();
                        }
                        eprintln!(" {}", slip_digest::display_name(ast, d));
                    }
                } else { ordinary.push(slip_digest::display_name(ast, d)) }
            }
            continue;
        };
        let ce = all.iter().any(|&r| {
            ast.decls.var(r).is_some_and(|v| v.spec.is_constexpr() || v.spec.is_constinit())
        });
        let value = all.iter().any(|&r| {
            ast.decls.var(r).is_some_and(|v| matches!(v.eval.state(), VarEvalState::Value(_)))
        });
        let trivial = ty.is_some_and(|t| ast.types.is_reference(t) || !ast.needs_destruction(t));
        let f = fact.map_or("none".to_owned(), |f| {
            format!("{}/{}", f.init.name(), f.destruction.map_or("undecided", |d| d.name()))
        });
        let first = ast.first(d);
        let sym = if dep {
            String::new()
        } else if local {
            let key = (mangle::enclosing_function(ast, first), mangle::decl_name(ast, first).to_owned());
            let n = nth.entry(key).or_insert(0);
            *n += 1;
            mangle::mangle_static_local(ast, &mut anon, first, *n - 1)
        } else {
            mangle::mangle_decl(ast, &mut anon, first)
        };
        let mut s = String::new();
        let _ = write!(
            s,
            "{{\"sym\":{},\"name\":{},\"kind\":\"{:?}\",\"origin\":{},\"def\":{},\"local\":{local},\"tls\":{tls},\"constexpr\":{ce},\"trivial\":{trivial},\"value\":{value},\"used\":{used},\"named\":{named},\"init\":{has_init},\"dependent\":{dep},\"fact\":{},\"empty\":{empty}}}",
            js(&sym),
            js(&slip_digest::display_name(ast, d)),
            ast.decls.get(d).kind(),
            js(&o),
            def.is_some(),
            js(&f)
        );
        rows.push(s);
    }
    let names: Vec<String> = ordinary.iter().map(|n| js(n)).collect();
    format!(
        "\"facts\":{facts},\"decls\":{},\"vars\":[{}],\"ordinary\":[{}],\"ordinary_local\":{ordinary_local}",
        ast.decls.len(),
        rows.join(","),
        names.join(",")
    )
}

fn main() {
    let db = std::env::args().nth(1).expect("a compilation database");
    let sources = [slip_cdb::plan::Source { name: "c".into(), path: db.into() }];
    let tool = slip_cdb::plan::Tool { slip: "0".into(), kiln: "0".into() };
    let plan = slip_cdb::plan::build(&sources, &KilnCheck, &tool, 1).expect("a plan");
    for x in &plan.excluded {
        println!("{{\"excluded\":{}}}", js(&format!("{x:?}")));
    }
    for o in &plan.observers {
        let mut options = ParseOptions::default();
        options.written = true;
        let main = js(&String::from_utf8_lossy(&o.main.path));
        match parse_observer_with(o, Phase::Map, 1, options, unit) {
            Ok((shard, Some(body))) => println!(
                "{{\"file\":{main},\"status\":\"{:?}\",\"errors\":{},{body}}}",
                shard.outcome.status, shard.outcome.errors
            ),
            Ok((shard, None)) => println!("{{\"file\":{main},\"error\":{}}}", js(&format!("{:?}", shard.outcome))),
            Err(e) => println!("{{\"file\":{main},\"error\":{}}}", js(&e)),
        }
    }
}
