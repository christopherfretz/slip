//! Review probe, round 4: the held forms must be held by the lookup
//! record, before any new-only trial, and not by the judge afterwards.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

#[test]
fn zz_wp558_r4_the_lookup_record_itself_withholds_the_trial() {
    let bits = "namespace legacy { struct Bits { unsigned width; };\nnamespace detail { struct Deep { int d; }; } }\n";
    let prefix = "namespace other { int q(int); }\nnamespace alt { struct W {}; }\n";
    let mut wrong = Vec::new();
    for (label, inner, lookup) in [
        ("zz-r4-using", "using other::q;", "inline int use() { return detail::q(1); }"),
        ("zz-r4-alias", "namespace O = other;", "inline int use() { return detail::O::q(1); }"),
        ("zz-r4-dir", "using namespace other;", "inline int use() { return detail::q(1); }"),
        (
            "zz-r4-typedef",
            "typedef alt::W W;",
            "inline int use() { detail::W w; (void)w; return 0; }",
        ),
        (
            "zz-r4-tmpl",
            "using other::q;",
            "template<class T> int use(T t) { return detail::q(t); }",
        ),
    ] {
        let root = test_root(label);
        let header = format!(
            "#include \"bits.h\"\n{prefix}namespace {{\nusing namespace legacy;\n\
             template<class F> void each(unsigned n, F f) {{ detail::Deep d{{1}}; f(Bits{{n + d.d}}); }}\n}}\n\
             #include \"dep/old.h\"\n{lookup}\nnamespace {{ using namespace legacy; }}\n"
        );
        let old = format!("namespace legacy {{ namespace detail {{ {inner} }} }}\n");
        let files = [("bits.h", bits), ("shared.h", header.as_str()), ("dep/old.h", old.as_str())];
        let summary = run_with_options(
            &root,
            "20",
            "#include \"shared.h\"\n",
            "",
            &files,
            &["--judged-control"],
        );
        let control = report(&summary).get("judged_control").unwrap();
        let reasons: Vec<_> = control
            .get("directive_skips")
            .map(|_| {
                rows(control, "directive_skips")
                    .iter()
                    .map(|s| get_str(s, "reason").unwrap().to_owned())
                    .collect()
            })
            .unwrap_or_default();
        let steps = rows(control, "units").len();
        println!("PROBE {label}: skips={reasons:?} units={steps}");
        if reasons != ["old_directive_view_in_use"] || steps != 1 {
            wrong.push(label);
        }
    }
    assert!(wrong.is_empty(), "a new-only trial was offered: {wrong:?}");
}
