//! WP-1110 and WP-1157 (`spec/landed/migrate/`): a round of repairs that makes readers worse is
//! judged once. If more readers gain by it the search goes on from its image, and here it has
//! nothing more to propose. Otherwise it ends on the image before. The run ends with the list.
use super::reread::program;
use super::waits::{repairs, run};
use super::{field, json, judged, rows};
use slip_model::json::Value;
use std::{collections::BTreeSet, fs, path::Path};

/// The step of a run in which the readers of an image are judged last.
const JUDGED: &str = "compiled comparison";

fn number(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or_else(|| panic!("{key}: {v:?}"))
}

/// `<letter><n>.cpp` for the first `of` numbers, as the run names them.
fn units(root: &Path, letter: &str, of: usize) -> BTreeSet<String> {
    (0..of).map(|n| root.join(format!("src/{letter}{n}.cpp")).display().to_string()).collect()
}

/// `good` and `bad` as in [`repairs`]. Each of the `bad` steps cures `a<b>.cpp` and harms
/// `c<b>.cpp`, and each of the `good` ones cures `g<n>.cpp`.
fn check_round(good: usize, bad: usize, kept: bool) {
    let tag = format!("{good} good, {bad} bad");
    let root = program("wp1110-worse", &repairs(good, bad));
    let ran = run(&root, "keep", &[]);
    let [stdout, patch, image, list, words, _] = &ran.ended.files;
    assert_eq!(ran.ended.code, Some(1), "{tag}: {stdout:?}");
    assert!(patch.is_none() && image.is_none(), "{tag}: {patch:?} {image:?}");

    let summary = json::parse(&fs::read(root.join("out/summary.json")).unwrap()).unwrap();
    let control = judged(&summary);
    assert_eq!(field(&summary, "stop_reason"), "conflicts", "{tag}");
    assert_eq!(field(control, "stop"), if kept { "rejected" } else { "readers_worse" }, "{tag}");
    assert_eq!(number(control, "judgments"), 2, "{tag}");

    // No image of one step alone: nothing is reduced or built after the second judgment.
    let judged = ran.steps.iter().filter(|step| *step == JUDGED).count();
    assert_eq!(judged, 2, "{tag}: {:?}", ran.steps);
    let end = ran.steps.iter().rposition(|step| step == JUDGED).unwrap();
    let built = |step: &String| step == "reduce" || step == "image";
    assert!(!ran.steps[end..].iter().any(built), "{tag}: {:?}", ran.steps);

    // The list is that of the image that more readers accept.
    let (harmed, mut cured) = (units(&root, "c", bad), units(&root, "a", bad));
    cured.extend(units(&root, "g", good));
    let refused = if kept { &harmed } else { &cured };
    let why = rows(control.get("unpublished").unwrap(), "readers");
    let names: Vec<_> = why.iter().map(|reader| field(reader, "main").to_owned()).collect();
    assert_eq!(names.len(), refused.len(), "{tag}: {names:?}");
    assert_eq!(&names.into_iter().collect::<BTreeSet<_>>(), refused, "{tag}");
    let list = json::parse(list.as_ref().unwrap().as_bytes()).unwrap();
    let counts = list.get("readers").unwrap();
    let accepted = 1 + 2 * bad + good - refused.len();
    assert_eq!(number(counts, "accepted") as usize, accepted, "{tag}: {counts:?}");
    let not_accepted = number(counts, "refused") + number(counts, "not_parsed");
    assert_eq!(not_accepted as usize, refused.len(), "{tag}: {counts:?}");
    let of_items = rows(&list, "items").iter();
    let of_items = of_items.flat_map(|item| rows(item.get("readers").unwrap(), "first"));
    let of_items: BTreeSet<_> = of_items.map(|main| main.as_str().unwrap().to_owned()).collect();
    assert_eq!(&of_items, refused, "{tag}");

    // Each worse reader has the one step in what it read.
    let worse = list.get("got_worse").unwrap();
    assert_eq!(worse.get("kept"), Some(&Value::Bool(kept)), "{tag}");
    let round = if kept {
        let [round] = rows(worse, "rounds") else { panic!("{tag}: {worse:?}") };
        let counts = ["judgment", "still_refused"].map(|key| number(round, key) as usize);
        assert_eq!(counts, [2, bad], "{tag}");
        round
    } else {
        assert_eq!(worse.get("rounds"), None, "{tag}");
        worse
    };
    let counts = ["gained", "readers", "steps_of_round"].map(|key| number(round, key) as usize);
    assert_eq!(counts, [cured.len(), bad, good + bad], "{tag}");
    let each = rows(round, "each");
    let in_order: Vec<_> = each.iter().map(|reader| field(reader, "reader").to_owned()).collect();
    assert_eq!(in_order, harmed.iter().cloned().collect::<Vec<_>>(), "{tag}");
    let words = words.as_ref().unwrap();
    for (b, reader) in each.iter().enumerate() {
        let [step] = rows(reader, "steps") else { panic!("{tag}: {reader:?}") };
        assert_eq!(number(reader, "count"), 1, "{tag}");
        let (at, header) = (step.get("place").unwrap(), root.join(format!("src/u{b}.h")));
        let header = header.display();
        assert_eq!(field(at, "file"), header.to_string(), "{tag}");
        let (line, column) = (number(at, "line"), number(at, "column"));
        // At `legacy::` of `inline int READ(TYPE legacy::S<b>::*)`.
        assert_eq!((line, column), (1, 22), "{tag}");
        let spelling = format!("::acme::S{b}");
        assert_eq!(field(step, "spelling"), spelling, "{tag}");
        let said = format!(
            "  {}, 1 step(s) in what it read: {header}:{line}:{column} `{spelling}`\n",
            field(reader, "reader")
        );
        assert!(words.contains(&said), "{tag}: {said}\n{words}");
    }
    let (end, then, why) = if kept {
        (
            format!(
                " at judgment 2; the search went on from its image, and {bad} of them are refused \
                 at the end"
            ),
            "goes on from the image of judgment 2",
            "each spelling that the search has for what is rejected was tried, and readers still \
             reject the image",
        )
    } else {
        (
            "; the list is of the image before it".to_owned(),
            "ends on the image before",
            "a round of steps made readers worse; the search ended on the image that more readers \
             accept",
        )
    };
    let (gained, round) = (cured.len(), good + bad);
    let said = format!(
        "got worse: {bad} reader(s), and {gained} gained, by a round of {round} step(s){end}\n"
    );
    assert!(words.contains(&said), "{tag}: {said}\n{words}");
    for of in [&list, control, &summary] {
        assert_eq!(field(of, "why_stopped"), why, "{tag}");
        assert_eq!(of.get("got_worse"), Some(worse), "{tag}");
    }
    let log = fs::read_to_string(root.join("out/rounds/run.log")).unwrap();
    let note = format!("] readers worse: {bad}, gained {gained}, round of {round} steps, {then}");
    assert!(log.lines().any(|line| line.ends_with(&note)), "{tag}: {note}\n{log}");
    assert!(!log.contains("] projection "), "{tag}: {log}");
}

pub(super) fn check() {
    check_round(1, 1, true);
    check_round(2, 2, true);
    // As many readers got worse as gained.
    check_round(0, 2, false);
}
