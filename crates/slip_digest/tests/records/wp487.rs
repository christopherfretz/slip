//! Kiln AST §16.10 and sema-templates §6.4, Slip digest §11.4.
use slip_kiln::kiln::ast::{DeclId, decl::ParamData};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

#[path = "../../../../tests/common/wp487.rs"]
mod inputs;
use inputs::Case;

// Read the pair from the first declaration independently of the verdict.
// The pattern also has a parameter named x, so require the instantiated owner.
fn check_pair(source: &str, args: &[&str], owner: &str, position: usize, materialized: bool) {
    let files = [("a.cpp", source)];
    let snippet = Snippet { files: &files, main: "a.cpp", include: &[""], std: "c++20" };
    let extra = Extra { args, ..Extra::default() };
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let ast = p.ast;
        let pairs: Vec<_> = ast
            .decls
            .ids()
            .filter_map(|d| {
                let f = ast.decls.function(d)?;
                if ast.first(d) != d || slip_digest::display_name(ast, d) != owner {
                    return None;
                }
                let x = ast.lists.iter::<DeclId>(f.params).nth(position)?;
                let param = ast.decls.param(x)?;
                Some((
                    param.default_arg.is_some(),
                    param.flags & ParamData::DEFAULT_ARG_PENDING != 0,
                ))
            })
            .collect();
        assert_eq!(pairs, [(materialized, true)], "{owner} {args:?}: {source}");
    })
    .unwrap();
}

#[test]
fn wp487_enable_if_records_the_first_declarations_default_pair() {
    for case in [
        Case::Read,
        Case::Plain,
        Case::Unread,
        Case::False,
        Case::Loses,
        Case::Variadic,
        Case::Dropped,
    ] {
        let (owner, position) = case.slot();
        let materialized = !matches!(case, Case::Variadic | Case::Dropped);
        for source in case.images() {
            for arg in ["-fclang-compat=19", "-fclang-compat=22"] {
                check_pair(&source, &[arg], owner, position, materialized);
            }
        }
    }
}
