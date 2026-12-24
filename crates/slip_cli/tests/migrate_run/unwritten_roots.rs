//! A key declared in several openings, none of them written: its hold has the
//! refusal of the first of them and cites that opening. If a finding keeps the
//! key, the hold cites a recorded ladder site of it
//! (`spec/landed/migrate/WP-465.md`, "Repair before another judgment").
use super::wp438_judge::{run_with_options, run_with_standard};
use super::wp571_split::with_one_pass;
use super::*;

/// `T` is declared and defined in two openings. Each is kept for a macro line
/// that a stayer shares with its sibling, a refusal that names the sibling and
/// not `T`. No site is recorded for `T`, so only its openings can explain it.
#[test]
fn wp568_a_declaration_and_its_definition_cite_the_first_opening() {
    let d1 = "#define D1 int x1; int y1;\n";
    let d2 = "#define D2 int x2; int y2;\n";
    let spare = "namespace legacy { int spare; }\n";
    let declared = "namespace legacy { D1 struct T; }\n";
    let defined = "namespace legacy { D2 struct T {}; }\n";
    // One file, where the definition comes first, and then a file for each.
    let one = format!("{d1}{d2}{defined}{declared}{spare}");
    let (first, second) = (format!("{d1}{declared}"), format!("{d2}{defined}{spare}"));
    for (tag, main, additional) in [
        ("one-file", one.as_str(), &[][..]),
        ("two-files", first.as_str(), &[("z.cpp", second.as_str())][..]),
    ] {
        let root = test_root(&format!("wp568-{tag}"));
        let decl = root.join("published.decl");
        let summary = run_with_options(
            &root,
            "4",
            main,
            "stay legacy::x1\nstay legacy::x2\n",
            additional,
            &["--site-ladders", "--declared", decl.to_str().unwrap()],
        );
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let written: Vec<_> =
            patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).collect();
        assert_eq!(written, ["+namespace acme { int spare; }"], "{tag}: {patch}");
        let causes = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
        let line = causes
            .lines()
            .find(|line| line.contains("\tstay_not_honoured\tlegacy::T\t"))
            .unwrap_or_else(|| panic!("{tag}: {causes}"));
        let lo = main.find("legacy").unwrap();
        assert!(line.ends_with(&format!("/m.cpp@{lo}")), "{tag}: {causes}");
        let key = Digest::from_hex(line.split('\t').nth(3).unwrap()).unwrap();
        let published = Declared::from_bytes(&fs::read(&decl).unwrap()).unwrap();
        assert_eq!(published.kept().len(), 5, "{tag}");
        assert!(published.kept().contains(&key), "{tag}");
    }
}

/// The text from the site that the hold of `legacy::T` cites to the line's end.
/// Its reason is the refusal of an opening.
fn cited(tag: &str, main: &str) -> String {
    let root = test_root(&format!("wp568-cited-{tag}"));
    let decl = root.join("published.decl");
    let options = ["--site-ladders", "--declared", decl.to_str().unwrap()];
    let policy = "stay legacy::x1\nstay legacy::x2\n";
    let summary = run_with_options(&root, "4", main, policy, &[], &options);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
    let causes = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
    let hold = "\tstay_not_honoured\tlegacy::T\t";
    let line = causes.lines().find(|l| l.contains(hold)).unwrap();
    let at: usize = line.rsplit_once('@').unwrap().1.parse().unwrap();
    main[at..].lines().next().unwrap().to_owned()
}

/// The first refused opening is the reason that `T` stays, so it is cited before the
/// recorded ladder sites of `T`: its own name, and a reference that stayed.
#[test]
fn wp568_a_refused_opening_is_cited_before_a_recorded_site() {
    let macros = "#define D1 int x1; int y1;\n#define D2 int x2; int y2;\n";
    let spare = "namespace legacy { int spare; }\n";
    let (d1, d2) = ("namespace legacy { D1 struct T", "namespace legacy { D2 struct T");
    // The definition's own name has a site.
    let own = format!("{macros}{d1}; }}\n{d2} {{}}; }}\n{spare}");
    assert_eq!(cited("own", &own), "legacy { D1 struct T; }");
    // Its own name has no site.
    let none = format!("{macros}{d1} {{}}; }}\n{d2}; }}\n{spare}");
    assert_eq!(cited("none", &none), "legacy { D1 struct T {}; }");
    // Its own name has no site, and a reference that stayed has one.
    let reference = format!("{none}legacy::T *p;\n");
    assert_eq!(cited("reference", &reference), "legacy { D1 struct T {}; }");
    // Both have one.
    let both = format!("{macros}{d1}; }}\nlegacy::T *p;\n{d2} {{}}; }}\n{spare}");
    assert_eq!(cited("both", &both), "legacy { D1 struct T; }");
}

