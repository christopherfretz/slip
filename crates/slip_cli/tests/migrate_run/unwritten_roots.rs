//! A key declared in several openings, none of them written: its base hold
//! cites the first (`spec/landed/migrate/WP-465.md`, "Repair before another
//! judgment").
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
