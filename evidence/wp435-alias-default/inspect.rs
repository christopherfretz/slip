use slip_digest::{Detail, Options, ReadOnly};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::keys::RuleTable;

fn main() {
    let file = std::env::args().nth(1).expect("fixture path");
    let source = std::fs::read_to_string(file).unwrap();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let snippet = Snippet {
                files: &[("repro.cpp", &source)],
                main: "repro.cpp",
                include: &[],
                std: "c++20",
            };
            parse_with_tables(&snippet, &Extra { args: &["-fclang-compat=19"], ..Extra::default() }, |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let input = slip_digest::Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &|id| p.path(id).unwrap_or("").as_bytes().to_vec(),
                    inclusions: Some(p.inclusions()),
                };
                let options = Options {
                    rules: &RuleTable::empty(),
                    read_only: ReadOnly::EVERY_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: false,
                    reach_net: false,
                    owned_lists: false,
                };
                let out = slip_digest::digest(&input, &options);
                for (key, causes) in out.all_causes {
                    if causes.iter().any(|c| c.to_string().contains("spelling/")) {
                        let (_, name) = out.names.iter().find(|(k, _)| *k == key).unwrap();
                        println!("Slip {name}: {causes:?}");
                    }
                }
                let ast = p.ast;
                let refs = &ast.written_refs;
                let name = |d| {
                    let id = ast.decls.get(d).name().as_ident().unwrap();
                    p.unit().interner().as_str(id)
                };
                for (id, key) in refs.subst_keys() {
                    let owner = name(key.template);
                    if owner != "visit_t" && !(owner == "get_t" && key.parameter().is_some()) {
                        continue;
                    }
                    let items = refs.subst_spellings(ast, id);
                    println!("Kiln {owner} {:?} {id:?}, account {:?}, spellings {items:?}", key.kind, key.unaccounted());
                    if let Some(spelling) = refs.subst_spelling(id) {
                        if owner == "visit_t" && spelling.root.is_some() {
                            let canonical = refs.subst_root(id)[0].as_type().unwrap();
                            let written = spelling.root.unwrap();
                            for q in [canonical, written] {
                                println!("  ROOT {q:?} canonical {:?}", ast.types.canonical(q));
                                dump(ast, q, 0, &mut Default::default());
                            }
                        }
                        if owner == "get_t" {
                            println!(" DEFAULT parameter index {:?}",
                                key.parameter().and_then(|d| ast.template_parm(d)).map(|q| q.index));
                            for q in refs.subst_root(id).iter().filter_map(|r| r.as_args())
                                .flat_map(|a| ast.types.args(a))
                                .filter_map(|v| match v.view() { ArgView::Type(q) => Some(q), _ => None })
                            {
                                dump(ast, q, 0, &mut Default::default());
                            }
                        }
                        println!("  record {spelling:?}");
                        println!("  root slots {:?}", refs.subst_root(id));
                        println!("  canonical arguments {:?}", ast.types.args(key.args).iter().map(|a| a.view()).collect::<Vec<_>>());
                        println!("  sugared arguments {:?}", ast.types.args(spelling.args).iter().map(|a| a.view()).collect::<Vec<_>>());
                    }
                    for dep in refs.subst_delegations(id) {
                        println!("  -> {} {:?} {:?}", name(dep.template), dep.kind, refs.subst_delegation_key(*dep));
                    }
                }
            }).unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

use slip_kiln::kiln::ast::{Ast, QualType};
use slip_kiln::kiln::ast::types::{TypeView, Nns, ArgView, TemplateName};

fn dump(ast: &Ast, q: QualType, indent: usize, seen: &mut std::collections::HashSet<QualType>) {
    let types = &ast.types;
    let view = types.view(q.ty());
    let i = indent * 2;
    if !seen.insert(q) {
        println!("{:i$}{q:?} shared", "");
        return;
    }
    println!("{:i$}{q:?} {:?} {view:?}", "", types.canonical(q));
    match view {
        TypeView::TemplateSpecialization { name, args, underlying, alias } => {
            if let TemplateName::Template(d) = types.template_name_view(name) {
                let s = ast.decls.get(d).name().as_ident().unwrap();
                let owner = ast.symbols().as_str(s);
                println!("{:i$}  template {owner} {d:?}, alias={alias}", "");
                if owner == "get_t" {
                    let converted = types.alias_converted(q.ty(), args);
                    println!("{:i$}  alias_converted={:?}", "", types.args(converted).iter().map(|a| a.view()).collect::<Vec<_>>());
                }
            }
            for a in types.args(args) {
                println!("{:i$}  {:?}", "", a.view());
                match a.view() {
                    ArgView::Type(t) => dump(ast,t,indent+2,seen),
                    ArgView::Expr { expr, .. } => {
                        println!("{:i$}  arg expression {:?}", "", ast.exprs.get(expr));
                    }
                    _ => {}
                }
            }
            if let Some(t) = underlying {
                println!("{:i$}  underlying", "");
                dump(ast,t,indent+2,seen);
            }
        }
        TypeView::DependentName {nns, ..}
        | TypeView::DependentTemplateSpecialization {nns,..}
        | TypeView::Elaborated {nns: Some(nns),..} => {
            if let Nns::Type {ty,..} = types.nns_view(nns) {
                dump(ast,ty,indent+1,seen);
            }
        }
        TypeView::LValueRef(t)
        | TypeView::RValueRef(t)
        | TypeView::SubstTemplateTypeParm {replacement:t,..}
        | TypeView::PackExpansion {pattern:t,..} => dump(ast,t,indent+1,seen),
        _ => {}
    }
}
