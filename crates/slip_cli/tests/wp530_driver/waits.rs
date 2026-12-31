//! WP-1048, `spec/landed/migrate/WP-1048.md` section 2: the units of a refuted batch whose
//! answers are not held wait for one run of the pool, and the run ends as if they were.
use super::reread::{Ended, HEADER, program, run_driven};
use super::{field, json, rows};
use slip_model::json::Value;
use std::{fs, path::Path};

/// `good + 2 * bad` readers in which `acme::` is ambiguous, each with a repair of its
/// own. As in `migrate_run/reread_definitions.rs`, `u<b>.h` is repaired for `a<b>.cpp`,
/// and that makes `c<b>.cpp` wrong. So a batch has `good + bad` units, `bad` of them
/// refuted.
fn repairs(good: usize, bad: usize) -> Vec<(String, String)> {
    let ambiguous = "#include \"common.h\"\nnamespace other { namespace acme { int q(); } }\n\
                     using namespace other;\n";
    let lines =
        |of: usize, line: fn(usize) -> String| (0..of).map(line).collect::<Vec<_>>().concat();
    let classes = lines(bad, |b| format!("struct C{b} {{ int x; }};\n"));
    let moving = lines(bad, |b| format!("struct S{b} {{ int v; }};\n"));
    let functions = lines(good, |n| format!("inline int k{n}() {{ return {n}; }}\n"));
    let header = format!("{HEADER}{classes}namespace legacy {{\n{moving}{functions}}}\n");
    let mut files = vec![
        ("common.h".to_owned(), header),
        ("m.cpp".to_owned(), "int main() { return 0; }\n".to_owned()),
    ];
    for b in 0..bad {
        let shared = format!("inline int READ(TYPE legacy::S{b}::*) {{ return 3; }}\n");
        files.push((format!("u{b}.h"), shared));
        let plain = "#include \"common.h\"\n";
        for (name, before, ty) in [
            (format!("a{b}"), ambiguous, "int".to_owned()),
            (format!("c{b}"), plain, format!("C{b}")),
        ] {
            let text = format!(
                "{before}#define TYPE {ty}\n#define READ read_{name}\n#include \"u{b}.h\"\n\
                 int {name}() {{ return read_{name}(nullptr); }}\n"
            );
            files.push((format!("{name}.cpp"), text));
        }
    }
    files.extend((0..good).map(|n| {
        let text = format!("{ambiguous}int g{n}() {{ return legacy::k{n}(); }}\n");
        (format!("g{n}.cpp"), text)
    }));
    files
}

/// The step in which the pool reads the definition sets.
const READ: &str = "definition sets, re-read";

struct Ran {
    ended: Ended,
    /// The names of the run's steps, without their numbers.
    steps: Vec<String>,
    /// How many images each reading of the definition sets was for.
    readings: Vec<usize>,
    /// The units that waited, each with the size of its batch.
    waited: Vec<(usize, usize)>,
}

fn run(root: &Path, held: &str, more: &[&str]) -> Ran {
    let (ended, stderr) = run_driven(root, ("WP1048_HELD", held), more);
    let read = |name: &str| fs::read_to_string(root.join("out/rounds").join(name)).unwrap();
    let times = json::parse(read("run-times.json").as_bytes()).unwrap();
    let name = |step: &Value| {
        let name = field(step, "name");
        name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end().to_owned()
    };
    let log = read("run.log");
    let notes = log.lines().filter_map(|l| l.split_once("] for units that stay"));
    let images = |(_, note): (&str, &str)| match note.strip_prefix(" in ") {
        Some(rest) => rest.split_once(" images: ").unwrap().0.parse().unwrap(),
        None => 1,
    };
    let unit = |line: &str| {
        let (n, of) = line.strip_prefix("slip: waited: unit ")?.split_once(" of ")?;
        Some((n.parse().unwrap(), of.parse().unwrap()))
    };
    Ran {
        ended,
        steps: rows(&times, "steps").iter().map(name).collect(),
        readings: notes.map(images).collect(),
        waited: stderr.lines().filter_map(unit).collect(),
    }
}

/// The units and the refuted ones of each trial that the summary has.
fn trials(root: &Path) -> Vec<[usize; 2]> {
    let summary = fs::read(root.join("out/summary.json")).unwrap();
    let summary = json::parse(&summary).unwrap();
    let ladders = rows(&summary, "rounds")[0].get("site_ladders").unwrap();
    let generations = rows(ladders.get("judged_control").unwrap(), "generations");
    let trial = |t: &Value| {
        let Some(Value::Object(exact)) = t.get("exact") else { panic!("{t:?}") };
        [rows(t, "units").len(), exact.len()]
    };
    generations.iter().flat_map(|g| rows(g, "trials")).map(trial).collect()
}

/// Batches of 2, 4 and 8 units. What each run ends with, the units that wait for the
/// readers and the pool runs of the charge.
pub(super) fn check() {
    // With `--back-out` the report has the trials of the last search only, where what the
    // refuted units name stays.
    for (good, bad, more, searched) in [
        (1, 1, &[][..], [[2, 1], [1, 0]].as_slice()),
        (2, 2, &[], &[[4, 2], [2, 0]]),
        (7, 1, &[], &[[8, 1], [7, 0]]),
        (2, 2, &["--back-out"], &[[2, 0]]),
    ] {
        let batch = good + bad;
        let tag = format!("{batch} units, {bad} refuted, {more:?}");
        let root = program("wp1048-waits", &repairs(good, bad));
        let [held, open] = ["keep", "lose"].map(|how| {
            let ran = run(&root, how, more);
            assert_eq!(trials(&root), searched, "{tag} {how}");
            ran
        });
        // One is a list and one is a patch, so that no comparison is of nothing.
        let [_, patch, _, list, ..] = &held.ended.files;
        let published = !more.is_empty();
        assert_eq!((patch.is_some(), list.is_some()), (published, !published), "{tag}");
        assert_eq!(held.ended.code, Some(i32::from(!published)), "{tag}");
        assert!(open.ended == held.ended, "{tag}: {:#?}\n{:#?}", held.ended, open.ended);

        // No unit waits for an answer that is held. The first image asks, and with
        // `--back-out` that of the next plan.
        assert_eq!((held.waited, held.readings), (vec![], vec![1; 1 + more.len()]), "{tag}");
        // Else all of them wait, for one run of the pool.
        let all: Vec<_> = (0..batch).map(|n| (n, batch)).collect();
        assert_eq!(open.waited, all, "{tag}");
        let several: Vec<_> = open.readings.iter().filter(|&&images| images != 1).collect();
        assert_eq!(several, [&batch], "{tag}: {:?}", open.readings);
        let readings = open.steps.iter().filter(|step| *step == READ).count();
        assert_eq!(readings, open.readings.len(), "{tag}: {:?}", open.steps);
        let of_each = |step: &'static str| std::iter::repeat_n(step, batch);
        let charge: Vec<_> = std::iter::once("compiled comparison")
            .chain(of_each("reduce"))
            .chain([READ])
            .chain(of_each("image"))
            .collect();
        let charges = open.steps.windows(charge.len()).filter(|steps| *steps == charge).count();
        assert_eq!(charges, 1, "{tag}: {:?}", open.steps);
    }
}
