//! WP-1127 (`spec/landed/migrate/WP-1127.md`): what the records find in a reader whose
//! outcome digest is equal is no item where something else holds the reader.
use super::conflict_list::{id, items, readers, what};
use super::plan_gaps::ENGINE;
use super::wp438_judge::run_text;
use super::wp463_ladders::report;
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const UNDER: &str = "rows_under_an_equal_digest";
const MERGE: [&str; 2] = ["collision/declaration", "ownership_merge"];
const BOUND: [&str; 2] = ["collision/binding", "denotes_other"];

/// `wide/seventh/small/alias-beside-its-class`: before the move `Int` finds the alias only,
/// and after it also the class that the alias names.
const ALIAS_DEP: &str = "#pragma once\nnamespace acme { struct Int { int v = 0; }; }\n";
const ALIAS_RES: &str = "#pragma once\n#include \"dep/dep.h\"\n\
    namespace legacy { struct Here {}; namespace inner { using Int = acme::Int; \
    struct Other { Int i; }; } }\n";

/// The program of WP-979: a directive that names, by a macro, a namespace of which a part
/// moves. The records have two rows of it, and the outcome digest is equal.
pub(super) const PART_DEP: &str = "#pragma once\nnamespace legacy::part::shared {\n\
    class Info { public: int v() const { return 1; } };\n}\n";
pub(super) const PART: &str = "#include \"dep/part.h\"\n#define SHARED part::shared\n\
    namespace legacy::part::shared { struct Own { int n; }; }\n\
    namespace legacy {\nusing namespace SHARED;\n\
    int own(const Info *i) { return i ? i->v() : Own{0}.n; }\n}\n";
const MAIN: &str = "int main() { return legacy::own(nullptr); }\n";

/// The clash of `wp477_a_merge_with_and_without_a_dependency_call_is_a_conflict`: one unit
/// defines the function, and another sees the destination's own.
const HOOK: &str = "namespace legacy { int hook(int x){return x;} }\n";
const HOOK_DEP: &str = "namespace acme { int hook(int); }\n";
const SEES: &str = "#include \"dep/d.h\"\n";
pub(super) const CLASH: [(&str, &str); 3] =
    [("hook.cpp", HOOK), ("sees.cpp", SEES), ("dep/d.h", HOOK_DEP)];

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
}

/// `judgments` of the one pass that the digest judges.
fn run(
    name: &str,
    (judgments, standard): (&str, &str),
    steps: &str,
    files: &[(&str, &str)],
    more: &[&str],
) -> Ran {
    let root = test_root(&format!("wp1127-{name}-{}", &standard[3..]));
    let [rounds, declared] = ["rounds", "declared"].map(|f| root.join(f).display().to_string());
    let own = ["--rounds-dir", &rounds, "--declared", &declared];
    let options = [ENGINE, &own, more].concat();
    let [(_, main), rest @ ..] = files else { panic!("no file") };
    let (code, said) = run_text(&root, judgments, main, steps, rest, (&options, standard), |_| ());
    Ran { root, code, said }
}

impl Ran {
    /// Nothing is published: the list, and its text.
    fn refused(&self, code: i32) -> (Value, String) {
        assert_eq!(self.code, code, "{}", self.said);
        for file in ["final.patch", "vfs.json", "declared"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        let [list, text] = ["conflicts.json", "conflicts.txt"]
            .map(|file| fs::read_to_string(self.root.join("rounds").join(file)).unwrap());
        (json::parse(list.as_bytes()).unwrap(), text)
    }

    fn published(&self) {
        assert_eq!(self.code, 0, "{}", self.said);
        assert!(!fs::read_to_string(self.root.join("final.patch")).unwrap().is_empty());
        assert!(!self.root.join("rounds/conflicts.json").exists());
    }

    /// The same counts are in the list, in its text, and in the summary.
    fn not_listed(&self, readers: u64, rows: u64) {
        let (list, text) = self.refused(1);
        let summary = json::parse(&fs::read(self.root.join("summary.json")).unwrap()).unwrap();
        let control = report(&summary).get("judged_control").unwrap();
        for of in [&list, get_field(control, "conflicts").unwrap()] {
            let under = get_field(of, UNDER).unwrap();
            let told = ["readers", "rows"].map(|key| get_u64(under, key));
            assert_eq!(told, [Some(readers), Some(rows)], "{text}");
        }
        let line = format!(
            "not listed: {rows} row(s) of {readers} reader(s) whose outcome digest is equal"
        );
        let lines = text.lines().filter(|line| line.starts_with("not listed: "));
        let wanted: &[&str] = if rows == 0 { &[] } else { &[&line] };
        assert_eq!(lines.collect::<Vec<_>>(), wanted, "{text}");
    }
}

/// Class and kind of each item.
fn kinds(list: &Value) -> Vec<[&str; 2]> {
    let of = |item| {
        let [class, kind, ..] = what(item);
        [class, kind]
    };
    items(list).iter().map(of).collect()
}

fn with_clash<'a>(files: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    files.iter().copied().chain(CLASH).collect()
}

/// The alias beside its class, and the directive whose rows the digest overrules.
fn alias_and_part() -> String {
    format!(
        "#include \"res.h\"\n{PART}using namespace legacy;\nusing namespace legacy::inner;\n\
         int main() {{ Here h; Int i; Other o; return i.v + o.i.v + own(nullptr); }}\n"
    )
}

