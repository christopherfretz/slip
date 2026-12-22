//! A key declared in several openings, none of them written: its base hold
//! cites a recorded ladder site of the key, and without one the first opening
//! (`spec/landed/migrate/WP-465.md`, "Repair before another judgment").
use super::wp438_judge::run_with_options;
use super::*;

/// `T` is declared and defined in two openings. Each is kept for a macro line
/// that a stayer shares with its sibling, a refusal that names the sibling and
/// not `T`. No site is recorded for `T`, so only its roots can explain it.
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
            .find(|line| line.contains("\tbase\tlegacy::T\t"))
            .unwrap_or_else(|| panic!("{tag}: {causes}"));
        let lo = main.find("legacy").unwrap();
        assert!(line.ends_with(&format!("/m.cpp@{lo}")), "{tag}: {causes}");
        let key = Digest::from_hex(line.split('\t').nth(3).unwrap()).unwrap();
        let published = Declared::from_bytes(&fs::read(&decl).unwrap()).unwrap();
        assert_eq!(published.kept().len(), 5, "{tag}");
        assert!(published.kept().contains(&key), "{tag}");
    }
}

/// The text from the site that the base hold of `legacy::T` cites to the line's end.
fn cited(tag: &str, main: &str) -> String {
    let root = test_root(&format!("wp568-cited-{tag}"));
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

/// A recorded ladder site is cited before an opening: the declaration's own name, and
/// also a reference that stayed, whichever of them comes first in the file.
#[test]
fn wp568_a_recorded_site_is_cited_before_the_first_opening() {
    let macros = "#define D1 int x1; int y1;\n#define D2 int x2; int y2;\n";
    let spare = "namespace legacy { int spare; }\n";
    let (d1, d2) = ("namespace legacy { D1 struct T", "namespace legacy { D2 struct T");
    // The definition's own name has a site.
    let own = format!("{macros}{d1}; }}\n{d2} {{}}; }}\n{spare}");
    assert_eq!(cited("own", &own), "T {}; }");
    // Its own name has no site: the first opening.
    let none = format!("{macros}{d1} {{}}; }}\n{d2}; }}\n{spare}");
    assert_eq!(cited("none", &none), "legacy { D1 struct T {}; }");
    // Its own name has no site, and a reference that stayed has one.
    let reference = format!("{none}legacy::T *p;\n");
    assert_eq!(cited("reference", &reference), "legacy::T *p;");
    // Both have one, and the reference comes first.
    let both = format!("{macros}{d1}; }}\nlegacy::T *p;\n{d2} {{}}; }}\n{spare}");
    assert_eq!(cited("both", &both), "legacy::T *p;");
}
