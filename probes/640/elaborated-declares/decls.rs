//! Prints what the front end's tree holds for each class of a program and
//! which lists name it. Copy to `crates/slip_kiln/examples/decls.rs`, then
//! `cargo run -p slip_kiln --example decls -- <file.cpp>...`.

use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::ids::{DeclId, RawId, StmtId};
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::{Ast, decl::DeclKind};
use slip_kiln::snippet::{Snippet, parse};

fn show(ast: &Ast, d: DeclId) -> String {
    let n = ast.decls.get(d);
    let name = match ast.names.view(n.name()) {
        DeclNameView::Identifier(s) => format!(" {}", ast.symbols().as_str(s)),
        _ => String::new(),
    };
    format!("{:?}{name} #{}", n.kind(), d.raw())
}

fn main() {
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).unwrap();
        for std in ["c++17", "c++20", "c++23"] {
            let files = [("main.cpp", text.as_str())];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
            let out = parse(&snippet, |p| {
                let ast = p.ast;
                let mut out = format!("errors {}\n", p.errors);
                let user = |d: DeclId| ast.decls.get(d).loc().is_valid();
                for d in ast.decls.ids().filter(|&d| user(d)) {
                    if ast.decls.get(d).kind() == DeclKind::CXXRecord {
                        let of = |c: Option<DeclId>| c.map_or("-".into(), |c| show(ast, c));
                        out += &format!(
                            "class {}: context {}, lexical context {}\n",
                            show(ast, d),
                            of(ast.decls.get(d).ctx()),
                            of(ast.decls.lexical_ctx(d)),
                        );
                    }
                    let list: Vec<_> = ast.decls.members(d).map(|m| show(ast, m)).collect();
                    if !list.is_empty() {
                        out += &format!("members of {}: {}\n", show(ast, d), list.join(", "));
                    }
                }
                for i in 1..=ast.stmts.len() {
                    let s = StmtId::new(u32::try_from(i).unwrap());
                    if ast.stmts.get(s).kind() == StmtKind::DeclStmt {
                        let l = ast.stmts.decl_stmt_decls(s);
                        let list: Vec<_> =
                            ast.lists.iter::<DeclId>(l).map(|d| show(ast, d)).collect();
                        out += &format!("declaration statement: {}\n", list.join(", "));
                    }
                }
                out
            });
            println!("## {path} {std}\n{}", out.unwrap());
        }
    }
}
