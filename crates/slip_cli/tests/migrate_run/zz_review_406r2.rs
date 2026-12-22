//! Review probes: which site the base hold of a declared key cites.
use super::wp438_judge::run_with_options;
use super::*;

/// The offset and the text at the site that the base hold of `legacy::T` cites.
fn zz_cited(tag: &str, main: &str) -> String {
    let root = test_root(&format!("zz406r2-{tag}"));
    let decl = root.join("published.decl");
    let options = ["--site-ladders", "--declared", decl.to_str().unwrap()];
    let policy = "stay legacy::x1\nstay legacy::x2\n";
    let summary = run_with_options(&root, "4", main, policy, &[], &options);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
    let causes = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
    let line = causes.lines().find(|l| l.contains("\tbase\tlegacy::T\t")).unwrap();
    let at: usize = line.rsplit_once('@').unwrap().1.parse().unwrap();
    main[at..].lines().next().unwrap().to_owned()
}

/// A recorded ladder site is cited before a root: the declaration's own name, and
/// also a reference that stayed, whichever of them comes first in the file.
#[test]
fn zz_406r2_a_recorded_site_is_cited_before_the_first_opening() {
    let macros = "#define D1 int x1; int y1;\n#define D2 int x2; int y2;\n";
    let spare = "namespace legacy { int spare; }\n";
    let (d1, d2) = ("namespace legacy { D1 struct T", "namespace legacy { D2 struct T");
    // The definition's own name has a site.
    let own = format!("{macros}{d1}; }}\n{d2} {{}}; }}\n{spare}");
    assert_eq!(zz_cited("own", &own), "T {}; }");
    // Its own name has no site: the first opening.
    let none = format!("{macros}{d1} {{}}; }}\n{d2}; }}\n{spare}");
    assert_eq!(zz_cited("none", &none), "legacy { D1 struct T {}; }");
    // Its own name has no site, and a reference that stayed has one.
    let reference = format!("{none}legacy::T *p;\n");
    assert_eq!(zz_cited("reference", &reference), "legacy::T *p;");
    // Both have one, and the reference comes first.
    let both = format!("{macros}{d1}; }}\nlegacy::T *p;\n{d2} {{}}; }}\n{spare}");
    assert_eq!(zz_cited("both", &both), "legacy::T *p;");
}
