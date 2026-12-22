//! The location query is an observation, independent of the verification
//! verdict. The CLI tests run the same four inputs through migration.
#[path = "../../../../tests/common/wp549.rs"]
mod matchers;

use super::with_unit;
use kiln_driver::{RequalSession, StringizedKind, stringized_literal_kind};
use slip_kiln::kiln::ast::{ExprId, NsCounterfactual, expr::ExprKind};
use slip_kiln::kiln::pp::{MadeKind, Origin};

fn observe(reader: &str, holder: &str, kind: StringizedKind) {
    let main = format!("#include \"def.h\"\n{reader}");
    let files = [("def.h", matchers::HEADER.as_bytes()), ("m.cpp", main.as_bytes())];
    let answer = with_unit(holder, &files, "m.cpp", false, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let pp = unit.pp_record().unwrap();
        let session = RequalSession::new(ast, sm, pp, &NsCounterfactual::NONE);
        let mut records = Vec::new();
        for raw in 1..=ast.exprs.len() {
            let e = ExprId::new(u32::try_from(raw).unwrap());
            if ast.exprs.get(e).kind() != ExprKind::StringLiteral {
                continue;
            }
            for loc in ast.string_token_locs(e) {
                let mut at = loc;
                while let Origin::Arg { from, .. } = pp.origin(sm, at) {
                    at = from;
                }
                if !matches!(pp.origin(sm, at), Origin::Made { kind: MadeKind::Stringize, .. }) {
                    continue;
                }
                let (file, pos) = sm.offset_of(sm.expansion_loc(loc)).unwrap();
                assert_eq!(Some(file), unit.main_file());
                let owners: Vec<_> = ast
                    .decl_extents
                    .iter()
                    .filter_map(|(id, ext)| {
                        let (start, lo) = sm.offset_of(ext.body.lo)?;
                        let (end, hi) = sm.offset_of(ext.body.hi)?;
                        if start != file || end != file || !(lo..hi).contains(&pos) {
                            return None;
                        }
                        Some(ast.symbols().as_str(ast.decls.get(id).name().as_ident()?).to_owned())
                    })
                    .collect();
                records.push((owners, stringized_literal_kind(&session, loc)));
            }
        }
        records
    });
    assert_eq!(answer, [(vec![holder.to_owned()], kind)]);
}

#[test]
fn wp549_nested_argument_holder() {
    observe(matchers::NESTED, "body", StringizedKind::Unknown);
}

#[test]
fn wp549_preceding_lambda_holder() {
    observe(matchers::BEFORE, "before", StringizedKind::Unknown);
}

#[test]
fn wp549_return_then_lambda_holder() {
    observe(matchers::AFTER, "after", StringizedKind::Unknown);
}

#[test]
fn wp549_plain_lvalue_holder() {
    observe(matchers::PLAIN, "plain", StringizedKind::Unknown);
}

// Pass the delivered location, even when a macro forwards the stringized
// token to a second macro. An unrecognized location always gives Unknown.
#[test]
fn wp549_the_record_distinguishes_a_direct_pointer_argument_from_sizeof() {
    observe(
        "#define FORWARD(x) observe(x)\n#define TEXT(x) FORWARD(#x)\nvoid direct() { TEXT(1); }",
        "direct",
        StringizedKind::Decays,
    );
    observe(
        "#define LEN(x) sizeof(#x)\nint measured() { return LEN(1); }",
        "measured",
        StringizedKind::LengthObserved,
    );
}
