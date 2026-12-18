//! Every adopted pin names where it came from, by key (`spec/harness.md` §6.6,
//! the `adopted` lines of `pins-explain.<round>`). A block-level refusal pins units
//! that are not its subject: joined to the site lines by display name, such a pin
//! has no line, though it holds stayers through the stay explanation's chains.
use super::*;
use std::collections::BTreeSet;

/// Runs `slip migrate run` (`legacy` to `acme`) over `files` (`dep/` read-only),
/// with `tus` the translation units; returns the summary, each round's pin
/// explanation, and the last round's stay explanation.
fn adoption_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (Value, Vec<String>, String) {
    let root = test_root(&format!("pin-adoption-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &root.join("store")),
        ("--summary", &root.join("summary.json")),
        ("--relative-to", &src),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let n = rounds_of(&summary).len();
    let pins = (1..=n)
        .map(|r| fs::read_to_string(root.join(format!("store/pins-explain.{r}"))).unwrap())
        .collect::<Vec<_>>();
    let stay = fs::read_to_string(root.join(format!("store/stay-explain.{n}"))).unwrap();
    (summary, pins, stay)
}

/// The `adopted` lines of every round, split into columns.
fn adopted(pins: &[String]) -> Vec<Vec<String>> {
    pins.iter()
        .flat_map(|t| t.lines())
        .filter(|l| l.starts_with("adopted\t"))
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

/// A late reopening of the directive's namespace in a read-only header makes the
/// directive's visibility unknown (`directive_visibility_unknown`, a site whose
/// subject is not what it pins). Each stayer pinned by S6 has an `adopted` line for
/// its key, in the round that adopted it, naming the class, the site's subject key and
/// display name, its file and the class's sites; the key's own stay-explain name is
/// not the site's display name, so a join by name would leave it unexplained.
#[test]
fn adopted_line_names_the_class_and_subject_of_a_block_level_pin() {
    let files = [
        ("dep/late.h", "namespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "namespace legacy { int moves() { return 1; } }\nusing namespace legacy;\n\
             #include \"dep/late.h\"\nint user() { return moves() + stays(); }\n",
        ),
    ];
    let (summary, pins, stay) = adoption_run("dvu", &files, &["a.cpp"]);
    let rows = adopted(&pins);
    let s6: Vec<(String, String)> = stay
        .lines()
        .filter(|l| l.starts_with("S6\tpin\t"))
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c[2].to_owned(), c[3].to_owned())
        })
        .collect();
    assert!(!s6.is_empty(), "{stay}\n{summary:?}");
    let site_names: BTreeSet<&str> = pins
        .iter()
        .flat_map(|t| t.lines())
        .filter(|l| l.starts_with("site\t"))
        .map(|l| l.split('\t').nth(6).unwrap())
        .collect();
    for (name, key) in &s6 {
        let mine: Vec<&Vec<String>> = rows.iter().filter(|r| &r[1] == key).collect();
        assert_eq!(mine.len(), 1, "{name} ({key}): {rows:?}\n{pins:?}");
        let r = mine[0];
        assert_eq!(r.len(), 8, "{r:?}");
        assert_eq!(r[2], "directive_visibility_unknown", "{r:?}");
        assert_eq!(r[3], "source=site", "{r:?}");
        let subject = r[4].strip_prefix("subject=").unwrap();
        assert_eq!(subject.len(), 64, "{r:?}");
        assert_ne!(subject, key, "the site's subject is not the pinned unit: {r:?}");
        let display = r[5].strip_prefix("name=").unwrap();
        assert!(site_names.contains(display), "{display}: {site_names:?}");
        assert!(!site_names.contains(name.as_str()), "{name} joins by name: {site_names:?}");
        assert!(r[6].starts_with("at=") && r[6].contains("a.cpp@"), "{r:?}");
        assert_eq!(r[7], "sites=1", "{r:?}");
    }
    // A key some round adopts is a pin in force: no line names a key twice in one class.
    let mut seen = BTreeSet::new();
    assert!(rows.iter().all(|r| seen.insert((r[1].clone(), r[2].clone()))), "{rows:?}");
}