/// The arm of the hold of `name`, and the text from the site it cites to the line's end.
fn hold_and_cited(
    tag: &str,
    main: &str,
    policy: &str,
    name: &str,
    extra: &[&str],
) -> (String, String) {
    hold_and_cited_at("c++20", tag, main, policy, name, extra)
}

fn hold_and_cited_at(
    standard: &str,
    tag: &str,
    main: &str,
    policy: &str,
    name: &str,
    extra: &[&str],
) -> (String, String) {
    let root = test_root(&format!("wp568-hold-{tag}"));
    let more = [("b.cpp", "namespace legacy { int spare; }\n")];
    let options = [&["--site-ladders"], extra].concat();
    let summary = run_with_standard(&root, "4", main, policy, &more, &options, standard);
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
fn wp568_an_opening_judged_back_is_cited_before_a_later_reference() {
    let main = "#pragma GCC poison acme\nnamespace legacy { int x; }\nint *k = &legacy::x;\n";
    let cited = hold_and_cited("back", main, "", "legacy::x", &[]);
    assert_eq!(cited, ("rung_zero".into(), "legacy { int x; }".into()));
}

const SECOND: &str = "#define D1 int x1; int y1;\nnamespace legacy { D1 extern int x; }\n\
    #pragma GCC poison acme\nnamespace legacy { int x; }\nint *k = &legacy::x;\n";

/// The first unwritten opening is another one, and a reference stayed too. `x`
/// stays before the first image (WP-726), and its file is not written.
#[test]
fn wp568_an_opening_judged_back_is_cited_before_the_first_opening() {
    let extra = [("b.cpp", "namespace legacy { int spare; }\nint main() { return 3; }\n")];
    let end = (&["namespace acme { int spare; }"][..], [1, 3], 3);
    with_one_pass("wp568-second", SECOND, &extra, "stay legacy::x1\n", &["legacy::x"], end);
}

/// The same program where the opening is written and judged back.
#[test]
fn wp568_an_opening_judged_back_is_cited_before_the_first_opening_with_two_passes() {
    let cited =
        hold_and_cited("second", SECOND, "stay legacy::x1\n", "legacy::x", &["--passes", "2"]);
    assert_eq!(cited, ("rung_zero".into(), "legacy { int x; }".into()));
}

/// A finding keeps `x`, so its hold cites a recorded site and not the first opening, which
/// is refused. That site is a reference, before the opening that was judged back.
#[test]
fn wp568_a_reference_is_cited_before_the_first_opening_with_two_passes() {
    let main = "#define D1 int x1; int y1;\nnamespace legacy { D1 extern int x; }\n\
                int *k = &legacy::x;\n#pragma GCC poison acme\nnamespace legacy { int x; }\n";
    for standard in ["c++17", "c++20", "c++23"] {
        let (tag, extra) = (format!("reference-{standard}"), ["--passes", "2"]);
        let policy = "stay legacy::x1\n";
        let cited = hold_and_cited_at(standard, &tag, main, policy, "legacy::x", &extra);
        assert_eq!(cited, ("rung_zero".into(), "legacy::x;".into()), "{standard}");
    }
}

/// A refusal at the opening replaces an earlier plain site on the declaration's own name.
#[test]
fn wp568_a_refused_opening_replaces_an_earlier_own_name() {
    let main = "#define D1 int x1; int y1;\n#define D2 int x2; int y2;\n\
                namespace legacy { D1 extern int y; }\nnamespace legacy { D2 extern int y; }\n\
                namespace legacy { int x, y; }\n";
    let policy = "stay legacy::x1\nstay legacy::x2\nstay legacy::x\n";
    let cited = hold_and_cited("refused", main, policy, "legacy::y", &[]);
    assert_eq!(cited, ("stay_not_honoured".into(), "namespace legacy { int x, y; }".into()));
}
