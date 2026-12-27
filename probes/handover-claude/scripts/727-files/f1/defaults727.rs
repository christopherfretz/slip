//! Throwaway: for each use of a default argument, the front end's record.
use slip_kiln::kiln::ast::decl::ParamData;
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::ids::{DeclId, ExprId, RawId};
use slip_kiln::snippet::{Snippet, parse};

fn main() {
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).unwrap();
        for std in ["c++17", "c++20", "c++23"] {
            let files = [("main.cpp", text.as_str())];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
            let out = parse(&snippet, |p| {
                let ast = p.ast;
                let lc = |l| p.sm.line_col(p.sm.spelling_loc(l)).map_or("?".into(), |x| format!("{x:?}"));
                let mut out = format!("errors {} {}\n", p.errors, p.diagnostics);
                for i in 1..=ast.exprs.len() {
                    let e = ExprId::new(u32::try_from(i).unwrap());
                    if ast.exprs.get(e).kind() != ExprKind::CXXDefaultArgExpr {
                        continue;
                    }
                    let q = ast.exprs.default_arg_param(e);
                    let own = ast.decls.param(q).and_then(|x| x.default_arg);
                    let f = ast.decls.get(q).ctx();
                    let index = ast.decls.param(q).map_or(0, |x| x.index);
                    // The default that the function's unit writes: the first declaration's that has one, block-scope ones left out.
                    let unit = f.and_then(|f| {
                        let mut c: Vec<DeclId> = ast.redecls_of(f).collect();
                        c.sort_by_key(|d| d.raw());
                        c.into_iter().filter(|&d| !ast.is_block_scope_extern(d)).find_map(|d| {
                            let l = ast.decls.function(d)?.params;
                            ast.decls.param(ast.lists.iter::<DeclId>(l).nth(usize::from(index))?)?.default_arg
                        })
                    });
                    let pending = ast.decls.param(q).is_some_and(|x| x.flags & ParamData::DEFAULT_ARG_PENDING != 0);
                    out += &format!(
                        "use #{} param {index} of {:?}#{} block {} inst {} pending {pending} default {} at {} same-as-unit {}\n",
                        e.raw(),
                        f.map(|f| ast.decls.get(f).kind()),
                        f.map_or(0, |f| f.raw()),
                        f.is_some_and(|f| ast.is_block_scope_extern(f)),
                        f.is_some_and(|f| ast.instantiated_from(f).is_some()),
                        own.is_some(),
                        own.map_or("-".into(), |x| lc(ast.exprs.get(x).loc())),
                        own.is_some() && own == unit,
                    );
                }
                out
            });
            println!("== {path} {std}\n{}", out.unwrap_or_else(|e| format!("ERR {e}")));
        }
    }
}
