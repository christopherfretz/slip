//! Exercise the record from the same front end as the diagnostic.
//! Source-manager offsets and expansion chains are local to that parse.
use super::super::diagnostics::{Capture, Kind, UnitEvidence};
use super::super::{
    DiagnosticInputs, collect_inputs, fe_options, front_end_line, parse_with_diagnostics,
    run_front_end,
};
use super::{ParseOptions, Phase, test_dir, test_observer};
use kiln_diag::{DiagRecord, PrimaryRange};

fn capture(main: &str, header: &str, ladder: bool) -> (Vec<DiagRecord>, UnitEvidence) {
    let dir = test_dir("expansion");
    std::fs::write(dir.join("main.cpp"), main).unwrap();
    std::fs::write(dir.join("call.h"), header).unwrap();
    let options = ParseOptions { pp_record: true, ..ParseOptions::default() };
    let args = front_end_line(&["-std=c++23".into(), "main.cpp".into()]);
    let front = fe_options(options, None, dir.to_path_buf());
    let report = run_front_end("c++", &args, front, |fe| {
        let (inputs, buffers, _) = collect_inputs(fe, &dir, None, &[]).unwrap();
        let source = DiagnosticInputs::collect(fe, buffers, ladder).unwrap();
        (inputs, source)
    })
    .unwrap();
    let (inputs, source) = report.value.unwrap();
    // Inspect even the ordinary collector through the rich site projection:
    // the points-only transport cannot reveal unwanted expansion collection.
    let mut evidence = UnitEvidence::default();
    evidence.collect(report.errors, &report.diagnostics, &inputs, Some(&source));
    let errors = report.diagnostics.into_iter().filter(|d| d.counts_as_error).collect();
    (errors, evidence)
}

#[test]
fn wp509_highlight_in_another_expansion_keeps_only_the_invocation() {
    for (declaration, mixed) in [("int *a = VALUE(x)", false), ("int a = (int*)VALUE(x)", true)] {
        // VALUE contains the whole stringization. In the first case its
        // range is coherent but the caret belongs to CHECK. In the second,
        // the cast starts in CHECK and the range ends in VALUE.
        let main = format!(
            "#define VALUE(x) (sizeof(#x) + 1)\n#define CHECK(x) {declaration}\nCHECK(word);\n"
        );
        let (errors, evidence) = capture(&main, "", true);
        let [error] = errors.as_slice() else { panic!("{errors:?}") };
        let PrimaryRange::Range { begin, end } = &error.range else { panic!() };
        assert_ne!(end.expansions, error.caret.expansions);
        assert_eq!(begin.expansions == error.caret.expansions, mixed);
        assert_eq!(begin.expansions != end.expansions, mixed);
        let sites = &evidence.diagnostics[0].sites;
        assert!(
            sites.iter().any(|s| s.kind == Kind::Expansion
                && &main[s.lo as usize..=s.hi as usize] == "CHECK(word)")
        );
        assert!(!sites.iter().any(|s| s.kind == Kind::StringizedToken), "{sites:?}");
    }
}

#[test]
fn wp509_repeated_invocation_needs_one_unambiguous_end() {
    // Kiln processes embedded conditionals while collecting arguments.
    // Both inclusions use the same physical CHECK offset in call.h.
    let header = "CHECK(token\n#ifdef SHORT\n);\n#else\nmore);\n#endif\n";
    for (between, conflict) in [("", false), ("#define SHORT\n", true)] {
        let main = format!(
            "#define CHECK(x) static_assert(sizeof(#x)==0, \"\")\n#include \"call.h\"\n{between}#include \"call.h\"\n"
        );
        let (_, evidence) = capture(&main, header, true);
        assert_eq!(evidence.diagnostics.len(), 2);
        for d in evidence.diagnostics {
            let ends: Vec<_> = d
                .sites
                .iter()
                .filter(|s| s.kind == Kind::Expansion)
                .map(|s| (s.lo, s.hi as usize))
                .collect();
            if conflict {
                // It has a place still, and delimits nothing.
                assert_eq!(ends, [(0, 0)]);
                assert!(!d.sites.iter().any(|s| s.kind == Kind::StringizedToken));
            } else {
                assert_eq!(ends, [(0, header.rfind(')').unwrap())]);
            }
        }
    }
}