/// §1, the image bars the reader. The name that finds another entity is the one item of it, and
/// the rows of the directive and of the alias are counted.
#[test]
fn wp1127_a_name_that_finds_another_is_the_only_item_of_its_reader() {
    let main = alias_and_part();
    let files = with_clash(&[
        ("m.cpp", &*main),
        ("res.h", ALIAS_RES),
        ("dep/dep.h", ALIAS_DEP),
        ("dep/part.h", PART_DEP),
    ]);
    for standard in STANDARDS {
        let ran = run("alias", ("1", standard), "", &files, &[]);
        let (list, text) = ran.refused(1);
        assert_eq!(kinds(&list), [BOUND, MERGE], "{text}");
        ran.not_listed(1, 2);
    }
}

/// WP-1128: without the clash nothing holds that reader, since its digest is equal.
#[test]
fn wp1128_a_name_beside_the_rows_of_a_directive_is_published() {
    let main = alias_and_part();
    let files = [
        ("m.cpp", &*main),
        ("res.h", ALIAS_RES),
        ("dep/dep.h", ALIAS_DEP),
        ("dep/part.h", PART_DEP),
    ];
    for standard in STANDARDS {
        for judgments in ["1", "40"] {
            let name = format!("alias-alone-{judgments}");
            run(&name, (judgments, standard), "", &files, &[]).published();
        }
    }
}

/// §1, the image alone bars the reader: the clash is the one item, and it has no row of the
/// unit with the directive.
#[test]
fn wp1127_a_clash_lists_no_row_of_an_accepted_reader() {
    let main = format!("{PART}{MAIN}");
    let files = with_clash(&[("m.cpp", &main), ("dep/part.h", PART_DEP)]);
    for standard in STANDARDS {
        let ran = run("clash", ("1", standard), "", &files, &[]);
        let (list, text) = ran.refused(1);
        assert_eq!(kinds(&list), [MERGE], "{text}");
        assert!(!text.contains("m.cpp"), "{text}");
        ran.not_listed(1, 2);
    }
}

/// §1, the digest does not speak for the reader: `--hold-unseen-rows` keeps each row, also
/// beside a clash.
#[test]
fn wp1127_a_held_row_is_listed() {
    const ROWS: [[&str; 2]; 2] = [["proof", "Removed"], ["proof", "Added"]];
    let main = format!("{PART}{MAIN}");
    let alone = [("m.cpp", &*main), ("dep/part.h", PART_DEP)];
    let cases = [
        ("held", alone.to_vec(), ROWS.to_vec()),
        ("held-clash", with_clash(&alone), [&ROWS[..], &[MERGE]].concat()),
    ];
    for standard in STANDARDS {
        for (name, files, wanted) in &cases {
            let ran = run(name, ("1", standard), "", files, &["--hold-unseen-rows"]);
            let (list, text) = ran.refused(1);
            assert_eq!(kinds(&list), *wanted, "{text}");
            ran.not_listed(0, 0);
        }
    }
}

/// §1: a reader whose digest differs keeps its items beside a clash.
#[test]
fn wp1127_a_reader_that_differs_keeps_its_items_beside_a_clash() {
    let dep = "#pragma once\nnamespace legacy::vend { struct Handle {}; }\n\
        #define SIZE(stmt) (static_cast<void>(stmt), sizeof(#stmt))\n";
    let other = "#include \"dep/size.h\"\n\
        namespace legacy { inline int say() { return SIZE(vend::Handle()); } }\n\
        int other() { return legacy::say(); }\n";
    let main = format!("{PART}{MAIN}");
    let files = with_clash(&[
        ("m.cpp", &main),
        ("dep/part.h", PART_DEP),
        ("other.cpp", other),
        ("dep/size.h", dep),
    ]);
    for standard in STANDARDS {
        let ran = run("differs", ("1", standard), "", &files, &[]);
        let (list, text) = ran.refused(1);
        assert_eq!(kinds(&list), [["proof", "digest_different"], MERGE], "{text}");
        let witness = get_str(readers(&items(&list)[0]), "witness").unwrap();
        assert!(witness.ends_with("other.cpp"), "{text}");
        ran.not_listed(0, 0);
    }
}

/// §1: with nothing else against it the reader is accepted, as before.
#[test]
fn wp1127_an_equal_digest_alone_publishes() {
    let main = format!("{PART}{MAIN}");
    let files = [("m.cpp", &*main), ("dep/part.h", PART_DEP)];
    for standard in STANDARDS {
        run("alone", ("1", standard), "", &files, &[]).published();
    }
}

/// §3: a line for a row that is no item any more is stale, and the message says why.
#[test]
fn wp1127_a_line_for_a_row_that_is_no_item_is_stale() {
    let main = format!("{PART}{MAIN}");
    let alone = [("m.cpp", &*main), ("dep/part.h", PART_DEP)];
    for standard in STANDARDS {
        // The ids of the rows, which the option lists.
        let held = run("ids", ("1", standard), "", &alone, &["--hold-unseen-rows"]);
        let (list, _) = held.refused(1);
        for item in items(&list) {
            let line = format!("waive {} 0123456789abcdef \"looked at\"\n", id(item));
            let ran = run("stale", ("1", standard), &line, &with_clash(&alone), &[]);
            let (list, text) = ran.refused(3);
            assert_eq!(kinds(&list), [MERGE], "{text}");
            let why = "stale: the outcome digest of each reader of the row is equal, so the row \
                       is no item of the list and needs no line; nothing is published";
            assert!(ran.said.contains(why), "{}", ran.said);
        }
    }
}
