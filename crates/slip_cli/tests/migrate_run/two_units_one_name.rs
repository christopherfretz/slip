//! Two owned units that no reader reads together, each with an entity of one name: one in the
//! namespace that moves and one in the destination (WP-1152, `spec/landed/migrate/WP-1152.md`).
//! Each program is a directory in `two_units_one_name/`, all of it owned but a `dep.h`, and each
//! `.cpp` of it is a unit. Every run but one judges by the outcome digest alone. In the tests of WP-1152 that is equal
//! in each reader; WP-1154 has readers of both names, for which it does not speak.
use super::conflict_list::{entities, items, readers, strings, what};
use super::conflict_resolutions::{shell, steps};
use super::*;
use std::ffi::OsStr;

const PROGRAMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/migrate_run/two_units_one_name");
/// The flags with which the outcome digest alone is the judge.
const ONLY: [&str; 2] = ["--outcome-digest", "only"];

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
    units: Vec<String>,
}

/// The sources of `program`.
fn run(program: &str) -> Ran {
    run_from(program, &Path::new(PROGRAMS).join(program), "", &ONLY)
}

/// Those in `from`, with the lines `steps` of a steps file and the flags `judge`.
fn run_from(tag: &str, from: &Path, steps: &str, judge: &[&str]) -> Ran {
    let root = test_root(&format!("two-units-one-name-{tag}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for file in fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        if file.file_name() != "compile_commands.json" {
            fs::copy(file.path(), src.join(file.file_name())).unwrap();
        }
    }
    let files = fs::read_dir(&src).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap());
    let mut units: Vec<_> =
        files.filter(|name| Path::new(name).extension() == Some("cpp".as_ref())).collect();
    units.sort();
    let named: Vec<_> = units.iter().map(String::as_str).collect();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &named);
    let lines = root.join("steps");
    fs::write(&lines, steps).unwrap();
    let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
    args.extend(os(&["--judged-control", "--judge-rounds", "40"]));
    args.extend(os(judge));
    args.extend(os(&["--placement-assumptions", "--unlisted-readonly"]));
    let dep = src.join("dep.h");
    if dep.exists() {
        args.extend(["--readonly".into(), dep.into()]);
    }
    for (flag, path) in [
        ("--db", db),
        ("--steps", lines),
        ("--owned", src.clone()),
        ("--relative-to", src),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared")),
        ("--rounds-dir", root.join("rounds")),
        ("--summary", root.join("summary.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let said = format!("{out}\n{err}");
    let summary = fs::read(root.join("summary.json")).unwrap_or_else(|_| panic!("{said}"));
    Ran { root, code, said, summary: json::parse(&summary).unwrap(), units }
}

impl Ran {
    /// The image is published, and the program prints `expected` from the sources and from it.
    fn prints(&self, expected: &str) {
        let stop = get_str(&self.summary, "stop_reason");
        assert_eq!((self.code, stop), (0, Some("refusal_free")), "{}", self.said);
        let (src, program) = (self.root.join("src"), self.root.join("prog"));
        let vfs = self.root.join("vfs.json");
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap();
        let image: &[&OsStr] = &["-ivfsoverlay".as_ref(), vfs.as_os_str()];
        for overlay in [&[], image] {
            let mut compiler = oracle::oracle().link();
            compiler
                .arg("-std=c++20")
                .args(overlay)
                .args(self.units.iter().map(|unit| src.join(unit)));
            let out = compiler.arg("-o").arg(&program).output().unwrap();
            assert!(out.status.success(), "{}\n{patch}", String::from_utf8_lossy(&out.stderr));
            let out = proc::built(&program).output().unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{overlay:?}\n{patch}");
        }
    }

    /// Nothing is published. The list.
    fn list(&self) -> Value {
        let stop = get_str(&self.summary, "stop_reason");
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap_or_default();
        assert_eq!((self.code, stop), (1, Some("conflicts")), "{}\n{patch}", self.said);
        for file in ["final.patch", "vfs.json"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        let list = fs::read(self.root.join("rounds/conflicts.json")).unwrap();
        json::parse(&list).unwrap()
    }

    /// Nothing is published. The items of the list.
    fn refused(&self) -> Vec<Value> {
        items(&self.list()).to_vec()
    }
}

/// `name` is both entities of `program` without their namespaces, as a message has it, and `kind`
/// that of a line of the steps file. `column` is that of the other one in `n.cpp`. `under` rows of
/// `m.cpp` are no items, as its digest is equal: what verify's records find there, and that the
/// name finds the other entity (`spec/landed/migrate/WP-1152.md` §3).
fn clash(program: &str, (name, kind): (&str, &str), (line, column): (u64, u64), under: u64) {
    let ran = run(program);
    let list = ran.list();
    let counted = get_field(&list, "rows_under_an_equal_digest").unwrap();
    assert_eq!(["readers", "rows"].map(|key| get_u64(counted, key)), [Some(1), Some(under)]);
    let found = items(&list);
    let [item] = found else { panic!("{found:?}") };
    assert_eq!(what(item), ["collision/declaration", "ownership_merge", "conflict", "refused"]);
    let (mover, other) = (format!("legacy::{name}"), format!("acme::{name}"));
    let both = [[&*mover, "subject", "moves"], [&*other, "other", "destination"]];
    assert_eq!(entities(item), both);
    // No reader reads both.
    assert!(strings(readers(item), "first").is_empty(), "{item:?}");
    let message = format!("ownership_merge: `{other}` is declared in n.cpp too");
    assert_eq!(get_str(item, "message"), Some(&*message));
    let at = get_field(item, "declaration").unwrap();
    assert_eq!(get_str(at, "file"), ran.root.join("src/n.cpp").to_str());
    assert_eq!(["line", "column"].map(|key| get_u64(at, key)), [Some(line), Some(column)]);
    let bare = name.trim_end_matches("()");
    let offered: Vec<_> = steps(item).into_iter().map(|[step, line, _]| [step, line]).collect();
    let [rename, stay] =
        [format!("rename legacy::{bare} {bare}_legacy {kind}"), format!("stay {mover}")];
    for want in [[Some("rename"), Some(&*rename)], [Some("stay"), Some(&*stay)]] {
        assert!(offered.contains(&want), "{offered:?}");
    }
    renamed(program, &ran, bare, kind, "5 9\n");
}

/// The way out: the sources with the mover renamed, and the line that checks it. Both print the
/// `expected`.
fn renamed(program: &str, ran: &Ran, bare: &str, kind: &str, expected: &str) {
    let src = ran.root.join("src");
    let command = format!(
        "{} rename --from legacy::{bare} --to {bare}_moved --kind {kind} --db {} --owned {} \
         --write",
        slip_bin().display(),
        src.join("compile_commands.json").display(),
        src.display()
    );
    let (code, said) = shell(&ran.root, &command);
    assert_eq!(code, 0, "{said}");
    let line = format!("rename legacy::{bare} {bare}_moved");
    let again = run_from(&format!("{program}-renamed"), &src, &line, &ONLY);
    assert!(again.said.contains(&format!("checked: {line}")), "{}", again.said);
    again.prints(expected);
}

#[test]
fn wp1152_two_inline_functions_of_one_name_are_not_joined() {
    clash("functions", ("k()", "function"), (1, 29), 4);
}

#[test]
fn wp1152_two_variables_of_one_name_are_not_joined() {
    clash("variables", ("k", "variable"), (1, 22), 6);
}

#[test]
fn wp1152_two_inline_variables_of_one_name_are_not_joined() {
    clash("inline-variables", ("k", "variable"), (1, 29), 6);
}

#[test]
fn wp1152_two_inline_tables_of_one_name_are_not_joined() {
    clash("inline-tables", ("tab", "variable"), (2, 42), 6);
}

/// An overload is another function after the move too.
#[test]
fn wp1152_an_overload_is_no_clash() {
    run("overload").prints("5 9\n");
}

/// A function and a variable of the destination with internal linkage are of their unit alone.
#[test]
fn wp1152_internal_linkage_in_the_destination_is_no_clash() {
    run("static-in-the-destination").prints("6 11\n");
}

/// The same of those that move.
#[test]
fn wp1152_internal_linkage_of_what_moves_is_no_clash() {
    run("static-that-moves").prints("6 11\n");
}

#[test]
fn wp1152_an_entity_of_an_unnamed_namespace_is_no_clash() {
    run("unnamed-namespace").prints("5 9\n");
}

/// `n.cpp` reads both, and its error is the item (`spec/landed/migrate/WP-950.md` §1, record 1).
/// The unit that reads the mover alone adds no second one. That its own name is not decided is
/// an item of another class.
#[test]
fn wp1152_two_declarations_in_one_reader_are_one_item() {
    let found = run("one-reader").refused();
    let all: Vec<_> = found.iter().map(|item| [what(item)[0], what(item)[1]]).collect();
    assert_eq!(all, [["collision/declaration", "sema_redefinition"], ["proof", "slot"]]);
    let first = strings(readers(&found[0]), "first");
    assert!(first.len() == 1 && first[0].ends_with("/n.cpp"), "{first:?}");
}

/// The items of `ran` that say that two declarations become one.
fn collisions(ran: &Ran) -> Vec<Value> {
    let mut found = ran.refused();
    found.retain(|item| what(item)[0] == "collision/declaration");
    found
}

/// The one item of class `collision/declaration`, that of a reader which has both names of `k()`
/// and so refuses the move, and the way out.
fn of_a_reader(program: &str, reader: &str, expected: &str) {
    let ran = run(program);
    let found = collisions(&ran);
    let [item] = &found[..] else { panic!("{found:?}") };
    assert_eq!(what(item), ["collision/declaration", "digest_unknown", "conflict", "refused"]);
    let both = [["legacy::k()", "subject", "moves"], ["acme::k()", "other", "destination"]];
    assert_eq!(entities(item), both);
    let first = strings(readers(item), "first");
    assert!(first.len() == 1 && first[0].ends_with(reader), "{first:?}");
    let offered: Vec<_> = steps(item).into_iter().map(|[step, ..]| step).collect();
    for want in ["rename", "stay"] {
        assert!(offered.contains(&Some(want)), "{offered:?}");
    }
    renamed(program, &ran, "k", "function", expected);
}

/// `n.cpp` has `acme::k` and a declaration of `legacy::k` (WP-1152 §3).
#[test]
fn wp1154_a_reader_with_both_declarations_has_one_item() {
    of_a_reader("declared-beside", "/n.cpp", "5 9\n");
}

/// A third unit reads the headers of both.
#[test]
fn wp1154_a_third_reader_of_both_has_one_item() {
    of_a_reader("third-reader", "/p.cpp", "5 9 95\n");
}

/// That unit is refused because the digest does not speak for it, so what its records say stays: the
/// name of `legacy::k()` in it finds the other one.
#[test]
fn wp1154_the_row_of_a_reader_the_digest_does_not_speak_for_stays() {
    let found = run("third-reader").refused();
    let bound: Vec<_> = found.iter().filter(|item| what(item)[1] == "denotes_other").collect();
    let [item] = bound[..] else { panic!("{found:?}") };
    assert_eq!(what(item), ["collision/binding", "denotes_other", "conflict", "refused"]);
    let message = "the name of legacy::k() is bound to acme::k()";
    assert_eq!(get_str(item, "message"), Some(message));
    let first = strings(readers(item), "first");
    assert!(first.len() == 1 && first[0].ends_with("/p.cpp"), "{first:?}");
}

/// The items of `functions` where the digest is not the only judge: class, kind and message.
const FIVE: [[&str; 3]; 5] = [
    ["collision/binding", "denotes_other", "the name of legacy::k() is bound to acme::k()"],
    [
        "collision/declaration",
        "ownership_merge",
        "ownership_merge: `acme::k()` is declared in n.cpp too",
    ],
    ["proof", "Added", "Added: acme"],
    ["proof", "Added", "Added: acme::k()"],
    ["proof", "Removed", "Removed: legacy::k()"],
];

/// Where the outcome digest is not the only judge, the row stays beside the item of the two
/// declarations, as what else the records of `m.cpp` say. With `first` the digest of `m.cpp` is
/// asked, and it is equal.
#[test]
fn wp1154_without_the_digest_alone_the_row_stays_beside_the_item() {
    let sources = Path::new(PROGRAMS).join("functions");
    for (tag, judge) in [("off", &[][..]), ("first", &["--outcome-digest", "first"])] {
        let found = run_from(&format!("functions-{tag}"), &sources, "", judge).refused();
        let said = |item| [what(item)[0], what(item)[1], get_str(item, "message").unwrap()];
        let mut all: Vec<_> = found.iter().map(said).collect();
        all.sort_unstable();
        assert_eq!(all, FIVE, "{tag}: {all:#?}");
    }
}

/// The same clash of `k()`, and one of `j()` that no reader has: each has its item.
#[test]
fn wp1154_two_pairs_keep_two_items() {
    let found = collisions(&run("two-pairs"));
    let mut named: Vec<_> = found.iter().map(|item| (what(item)[1], entities(item))).collect();
    named.sort();
    let pair = |mover, other| vec![[mover, "subject", "moves"], [other, "other", "destination"]];
    let want = [
        ("digest_unknown", pair("legacy::k()", "acme::k()")),
        ("ownership_merge", pair("legacy::j()", "acme::j()")),
    ];
    assert_eq!(named, want);
}

/// This states a LIMIT. The two entities of each program can be one, and the program would print
/// the same after the move: an alias of one type, a concept of one text, a class that no unit
/// defines, and unnamed enumerations that a shared name of an enumerator makes one. The fold asks
/// for none of that and refuses them. A narrower fold turns this test.
#[test]
fn wp1154_limit_right_code_that_is_refused() {
    for (program, name) in [
        ("limit-alias", "T"),
        ("limit-concept", "Small"),
        ("limit-forward-class", "Opaque"),
        ("limit-unnamed-enum", "(anonymous enum)"),
    ] {
        let found = collisions(&run(program));
        let [item] = &found[..] else { panic!("{program}: {found:?}") };
        let refused = ["collision/declaration", "ownership_merge", "conflict", "refused"];
        assert_eq!(what(item), refused, "{program}");
        let (mover, other) = (format!("legacy::{name}"), format!("acme::{name}"));
        let both = [[&*mover, "subject", "moves"], [&*other, "other", "destination"]];
        assert_eq!(entities(item), both, "{program}");
        let offered: Vec<_> = steps(item).into_iter().map(|[step, ..]| step).collect();
        assert!(offered.contains(&Some("stay")), "{program}: {offered:?}");
    }
}

/// This states a LIMIT (`spec/landed/migrate/WP-1154.md` §2). `n.cpp` has both declarations, and
/// the other one is in a file that is not owned. The refusal of its move has no key for it, so
/// nothing tells that the item of the fold is of the same two, and both are listed.
#[test]
fn wp1154_limit_a_read_only_declaration_has_two_items() {
    let found = collisions(&run("limit-read-only"));
    let mut kinds: Vec<_> = found.iter().map(|item| what(item)[1]).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["digest_unknown", "ownership_merge"]);
    let both = [["legacy::k()", "subject", "moves"], ["acme::k()", "other", "read_only"]];
    for item in &found {
        assert_eq!(entities(item), both);
    }
}

/// This states a LIMIT (the same section). `n.cpp` has a `static acme::k` of its own beside the
/// mover, and the `acme::k` of `o.cpp` is another function. Both have one key in the list, so the
/// two clashes are one item.
#[test]
fn wp1154_limit_a_static_namesake_shares_the_item() {
    let found = collisions(&run("limit-static-namesake"));
    let [item] = &found[..] else { panic!("{found:?}") };
    assert_eq!(what(item)[1], "digest_unknown");
    let both = [["legacy::k()", "subject", "moves"], ["acme::k()", "other", "destination"]];
    assert_eq!(entities(item), both);
}
