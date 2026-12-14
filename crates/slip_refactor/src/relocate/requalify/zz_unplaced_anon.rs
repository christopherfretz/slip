//! Review probe: does the anonymous-wrap certificate still refuse a cut whose
//! opening holds a member Kiln cannot place?

use slip_kiln::ParseOptions;
use slip_kiln::tree::Tree;

use super::retained::certify_anonymous_wraps;
use crate::case_scratch::Scratch;
use crate::relocate::wrap::WrapRun;

const TAIL: &str = "int moving() { return 0; }\nint last() { return 0; }\n";

fn shapes() -> Vec<(&'static str, String, Vec<(&'static str, &'static str)>)> {
    vec![
        ("plain", String::new(), vec![]),
        (
            "open_inc",
            "#include \"open.inc\"\n  return 1;\n}\n".into(),
            vec![("open.inc", "int split_head() {\n")],
        ),
        (
            "close_inc",
            "int split_tail() {\n#include \"close.inc\"\n".into(),
            vec![("close.inc", "  return 1;\n}\n")],
        ),
        (
            "whole_inc",
            "#include \"whole.inc\"\n".into(),
            vec![("whole.inc", "int whole() { return 1; }\n")],
        ),
        ("static_assert", "static_assert(sizeof(int) > 0, \"\");\n".into(), vec![]),
        ("empty", ";\n".into(), vec![]),
        ("macro_decl", "#define DECL(n) int n() { return 3; }\nDECL(viamacro)\n".into(), vec![]),
        (
            "macro_halves",
            "#define OPEN int opened() {\n#define CLOSE return 4; }\nOPEN CLOSE\n".into(),
            vec![],
        ),
        ("macro_head", "#define HEAD(n) int n() {\nHEAD(headed) return 5; }\n".into(), vec![]),
        ("macro_tail", "#define TAIL_ return 6; }\nint tailed() { TAIL_\n".into(), vec![]),
        ("extern_c", "extern \"C\" { int c_fn(); }\n".into(), vec![]),
        (
            "spec",
            "template <class T> int tf() { return 0; }\ntemplate <> int tf<int>() { return 1; }\n"
                .into(),
            vec![],
        ),
        ("guide", "template <class T> struct G { G(T) {} };\nG(char) -> G<int>;\n".into(), vec![]),
        ("anon_union", "static union { int au; };\n".into(), vec![]),
        ("asm", "asm(\"\");\n".into(), vec![]),
    ]
}

#[test]
fn zz_review_anonymous_wrap_certificate_with_unplaced_member() {
    let mut report = Vec::new();
    for (name, shape, extra) in shapes() {
        let header =
            format!("#pragma once\nnamespace legacy {{\nnamespace {{\n{shape}{TAIL}}}\n}}\n");
        let main = "#include \"lookup.h\"\nint use_it() { return 0; }\n";
        let scratch = Scratch::in_test_root_or_temp(&format!("zz-unplaced-{name}")).unwrap();
        let mut files: Vec<(&str, &[u8])> =
            vec![("main.cpp", main.as_bytes()), ("lookup.h", header.as_bytes())];
        files.extend(extra.iter().map(|(p, b)| (*p, b.as_bytes())));
        let tree = Tree::new(&scratch, "zz", &files).unwrap();
        let observer = tree.observer("main.cpp", "c++17", &["-fclang-compat=19"]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let (_, result) = tree
            .parse(&observer, &opts, |unit| {
                let errors = unit.errors();
                let ast = unit.ast();
                let sm = unit.sm();
                let mut defs = ast.namespace_defs();
                let root = defs.next().unwrap();
                let inner = defs.next().unwrap();
                let moving = ast.symbols().intern("moving");
                let member = ast
                    .decls
                    .members(inner.decl)
                    .find(|&d| ast.decls.get(d).name().as_ident() == Some(moving))
                    .unwrap();
                let range = ast.decl_extents.get(member).unwrap().full;
                let offset = |loc| u64::from(sm.offset_of(loc).unwrap().1);
                let run = WrapRun {
                    lo: offset(range.lo),
                    hi: offset(range.hi),
                    extent: range,
                    openings: vec![root.decl, inner.decl],
                };
                let cert = certify_anonymous_wraps(unit, root.decl, b"mason", &[run]);
                let unplaced = unplaced(unit, [root.decl, inner.decl], range);
                // The pre-pin contract: a cut whose opening holds a member Kiln
                // cannot place is refused (Kiln WP-5162 R3 now builds the session
                // and lists the member in `unplaced_members()` instead).
                assert!(
                    unplaced == "[]" || cert.is_err(),
                    "{name}: anonymous wrap certified with unplaced members {unplaced}"
                );
                format!(
                    "{name}: errors={errors} certify={:?} unplaced={unplaced}",
                    cert.map_err(|r| (r.reason, r.decl))
                )
            })
            .unwrap();
        report.push(result.unwrap());
    }
    for line in &report {
        eprintln!("ZZ {line}");
    }
}

fn unplaced(
    unit: &slip_kiln::Unit<'_>,
    openings: [slip_kiln::kiln::ast::ids::DeclId; 2],
    range: slip_kiln::kiln::source::Span,
) -> String {
    use slip_kiln::kiln::requal::{OpeningWrapSegment, RequalSession, SplitSide};
    let mut segments = Vec::new();
    for (start, end, side) in [
        (None, Some(range.lo), SplitSide::Moved),
        (Some(range.lo), Some(range.hi), SplitSide::Retained),
        (Some(range.hi), None, SplitSide::Moved),
    ] {
        for opening in openings {
            segments.push(OpeningWrapSegment { opening, start, end, side });
        }
    }
    let ast = unit.ast();
    let mason = ast.symbols().intern("mason");
    match RequalSession::with_split_segments(
        ast,
        unit.sm(),
        unit.pp_record().unwrap(),
        &openings,
        &segments,
        mason,
        &[],
    ) {
        Ok(session) => format!("{:?}", session.unplaced_members()),
        Err(r) => format!("session_err({:?})", r.reason),
    }
}
