//! Review probe: can the file checks of the operand-containment arm ever
//! decide? Only if the range's ends and the stringization share an expansion
//! chain while spelled in different files. A range end that is a
//! macro-argument token carries its parameter slot as an extra chain entry
//! (kiln_diag physical.rs collect_expansions), so its chain never equals the
//! chain of a body token such as `#`; the arm is never reached for it, in the
//! same file or with the macro in a header. Observed: no StringizedToken sites
//! in all four shapes, and the range end's chain is [slot, invocation].
use super::super::diagnostics::{Kind, UnitEvidence};
use super::super::{DiagnosticInputs, collect_inputs, fe_options, front_end_line, run_front_end};
use super::{ParseOptions, test_dir};
use kiln_diag::DiagRecord;

fn capture(main: &str, header: &str) -> (Vec<DiagRecord>, UnitEvidence) {
    let dir = test_dir("zz-expansion-r4");
    std::fs::write(dir.join("main.cpp"), main).unwrap();
    std::fs::write(dir.join("call.h"), header).unwrap();
    let options = ParseOptions { pp_record: true, ..ParseOptions::default() };
    let args = front_end_line(&["-std=c++23".into(), "main.cpp".into()]);
    let front = fe_options(options, None, dir.to_path_buf());
    let report = run_front_end("c++", &args, front, |fe| {
        let (inputs, buffers, _) = collect_inputs(fe, &dir, None, &[]).unwrap();
        let source = DiagnosticInputs::collect(fe, buffers, true).unwrap();
        (inputs, source)
    })
    .unwrap();
    let (inputs, source) = report.value.unwrap();
    let mut evidence = UnitEvidence::default();
    evidence.collect(report.errors, &report.diagnostics, &inputs, Some(&source));
    let errors = report.diagnostics.into_iter().filter(|d| d.counts_as_error).collect();
    (errors, evidence)
}

fn stringized(main: &str, header: &str) -> Vec<u32> {
    let (errors, evidence) = capture(main, header);
    eprintln!("errors: {errors:#?}");
    let [diag] = evidence.diagnostics.as_slice() else { panic!("{:?}", evidence.diagnostics) };
    eprintln!("sites: {:?}", diag.sites.iter().map(|s| (s.kind, s.lo, s.hi)).collect::<Vec<_>>());
    diag.sites.iter().filter(|s| s.kind == Kind::StringizedToken).map(|s| s.lo).collect()
}

const PAD: &str = "// padding padding padding padding padding padding padding padding padding padding\n";

/// Range begins at the argument token `word` (spelled in main.cpp) and ends in
/// the body. Same file: still no attachment (the argument end's chain has the slot entry).
#[test]
fn zz_wp509r4_range_begins_at_an_argument_same_file_does_not_attach() {
    let main = "constexpr int word = 1;\n#define CHECK(x) static_assert(x != 1 || sizeof(#x) == 0, \"\")\nCHECK(word);\n";
    assert_eq!(stringized(main, ""), Vec::<u32>::new());
}

/// The same macro defined in a header (the invocation early in main.cpp, the
/// `#define` late in call.h). Nothing attaches; the chain check at
/// expansion.rs:96 returns before the file checks.
#[test]
fn zz_wp509r4_range_begins_at_an_argument_header_macro() {
    let header = format!(
        "{}constexpr int word = 1;\n#define CHECK(x) static_assert(x != 1 || sizeof(#x) == 0, \"\")\n",
        PAD.repeat(4)
    );
    let main = "#include \"call.h\"\nCHECK(word);\n";
    let got = stringized(main, &header);
    eprintln!("header-defined (begin at argument): {got:?}");
    assert_eq!(got, Vec::<u32>::new(), "head attaches nothing when the range ends are spelled in two files");
}

/// Mirror: range ends at the argument token (spelled late in main.cpp), the
/// `#define` early in call.h. Nothing attaches.
#[test]
fn zz_wp509r4_range_ends_at_an_argument_header_macro() {
    let header = "constexpr int word = 1;\n#define CHECK(x) static_assert(sizeof(#x) == 0 || 1 != x, \"\")\n";
    let main = format!("#include \"call.h\"\n{}CHECK(word);\n", PAD.repeat(4));
    let got = stringized(&main, header);
    eprintln!("header-defined (end at argument): {got:?}");
    assert_eq!(got, Vec::<u32>::new(), "head attaches nothing when the range ends are spelled in two files");
}

/// Same-file twin of the mirror: no attachment either.
#[test]
fn zz_wp509r4_range_ends_at_an_argument_same_file_does_not_attach() {
    let main = "constexpr int word = 1;\n#define CHECK(x) static_assert(sizeof(#x) == 0 || 1 != x, \"\")\nCHECK(word);\n";
    assert_eq!(stringized(main, ""), Vec::<u32>::new());
}