/// A macro without arguments has no `)`, and the invocation is still where the
/// text of the error came from.
#[test]
fn an_object_like_invocation_has_a_place_and_no_extent() {
    let main = "#include \"call.h\"\n#define OUTER LOST\nLOST a;\nOUTER b;\nmissing c;\n";
    let (_, evidence) = capture(main, "#define LOST missing\n", true);
    let places: Vec<_> = evidence
        .diagnostics
        .iter()
        .map(|d| {
            let sites = d.sites.iter().filter(|s| s.kind == Kind::Expansion);
            sites.map(|s| (s.lo, s.hi)).collect::<Vec<_>>()
        })
        .collect();
    let at = |text: &str| u32::try_from(main.find(text).unwrap()).unwrap();
    let [lost, outer] = ["LOST a", "OUTER b"].map(at);
    assert_eq!(places, [vec![(lost, lost)], vec![(outer, outer)], vec![]]);
}

#[test]
fn wp509_ordinary_diagnostics_collect_no_expansion_sites() {
    let main =
        "#define CHECK(x) static_assert(sizeof(#x)==0, \"\")\nCHECK(word);\nint x = missing;\n";
    let dir = test_dir("ordinary-points");
    std::fs::write(dir.join("main.cpp"), main).unwrap();
    let obs = test_observer(&dir, &["c++", "-std=c++23", "main.cpp"]);
    let mut ordinary = Capture::Points(Vec::new());
    let (shard, _) = parse_with_diagnostics(
        &obs,
        Phase::Verify,
        1,
        ParseOptions { pp_record: true, ..ParseOptions::default() },
        |_| (),
        Some(&mut ordinary),
    )
    .unwrap();
    assert_eq!(shard.outcome.errors, 2);
    let Capture::Points(points) = ordinary else { unreachable!() };
    let [point] = points.as_slice() else { panic!("{points:?}") };
    assert_eq!(point.primary.offset as usize, main.find("missing").unwrap());
    assert!(point.candidates.is_empty());

    for ladder in [false, true] {
        let (_, evidence) = capture(main, "", ladder);
        let [assertion, missing] = evidence.diagnostics.as_slice() else { panic!() };
        for kind in [Kind::Expansion, Kind::StringizedToken] {
            assert_eq!(assertion.sites.iter().any(|s| s.kind == kind), ladder);
            assert!(!missing.sites.iter().any(|s| s.kind == kind));
        }
    }
}

#[test]
fn wp509_stringization_in_another_nested_expansion_chain_is_not_attached() {
    // Both STEP(x, 0) and STEP(y, 1) share the outermost CHECK invocation and
    // spell `#x` at the exact same offsets inside STEP's body, but under
    // distinct expansion chains. Only the failing chain's operand token may
    // attach to the diagnostic.
    let main = concat!(
        "#define STEP(x, ok) static_assert((ok) || sizeof(#x) == 0, \"\")\n",
        "#define CHECK(x, y) STEP(x, 0); STEP(y, 1)\n",
        "CHECK(first_arg, second_arg);\n",
    );
    let (_, evidence) = capture(main, "", true);
    let [diag] = evidence.diagnostics.as_slice() else { panic!("{:?}", evidence.diagnostics) };
    let tokens: Vec<usize> = diag
        .sites
        .iter()
        .filter(|s| s.kind == Kind::StringizedToken)
        .map(|s| s.lo as usize)
        .collect();
    assert_eq!(tokens, vec![main.find("first_arg").unwrap()], "{:?}", diag.sites);
}
