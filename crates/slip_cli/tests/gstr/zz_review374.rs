#![allow(clippy::type_complexity, clippy::cast_possible_truncation)]
//! Review probes for WP-536 (not permanent tests). Each prints what it
//! sees and asserts the expected (fail-closed) outcome.
use super::*;

/// Runs the nested INNER/OUTER shape with the given INNER body and the
/// given readers; returns (verdict kind, held, failed) per reader plus
/// the report.
fn nested(
    tag: &str,
    inner: &str,
    readers: &[(&str, &str)],
    extra_header_edits: Vec<(&str, usize, Vec<TestPiece>)>,
) -> (Vec<(String, VerdictKind, usize, usize, String)>, Report) {
    let header = format!(
        "namespace legacy::detail {{ template<class T> int take(T &) {{ return 1; }} }}\n\
         int check(const char*,int,int);\n\
         int checkn(unsigned long,int,int);\n\
         int checkw(const wchar_t*,int,int);\n\
         template<unsigned long N> int checkt(int a,int b) {{ return a + b + (int)N; }}\n\
         #define WIDE(s) L ## s\n\
         #define INNER(v, m) {inner}\n\
         #define OUTER(e, m) INNER(legacy::detail::take(e), m)\n"
    );
    let mut files = vec![("t.h", header.as_str())];
    files.extend(readers.iter().copied());
    let fx = Fx::new(tag, &files);
    let obs: Vec<_> = readers
        .iter()
        .enumerate()
        .map(|(i, (name, _))| fx.observer(name, &[], i as u64))
        .collect();
    let maps: Vec<_> = obs.iter().map(|o| fx.map_and_publish(o).1).collect();
    let key = fx.pre_key(&obs[0], "legacy::detail::take");
    let mut edits = vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("legacy::detail::take", 0, spelled(0, "acme::detail::take")),
    ];
    edits.extend(extra_header_edits);
    let (ov, id) = fx.build_overlay(&[("t.h", edits)], vec![key]);
    let decl = ns_declared("acme", "legacy", vec![]);
    let mut shards = Vec::new();
    let mut decl_id = None;
    for o in &obs {
        let (s, d) = fx.verify_overlay(o, id, &ov, decl.clone());
        decl_id = Some(d);
        shards.push(s);
    }
    let triples: Vec<_> =
        obs.iter().zip(&shards).zip(&maps).map(|((o, s), m)| (o, s, *m)).collect();
    let report = fx.fold_overlay(id, &ov, &decl, decl_id.unwrap(), false, &triples);
    let mut out = Vec::new();
    for ((name, _), s) in readers.iter().zip(&shards) {
        let v = s.verdict.as_ref().unwrap();
        let (held, failed) = s
            .spellings
            .as_ref()
            .map_or((0, 0), |sp| (sp.held.iter().map(|h| h.count as usize).sum(), sp.failed.len()));
        let detail = format!(
            "reason={:?} total={} findings={:?} spellings={:?}",
            v.reason, v.total, v.findings, s.spellings
        );
        eprintln!("ZZ374 {tag} {name}: {:?} held={held} failed={failed} {detail}", v.kind);
        out.push(((*name).to_owned(), v.kind, held, failed, detail));
    }
    eprintln!("ZZ374 {tag} report verdict {:?}\n{}", report.verdict(), report.to_text());
    (out, report)
}

const CONCRETE: (&str, &str) =
    ("concrete.cpp", "#include \"t.h\"\nint run(int x){ return OUTER(x, 1); }\n");
const PATTERN: (&str, &str) = (
    "pattern.cpp",
    "#include \"t.h\"\ntemplate<class T> int use(T x){ return OUTER(x, 1); }\ntemplate int use<int>(int);\n",
);

/// Step-1 shape, both readers: what each reader's verdict is (diagnostic).
#[test]
fn zz374_step1_shape_verdicts() {
    let (rows, _) = nested("zz374-step1", "check(#v, v, m)", &[CONCRETE, PATTERN], vec![]);
    // The concrete reader accepts the body-originated literal (existing rule).
    assert_eq!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
    // The template reader keeps the literal refused.
    assert_ne!(rows[1].1, VerdictKind::Verified, "{}", rows[1].4);
}

/// Attack 1: a literal used as a constant (sizeof) whose value changes
/// with the rename. The program's behaviour changes: must not verify.
#[test]
fn zz374_literal_as_sizeof_value_concrete() {
    let (rows, _) = nested("zz374-sizeof", "checkn(sizeof(#v), v, m)", &[CONCRETE], vec![]);
    assert_ne!(rows[0].1, VerdictKind::Verified, "WA: sizeof of a changed literal accepted {}", rows[0].4);
}

/// Attack 1: the literal's length as a template argument.
#[test]
fn zz374_literal_as_template_argument_concrete() {
    let (rows, _) =
        nested("zz374-targ", "checkt<sizeof(#v)>(v, m)", &[CONCRETE], vec![]);
    assert_ne!(rows[0].1, VerdictKind::Verified, "WA: template arg from a changed literal accepted {}", rows[0].4);
}

/// Attack 1: the literal's length as an array bound.
#[test]
fn zz374_literal_as_array_bound_concrete() {
    let (rows, _) = nested(
        "zz374-bound",
        "checkn(sizeof(char[sizeof(#v)]), v, m)",
        &[CONCRETE],
        vec![],
    );
    assert_ne!(rows[0].1, VerdictKind::Verified, "WA: array bound from a changed literal accepted {}", rows[0].4);
}

/// Attack 1: a literal built by pasting (L ## "...").
#[test]
fn zz374_pasted_literal_concrete() {
    let (rows, _) = nested("zz374-paste", "checkw(WIDE(#v), v, m)", &[CONCRETE], vec![]);
    eprintln!("ZZ374 pasted concrete verdict {:?}", rows[0].1);
    assert_ne!(rows[0].1, VerdictKind::Verified, "pasted literal accepted {}", rows[0].4);
}

/// Attack 1: the literal changes by bytes other than the edit (the body
/// argument gains parentheses): must not verify.
#[test]
fn zz374_other_bytes_in_literal_concrete() {
    let (rows, _) = nested(
        "zz374-other",
        "check(#v, v, m)",
        &[CONCRETE],
        vec![("(e), m)", 0, lit("((e)), m)"))],
    );
    assert_ne!(rows[0].1, VerdictKind::Verified, "WA: literal with other bytes accepted {}", rows[0].4);
}

/// Attack 4: the template reader with sizeof of the literal (dependent
/// spelling paired, literal value changes): must not verify.
#[test]
fn zz374_literal_as_sizeof_value_template() {
    let (rows, _) = nested("zz374-sizeof-t", "checkn(sizeof(#v), v, m)", &[PATTERN], vec![]);
    assert_ne!(rows[0].1, VerdictKind::Verified, "WA: {}", rows[0].4);
}

/// Fixed literal, template reader only (the PR's moved case): diagnostic.
#[test]
fn zz374_fixed_literal_template_only() {
    let (rows, _) = nested("zz374-fixed-t", "check(\"\", v, m)", &[PATTERN], vec![]);
    assert_eq!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
    assert_eq!((rows[0].2, rows[0].3), (1, 0), "{}", rows[0].4);
}
