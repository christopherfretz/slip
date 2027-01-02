//! Two owned units that no reader reads together, each with an entity of one name: one in the
//! namespace that moves and one in the destination (WP-1152, `spec/landed/migrate/WP-1152.md`).
//! Each program is a directory in `two_units_one_name/`, all of it owned. Every run judges by the
//! outcome digest alone, and that is equal in each reader.
use super::conflict_list::{entities, items, readers, strings, what};
use super::conflict_resolutions::{shell, steps};
use super::*;
use std::ffi::OsStr;

const PROGRAMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/migrate_run/two_units_one_name");
const UNITS: [&str; 2] = ["m.cpp", "n.cpp"];

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
}

/// The sources of `program`.
fn run(program: &str) -> Ran {
    run_from(program, &Path::new(PROGRAMS).join(program), "")
}

/// Those in `from`, with the lines `steps` of a steps file.
fn run_from(tag: &str, from: &Path, steps: &str) -> Ran {
    let root = test_root(&format!("two-units-one-name-{tag}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for file in fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        if file.file_name() != "compile_commands.json" {
            fs::copy(file.path(), src.join(file.file_name())).unwrap();
        }
    }
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &UNITS);
    let lines = root.join("steps");
    fs::write(&lines, steps).unwrap();
    let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
    args.extend(os(&["--judged-control", "--judge-rounds", "40", "--outcome-digest", "only"]));
    args.extend(os(&["--placement-assumptions", "--unlisted-readonly"]));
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
    Ran { root, code, said, summary: json::parse(&summary).unwrap() }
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
            compiler.arg("-std=c++20").args(overlay).args(UNITS.map(|unit| src.join(unit)));
            let out = compiler.arg("-o").arg(&program).output().unwrap();
            assert!(out.status.success(), "{}\n{patch}", String::from_utf8_lossy(&out.stderr));
            let out = proc::built(&program).output().unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{overlay:?}\n{patch}");
        }
    }

    /// Nothing is published. The items of the list.
    fn refused(&self) -> Vec<Value> {
        let stop = get_str(&self.summary, "stop_reason");
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap_or_default();
        assert_eq!((self.code, stop), (1, Some("conflicts")), "{}\n{patch}", self.said);
        for file in ["final.patch", "vfs.json"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        let list = fs::read(self.root.join("rounds/conflicts.json")).unwrap();
        items(&json::parse(&list).unwrap()).to_vec()
    }
}

/// `name` is both entities of `program` without their namespaces, as a message has it, and `kind`
/// that of a line of the steps file. `column` is that of the other one in `n.cpp`.
fn clash(program: &str, (name, kind): (&str, &str), (line, column): (u64, u64)) {
    let ran = run(program);
    let found = ran.refused();
    let [item] = &found[..] else { panic!("{found:?}") };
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
    renamed(program, &ran, bare, kind);
}

/// The way out: the sources with the mover renamed, and the line that checks it. Both print the
/// same.
fn renamed(program: &str, ran: &Ran, bare: &str, kind: &str) {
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
    let again = run_from(&format!("{program}-renamed"), &src, &line);
    assert!(again.said.contains(&format!("checked: {line}")), "{}", again.said);
    again.prints("5 9\n");
}

#[test]
fn wp1152_two_inline_functions_of_one_name_are_not_joined() {
    clash("functions", ("k()", "function"), (1, 29));
}

#[test]
fn wp1152_two_variables_of_one_name_are_not_joined() {
    clash("variables", ("k", "variable"), (1, 22));
}

#[test]
fn wp1152_two_inline_variables_of_one_name_are_not_joined() {
    clash("inline-variables", ("k", "variable"), (1, 29));
}

#[test]
fn wp1152_two_inline_tables_of_one_name_are_not_joined() {
    clash("inline-tables", ("tab", "variable"), (2, 42));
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
