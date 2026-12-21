//! Compare the location query on individual runtime stringization sites.
use kiln_ast::{ExprId, NsCounterfactual, StringLitId, expr::ExprKind};
use kiln_driver::{RequalSession, stringized_literal_kind};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

const CASES: &[(&str, &str)] = &[
    ("free", "check(#v, v)"),
    ("call-operator", "Matcher()(#v, v)"),
    ("if-expression", "if (check(#v, v)) return"),
    ("if-declaration", "if (const bool ok = check(#v, v)) return"),
    ("size", "(void)sizeof(#v)"),
];

fn main() {
    for &(name, receiver) in CASES {
        for (namespace, qualifier) in [("old", "old"), ("acme", "::acme")] {
            let source = format!(
                r"namespace {namespace} {{ int get(int); }}
bool check(const char*, int);
struct Matcher {{ bool operator()(const char*, int) const; }};
#define APPLY(v) {receiver}
#define CALL(x) APPLY({qualifier}::get(x))
void body(int x) {{ CALL(x); }}
"
            );
            let files = [("main.cpp", source.as_str())];
            let snippet = Snippet { main: "main.cpp", files: &files, std: "c++17", include: &[] };
            parse_with_tables(&snippet, &Extra::default(), |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let ast = p.ast;
                let pp = p.unit().pp_record().expect("preprocessing record");
                let session = RequalSession::new(ast, p.sm, pp, &NsCounterfactual::NONE);
                let mut bodies = ast
                    .decls
                    .ids()
                    .filter(|&d| ast.decls.function(d).is_some_and(|f| f.body.is_some()));
                let body = bodies.next().expect("body");
                assert!(bodies.next().is_none());
                let exprs = || (1..=u32::try_from(ast.exprs.len()).unwrap()).map(ExprId::new);
                let mut literals =
                    exprs().filter(|&e| ast.exprs.get(e).kind() == ExprKind::StringLiteral);
                let lit = literals.next().expect("literal");
                assert!(literals.next().is_none());
                let id = StringLitId::try_new(ast.exprs.get(lit).a()).unwrap();
                let value = String::from_utf8_lossy(ast.strings.get(id).1);
                let mut locs = ast.string_token_locs(lit);
                let loc = locs.next().expect("literal location");
                assert!(locs.next().is_none());
                let casts: Vec<_> = exprs()
                    .filter(|&e| {
                        ast.exprs.get(e).kind() == ExprKind::ImplicitCastExpr
                            && ast.exprs.operand(e) == lit
                    })
                    .map(|e| ast.exprs.cast_kind(e))
                    .collect();
                let answer = stringized_literal_kind(&session, loc);
                println!("{name} {body:?} {lit:?} {value:?} {casts:?} {answer:?}");
            })
            .unwrap();
        }
    }
}
