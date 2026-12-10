//! Review probe (WP-385): a written anchor in a replacement list whose
//! first token reaches its definition's body through an argument hop of
//! an inner macro. `body_exp` follows that hop (`Origin::Arg`) to tie the
//! name range to the outer expansion; without it the range is untied and
//! the member is never held. No package test reaches the hop.

use slip_digest::query::Keys;
use slip_digest::spelling::{HeadObligation, Spelling, WalkInputs, check_spellings_and_heads};
use slip_digest::{Input, ReadOnly};
use slip_kiln::kiln::source::FileId;
use slip_model::keys::RuleTable;

/// One head obligation: in file `file`, `hi` the end of the first `marker`,
/// members `(ident, display name of the entity meant)`.
type Head<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

/// The answers of the heads `heads` in one parse of `files` (`main.cpp`
/// first), each member's key that of the declaration displayed as given.
fn run(files: &[(&str, &str)], heads: &[Head<'_>]) -> Vec<Vec<Spelling>> {
    let snippet =
        slip_kiln::snippet::Snippet { files, main: files[0].0, include: &[""], std: "c++20" };
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let path = |f: FileId| paths.get(f.index()).cloned().unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let mut keys = Keys::new(&input);
        let mut key_of = |name: &str| {
            let d = p
                .ast
                .decls
                .ids()
                .find(|&d| slip_digest::display_name(p.ast, d) == name)
                .unwrap_or_else(|| panic!("no declaration `{name}`"));
            keys.key_id(d).expect("a key")
        };
        let obligations: Vec<HeadObligation> = heads
            .iter()
            .map(|&(file, marker, members)| {
                let text = files.iter().find(|f| f.0 == file).expect("the file").1;
                let hi = (text.find(marker).expect("marker") + marker.len()) as u32;
                let mut members: Vec<(Vec<u8>, slip_model::Digest)> =
                    members.iter().map(|&(i, n)| (i.as_bytes().to_vec(), key_of(n))).collect();
                members.sort();
                HeadObligation { file: file.as_bytes().to_vec(), hi, members }
            })
            .collect();
        let none = RuleTable::empty();
        let walk = WalkInputs {
            rules: &none,
            read_only: ReadOnly::EVERY_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
        };
        check_spellings_and_heads(p.unit(), &input, &walk, &[], &obligations).1
    })
    .unwrap()
}

/// [`run`] of one head on `main.cpp` alone.
fn one(src: &str, marker: &str, members: &[(&str, &str)]) -> Vec<Spelling> {
    run(&[("main.cpp", src)], &[("main.cpp", marker, members)]).remove(0)
}

#[test]
fn zz_head_hop_written_anchor_forwarded_through_inner_argument_holds() {
    let src = "namespace mason { int f_x(int); int f_x(int v) { return v; } }\n\
               #define INNER(x) x\n\
               #define OUTER(v) INNER(::mason::f_x)(v)\n\
               int a = OUTER(1);\nint b = OUTER(2);\n";
    assert_eq!(
        one(src, "INNER(::mason::f_x", &[("f_x", "mason::f_x(int)")]),
        vec![Spelling::Holds]
    );
}
