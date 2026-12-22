//! Review probes: a hold also cites a recorded ladder site on an opening.
use super::wp438_judge::run_with_options;
use super::*;

/// The arm of the hold of `name`, and the text from the site it cites to the line's end.
fn zz_cited(tag: &str, main: &str, policy: &str, name: &str) -> (String, String) {
    let root = test_root(&format!("zz406r3-{tag}"));
    let more = [("b.cpp", "namespace legacy { int spare; }\n")];
    let summary = run_with_options(&root, "4", main, policy, &more, &["--site-ladders"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
    let causes = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
    let line = causes.lines().find(|l| l.contains(&format!("\t{name}\t"))).unwrap();
    let at: usize = line.rsplit_once('@').unwrap().1.parse().unwrap();
    let arm = line.split('\t').nth(1).unwrap().to_owned();
    (arm, main[at..].lines().next().unwrap().to_owned())
}

/// The opening was written and judged back to base. Its name is a recorded site of `x`,
/// and it is cited before a later reference that also stayed.
#[test]
fn zz_406r3_an_opening_judged_back_is_cited_before_a_later_reference() {
    let main = "#pragma GCC poison acme\nnamespace legacy { int x; }\nint *k = &legacy::x;\n";
    let cited = zz_cited("back", main, "", "legacy::x");
    assert_eq!(cited, ("rung_zero".into(), "legacy { int x; }".into()));
}

/// The first unwritten opening is another one, and a reference stayed too.
#[test]
fn zz_406r3_an_opening_judged_back_is_cited_before_the_first_opening() {
    let main = "#define D1 int x1; int y1;\nnamespace legacy { D1 extern int x; }\n\
                #pragma GCC poison acme\nnamespace legacy { int x; }\nint *k = &legacy::x;\n";
    let cited = zz_cited("second", main, "stay legacy::x1\n", "legacy::x");
    assert_eq!(cited, ("rung_zero".into(), "legacy { int x; }".into()));
}

/// A refusal at the opening replaces an earlier plain site on the declaration's own name.
#[test]
fn zz_406r3_a_refused_opening_replaces_an_earlier_own_name() {
    let main = "#define D1 int x1; int y1;\n#define D2 int x2; int y2;\n\
                namespace legacy { D1 extern int y; }\nnamespace legacy { D2 extern int y; }\n\
                namespace legacy { int x, y; }\n";
    let policy = "stay legacy::x1\nstay legacy::x2\nstay legacy::x\n";
    let cited = zz_cited("refused", main, policy, "legacy::y");
    assert_eq!(cited, ("stay_not_honoured".into(), "namespace legacy { int x, y; }".into()));
}
