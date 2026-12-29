//! WP-636. A judgment rejects a moving unit, and the search has no step left:
//! the unit stays, and the image of the new plan is judged like any other.
//! `migrate_at` runs the program before the run and from the published image,
//! and both must return the same value.
use super::built::{gcc, gcc_13, with_linker};
use super::refused::TEXTS;
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_at, migrate_limited, migrate_within};
use super::wp584_compilers::{code_at, published};
use super::wp584_operators::write_image;
use super::wp610_equal_texts::pinned;
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const JUDGED: &[&str] = &["--judged-control"];

pub(super) fn control(summary: &Value) -> &Value {
    report(summary).get("judged_control").unwrap()
}

/// The units that stay because their opening is not written (WP-726), for each
/// plan. No image was judged before.
fn unwritten(summary: &Value) -> Vec<Vec<&str>> {
    let steps = match report(summary).get("unwritten_openings").unwrap() {
        // More than one pass: the rule is off.
        Value::Null => &[],
        steps => steps.as_array().unwrap(),
    };
    let steps = steps.iter();
    let names = |step| {
        let mut names: Vec<_> =
            rows(step, "units").iter().map(|u| get_str(u, "name").unwrap()).collect();
        names.sort_unstable();
        names
    };
    steps.map(names).collect()
}

/// The units that the control kept back, in the order of the judgments, with
/// the reason of the rejection and the readers it came from. Before them, the
/// units of openings that are not written, for `opening` and from no reader.
pub(super) fn stays(summary: &Value) -> Vec<(Vec<&str>, &str, Vec<&str>)> {
    let stays = rows(control(summary), "stays").iter().map(|stay| {
        let units = rows(stay, "units");
        let reasons: BTreeSet<_> = units.iter().map(|u| get_str(u, "reason").unwrap()).collect();
        let [reason] = Vec::from_iter(reasons)[..] else { panic!("{units:?}") };
        let readers = rows(stay.get("unpublished").unwrap(), "readers").iter();
        let mains = readers.map(|r| get_str(r, "main").unwrap().rsplit_once('/').unwrap().1);
        (units.iter().map(|u| get_str(u, "name").unwrap()).collect(), reason, mains.collect())
    });
    let unwritten = unwritten(summary).into_iter().map(|units| (units, "opening", vec![]));
    unwritten.chain(stays).collect()
}

/// How a run ends after its first image was rejected, in a pin.
pub(super) struct Then<'a> {
    pub(super) stop: &'a str,
    /// The cause of each stay, the file it speaks of, and what stays.
    pub(super) stays: &'a [&'a str],
    /// What the program returns, from the sources and from the image.
    pub(super) value: i32,
}

/// Each stay of a run in the words of [`Then`]. The printed text says the
/// same, also if nothing is left to write.
pub(super) fn causes(root: &Path, summary: &Value) -> Vec<String> {
    let text = fs::read_to_string(root.join("stdout")).unwrap();
    let said = |line: String| assert!(text.contains(&line), "no {line:?} in {text}");
    let cause = |stay: &Value| {
        let units = rows(stay, "units").iter();
        let mut names: Vec<_> =
            units.map(|u| (get_str(u, "name").unwrap(), get_str(u, "reason").unwrap())).collect();
        names.sort_unstable();
        let files = rows(stay, "files");
        if files.is_empty() {
            for (name, reason) in &names {
                said(format!("stays {name}: {reason}\n"));
            }
            let units: Vec<_> = names.iter().map(|(name, why)| format!("{why}: {name}")).collect();
            return units.join("; ");
        }
        let mut files: Vec<_> = files
            .iter()
            .map(|file| {
                let of = |key| get_str(file, key).unwrap();
                let (main, why, held) = (of("main"), of("why"), get_u64(file, "held").unwrap());
                let all = match of("reason") {
                    "file" => ["of ", ""],
                    "unverifiable" | "inputs" | "gate_files" => ["that ", " reads"],
                    other => panic!("{other}"),
                };
                let [before, after] = all;
                said(format!(
                    "stays all {before}{main}{after}: {held} mover(s) held back, {why}\n"
                ));
                assert!(files.len() > 1 || held == names.len() as u64, "{stay:?}");
                format!("{why}: all {before}{}{after}", main.rsplit_once('/').unwrap().1)
            })
            .collect();
        // The summary has them by the id of the reader, which has the path of
        // the scratch in it.
        files.sort_unstable();
        let names: Vec<_> = names.into_iter().map(|(name, _)| name).collect();
        format!("{}: {}", files.join("; "), names.join("; "))
    };
    let unwritten = unwritten(summary).into_iter().map(|names| {
        said(format!(": {} mover(s) stay, ", names.len()));
        names.iter().map(|name| format!("opening: {name}")).collect::<Vec<_>>().join("; ")
    });
    unwritten.chain(rows(control(summary), "stays").iter().map(cause)).collect()
}

/// Why each reader was rejected, word for word, in sorted lines: its file, the
/// reason and the message of each row, or the kind of a finding. ` x2` says
/// that two rows have the same line. The unit of a `split` is left out: its key
/// has the path of the scratch in it.
pub(super) fn rejection(unpublished: &Value) -> Vec<String> {
    let mut lines = BTreeMap::<_, usize>::new();
    for reader in rows(unpublished, "readers") {
        let main = get_str(reader, "main").unwrap().rsplit_once('/').unwrap().1;
        for row in rows(reader, "rows") {
            let evidence = get_field(row, "evidence");
            let key = |key| evidence.and_then(|e| get_str(e, key));
            let why = key("message").or(key("kind")).or(evidence.and_then(Value::as_str));
            let reason = get_str(row, "reason");
            let texts = [Some(main), reason, why.filter(|_| reason != Some("split"))];
            let line = texts.into_iter().flatten().collect::<Vec<_>>().join(": ");
            *lines.entry(line).or_default() += 1;
        }
    }
    let lines = lines.into_iter();
    lines.map(|(line, n)| if n > 1 { format!("{line} x{n}") } else { line }).collect()
}

/// A right image that no mode publishes: the run ends with the program as it is.
/// What rejects the first image, for each of its rows the reason with the
/// message or the kind. The ordinary mode names only the cause of the reader.
pub(super) fn lost(tag: &str, summary: &Value, patch: &str) -> Vec<String> {
    let stop = get_str(summary, "stop_reason");
    assert_eq!((stop, patch), (Some("base_verified"), ""), "{tag}");
    if get_field(summary, "site_ladders") != Some(&Value::Bool(true)) {
        let readers = rows(summary, "frozen_observers").iter();
        return readers.map(|r| get_str(r, "cause").unwrap().to_owned()).collect();
    }
    let ladders = report(summary);
    let refused: Vec<_> = match get_field(ladders, "judged_control") {
        None | Some(Value::Null) => {
            rows(&rows(ladders, "blame")[0], "refutations").iter().collect()
        }
        Some(control) => {
            let first = rows(control, "stays")[0].get("unpublished").unwrap();
            rows(first, "readers").iter().flat_map(|reader| rows(reader, "rows")).collect()
        }
    };
    let line = |row: &&Value| {
        let evidence = get_field(row, "evidence").unwrap();
        let why = get_str(evidence, "message").or(get_str(evidence, "kind")).unwrap();
        format!("{}: {why}", get_str(row, "reason").unwrap())
    };
    let mut lines: Vec<_> = refused.iter().map(line).collect();
    lines.sort_unstable();
    lines
}

/// The rejection that the first stay of a run answers.
pub(super) fn first_rejection(summary: &Value) -> Vec<String> {
    rejection(rows(control(summary), "stays")[0].get("unpublished").unwrap())
}

/// The run refused an image before anything stayed. Its end alone does not say
/// so: a run that has nothing to move ends `base_verified` too.
pub(super) fn refused_an_image(tag: &str, summary: &Value) {
    let first = rows(control(summary), "stays").first();
    let refused = first.map(|stay| rejection(stay.get("unpublished").unwrap()));
    assert!(refused.is_some_and(|rows| !rows.is_empty()), "{tag}: {summary:?}");
}

/// A run that went on after a rejection: `first` has the rows of that one, and
/// `stop` and `stays` are as in [`Then`].
pub(super) fn answered(root: &Path, summary: &Value, first: &[&str], stop: &str, stays: &[&str]) {
    let kept = causes(root, summary);
    assert_eq!(get_str(summary, "stop_reason"), Some(stop), "{kept:?}");
    assert_eq!(kept, stays);
    assert_eq!(first_rejection(summary), first, "{kept:?}");
    ended(root, summary);
}

/// As [`answered`], and in the first image the compiled texts of the readers `texts`
/// changed too. A run that publishes at a later judgment is not refused for them, so it
/// is not made again with their release, and the first rejection still has their rows.
pub(super) fn answered_beside_texts(
    (root, summary): (&Path, &Value),
    (first, texts): (&[&str], &[&str]),
    stop: &str,
    stays: &[&str],
) {
    let (changed, first_rows): (Vec<_>, Vec<_>) =
        first_rejection(summary).into_iter().partition(|row| row.contains(TEXTS));
    let readers: Vec<_> = changed.iter().map(|row| row.split_once(':').unwrap().0).collect();
    assert_eq!(
        (first_rows, readers),
        (first.iter().map(|&row| row.to_owned()).collect(), texts.to_vec())
    );
    let kept = causes(root, summary);
    assert_eq!(get_str(summary, "stop_reason"), Some(stop), "{kept:?}");
    assert_eq!(kept, stays);
    ended(root, summary);
}

/// WP-820 §4. What stays at the end of a run is the `base` set, each key of a hold
/// and what is tied to one, by name, and the census says so of each of them.
pub(super) fn kept_by_the_ledger(summary: &Value, base: &[&str]) {
    let name = |row| get_str(row, "name").unwrap();
    let all = |list| {
        let holds = rows(control(summary), "holds").iter();
        holds.flat_map(|hold| rows(hold, list)).map(name).collect::<BTreeSet<_>>()
    };
    let (keys, tied) = (all("keys"), all("tied"));
    let base: BTreeSet<_> = base.iter().copied().collect();
    let want: BTreeSet<_> = keys.iter().chain(&tied).chain(&base).copied().collect();
    let census = get_field(summary, "stayer_census").unwrap();
    let stayers = rows(census, "rows");
    assert_eq!(stayers.iter().map(name).collect::<BTreeSet<_>>(), want, "{census:?}");
    let mut classes = BTreeMap::<_, u64>::new();
    for row in stayers {
        let (cause, pin) = (get_str(row, "cause"), get_str(row, "rule") == Some("S6:pin"));
        let start = match name(row) {
            key if keys.contains(key) => "hold:",
            key if tied.contains(key) => "hold:tie:",
            _ => "",
        };
        assert!(cause.is_some_and(|cause| cause.starts_with(start)), "{row:?}");
        assert_eq!(row.get("follows").is_some(), start == "hold:tie:", "{row:?}");
        if pin {
            *classes.entry(cause.unwrap()).or_default() += 1;
        }
    }
    let counted = get_field(census, "pinned_by_class").unwrap().as_object().unwrap().iter();
    let counted: BTreeMap<_, _> =
        counted.map(|(class, n)| (class.as_str(), n.as_u64().unwrap())).collect();
    assert_eq!(counted, classes);
    let pins = get_u64(get_field(census, "by_rule").unwrap(), "S6:pin").unwrap_or(0);
    assert_eq!(classes.values().sum::<u64>(), pins, "{census:?}");
}

/// The process ends with 0, whatever is published: only `stop_reason` says it.
/// A run in which every mover stays has a complete plan, since staying is what
/// it says of each unit. Its image is the original, so nothing is written, and
/// the printed text names the reader that the stays are for.
fn ended(root: &Path, summary: &Value) {
    let read = |name| fs::read_to_string(root.join(name)).unwrap_or_default();
    assert_eq!(read("exit"), "0");
    if get_str(summary, "stop_reason") != Some("base_verified") {
        return;
    }
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{summary:?}");
    assert!(read("final.patch").is_empty() && rows(summary, "changed_files").is_empty());
    let census = get_field(summary, "stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(0), "{census:?}");
    let judgments = get_u64(control(summary), "judgments").unwrap();
    let why = rows(control(summary), "stays")[0].get("unpublished").unwrap();
    let main = rows(why, "readers").iter().map(|r| get_str(r, "main").unwrap()).min().unwrap();
    let text = read("stdout");
    let said = format!(
        "judged control: nothing to publish, {judgments} judgment(s)\nfirst rejected {main}: "
    );
    assert!(text.contains(&said) && !text.contains("published"), "{text}");
}

/// `run` takes a budget and a mark for its files, and `parts` gives the root
/// and the summary. With enough judgments the run ends as `then` says. The run
/// that is returned has only those of the first search, so it ends with that
/// search's answer: `budget_exhausted`, and the same rejection.
pub(super) fn first_answer<R>(
    standard: &str,
    then: &Then,
    parts: fn(&R) -> (&Path, &Value),
    run: impl Fn(u64, &str) -> R,
) -> R {
    let all = run(40, "stays");
    let (root, summary) = parts(&all);
    let first = first_rejection(summary);
    assert!(!first.is_empty());
    let first: Vec<_> = first.iter().map(String::as_str).collect();
    answered(root, summary, &first, then.stop, then.stays);
    same_value(standard, root, summary, then.value);
    bounded(summary, parts, run)
}

/// [`first_answer`] of a run whose first rejection has the rows `first`.
pub(super) fn first_answer_of<R>(
    standard: &str,
    first: &[&str],
    then: &Then,
    parts: fn(&R) -> (&Path, &Value),
    run: impl Fn(u64, &str) -> R,
) -> R {
    let bounded = first_answer(standard, then, parts, run);
    assert_eq!(rejection(control(parts(&bounded).1).get("unpublished").unwrap()), first);
    bounded
}

/// The run `all` again, with the budget that its first search had. A search that
/// wrote the paths of kept names (WP-896) had some of its judgments for them. A
/// smaller budget has fewer of those steps, so the run is the largest that ends
/// in the search.
pub(super) fn bounded<R>(
    all: &Value,
    parts: fn(&R) -> (&Path, &Value),
    run: impl Fn(u64, &str) -> R,
) -> R {
    let exhausted = |rounds| {
        let bounded = run(rounds, "first");
        let stop = get_str(parts(&bounded).1, "stop_reason") == Some("budget_exhausted");
        stop.then_some(bounded)
    };
    let bounded = (1..=first_search(all)).rev().find_map(exhausted).unwrap();
    let (_, last) = parts(&bounded);
    assert_eq!(get_str(last, "stop_reason"), Some("budget_exhausted"));
    let rejected = rejection(control(last).get("unpublished").unwrap());
    assert_eq!(rejected, first_rejection(all));
    bounded
}

/// For [`first_answer`].
pub(super) fn parts(run: &Run) -> (&Path, &Value) {
    (&run.root, &run.summary)
}

/// The program returns `value` from the sources and from the image, if one is
/// published: with Clang, GCC 14, and GCC 13 where it is installed.
pub(super) fn same_value(standard: &str, root: &Path, summary: &Value, value: i32) {
    values(standard, root, summary, [value; 2]);
}

/// Errors of GCC 13 and 14 for sources that Clang builds: a lambda as the
/// argument of an explicit instantiation, and a builtin that GCC lacks.
const REFUSED_BY_GCC: [&str; 2] = [
    "definition provided for explicit instantiation",
    "'__builtin_COLUMN' was not declared in this scope",
];

/// What a source returns with Clang and with GCC where the two differ: they
/// count the column of `std::source_location::current()` differently.
const BY_COMPILER: [(i32, i32); 1] = [(53, 82)];

/// The values from the sources and from the image. A source that GCC refuses
/// is no reason to fail as long as nothing is published.
pub(super) fn values(standard: &str, root: &Path, summary: &Value, values: [i32; 2]) {
    let src = root.join("src");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let published = get_str(summary, "stop_reason") == Some("refusal_free");
    assert_eq!(patch.is_empty(), !published, "{patch}");
    let mut dirs = vec![(src.clone(), values[0])];
    if published {
        let image = write_image(root, get_str(summary, "overlay").unwrap());
        for entry in fs::read_dir(&src).unwrap() {
            let file = entry.unwrap().path();
            let to = image.join(file.file_name().unwrap());
            if file.is_file() && !to.exists() {
                fs::copy(&file, to).unwrap();
            }
        }
        dirs.push((image, values[1]));
    }
    for (dir, value) in dirs {
        let files = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().path());
        let units: Vec<_> = files.filter(|p| p.extension().is_some_and(|e| e == "cpp")).collect();
        for mut compiler in [oracle::oracle().link()].into_iter().chain(gccs()) {
            compiler.args([&format!("-std={standard}"), "-w", "-I"]).arg(&src).args(&units);
            let out = compiler.arg("-o").arg(root.join("prog")).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            let gcc = compiler.get_program() != oracle::oracle().link().get_program();
            if !published && REFUSED_BY_GCC.iter().any(|error| said.contains(error)) {
                assert!(gcc && !out.status.success(), "{compiler:?}: {said}");
                continue;
            }
            assert!(
                out.status.success(),
                "{compiler:?}: {said}
{patch}"
            );
            let code = proc::program(root.join("prog")).status().unwrap().code();
            let by_gcc = BY_COMPILER.iter().find(|(clang, _)| gcc && !published && *clang == value);
            let value = by_gcc.map_or(value, |(_, by_gcc)| *by_gcc);
            assert_eq!(code, Some(value), "{compiler:?}: {patch}");
        }
    }
}

/// Each GCC that is there refuses the sources, with one of the errors above.
pub(super) fn refused_by_gcc(standard: &str, root: &Path) {
    let src = root.join("src");
    for mut compiler in gccs() {
        compiler.args([&format!("-std={standard}"), "-w", "-fsyntax-only", "-I"]).arg(&src);
        let out = compiler.arg(src.join("m.cpp")).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{compiler:?}");
        assert!(REFUSED_BY_GCC.iter().any(|error| said.contains(error)), "{compiler:?}: {said}");
    }
}

/// GCC 14, and GCC 13 where it is installed.
pub(super) fn gccs() -> impl Iterator<Item = Command> {
    let what = "the value of a run in which a unit stays";
    [gcc(what), gcc_13(what)].into_iter().flatten().map(|gcc| with_linker(&gcc))
}

/// What the search before the first stay spent. A run with this budget ends
/// with that search's answer, and no unit can stay.
pub(super) fn first_search(summary: &Value) -> u64 {
    get_u64(&rows(control(summary), "stays")[0], "judgments").unwrap()
}

fn run(tag: &str, standard: &str, main: &str, extra: &[(&str, &str)], policy: &str) -> Run {
    let tag = format!("wp636-{tag}-{standard}");
    migrate_at(standard, &tag, main, extra, policy, JUDGED, None)
}

/// The read-only header declares in the old namespace too, so the declaration
/// lists fewer units than the summary: only those of the run's own files.
fn one_is_kept(run: &Run) {
    let kept = run.declared.as_ref().unwrap().kept();
    assert_eq!(kept.len(), 1, "{:?}", run.summary);
    assert!(run.side("stayers").contains(&kept[0]) && !run.side("movers").contains(&kept[0]));
}

/// With the units `kept` staying, the image was still wrong: a reader refused
/// it for a `reason`. Then every other mover of its file stays, `file`.
fn is_refused(run: &Run, tag: &str, kept: &[&[&str]], reason: &str, file: &[&str]) {
    let all = stays(&run.summary);
    let Some(((units, "file", mains), first)) = all.split_last() else { panic!("{tag}: {all:?}") };
    assert_eq!(first.iter().map(|s| &s.0[..]).collect::<Vec<_>>(), kept, "{tag}");
    assert_eq!(BTreeSet::from_iter(units), BTreeSet::from_iter(file), "{tag}");
    assert_eq!(*mains, ["m.cpp"], "{tag}");
    let last = rows(control(&run.summary), "stays").last().unwrap();
    let [whole] = rows(last, "files") else { panic!("{tag}: {last:?}") };
    assert!(get_str(whole, "main").unwrap().ends_with("/m.cpp"), "{tag}: {whole:?}");
    let held = file.len();
    assert_eq!(get_u64(whole, "held"), Some(held as u64), "{tag}: {whole:?}");
    // The printed text says it too, also if the run has nothing left to write.
    let [main, why] = ["main", "why"].map(|key| get_str(whole, key).unwrap());
    assert!(why.starts_with(&format!("{reason}: ")), "{tag}: {why}");
    let line = format!("stays all of {main}: {held} mover(s) held back, {why}\n");
    let text = fs::read_to_string(run.root.join("stdout")).unwrap();
    assert!(text.contains(&line), "{tag}: {text}");
    let [reader] = rows(last.get("unpublished").unwrap(), "readers") else {
        panic!("{tag}: {last:?}")
    };
    let mut reasons = rows(reader, "rows").iter().map(|r| get_str(r, "reason").unwrap());
    assert!(reasons.any(|r| r == reason), "{tag}: {reader:?}");
    assert!(matches!(run.stop(), "base_verified" | "refusal_free"), "{tag}: {:?}", run.summary);
}

/// A read-only header whose macro names `B`, and a `B` of the destination.
fn header(more: &str, macro_text: &str, size: u32) -> String {
    format!(
        "#pragma once
namespace legacy {{ struct B {{ char c[4]; }}; {more} }}
namespace acme {{ struct B {{ char c[{size}]; }}; }}
#define SIZE() {macro_text}
"
    )
}

const B: (&str, &str) = ("b.cpp", "namespace legacy { int elsewhere() { return 0; } }\n");

/// Only `f` stays, since the macro would name the other `B` in it. That holds
/// also if both have one size: the finding is that another class is named.
#[test]
fn wp636_the_user_of_a_read_only_macro_stays() {
    let one = "namespace legacy { int f() { return SIZE(); } int unrelated() { return 7; } }";
    let apart = "namespace legacy { int f() { return SIZE(); } }
namespace legacy { int unrelated() { return 7; } }";
    for standard in STANDARDS {
        for (name, unit) in [("one", one), ("apart", apart)] {
            for size in [4, 5] {
                let dep = header("", "sizeof(B)", size);
                let main = format!(
                    "#include \"dep/dep.h\"\n{unit}\nint main() {{ \
                     return legacy::f() + legacy::unrelated(); }}\n"
                );
                let extra = [("dep/dep.h", &*dep), B];
                let tag = format!("macro-{name}-{size}");
                let run = run(&tag, standard, &main, &extra, "");
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert_eq!(run.code, 11, "{tag}");
                assert_eq!(stays(&run.summary), [(vec!["legacy::f()"], "finding", vec!["m.cpp"])]);
                assert_eq!(pinned(&run), ["legacy::f()"], "{tag}");
                assert_eq!(run.side("movers").len(), 2, "{tag}");
                assert!(run.patch.contains("legacy::f() + acme::unrelated()"), "{}", run.patch);
                one_is_kept(&run);
            }
        }
    }
}

/// The staying unit no longer sees its moved neighbours, and nothing can
/// respell what the macro writes. With `f` staying, its call takes another
/// function or none: that image is refused. In the first two what the name was
/// found to name stays next (WP-884), and in the last the whole file. The
/// program returns 5, and the wrong image of the first two returns 9.
#[test]
fn wp636_a_stay_that_changes_what_a_macro_names_is_refused() {
    let use_f = "namespace legacy { int f() { return SIZE(); } }
int main() { return legacy::f(); }
";
    for (name, dep, text, main, reason, file) in [
        (
            "overload",
            "inline int pick(long) { return 5; }",
            "(sizeof(B) + pick(0))",
            "#include \"dep/dep.h\"\nnamespace legacy { inline int pick(int) { return 1; } }\n",
            "finding",
            &["legacy::pick(int)"][..],
        ),
        (
            "outer",
            "",
            "(sizeof(B) + k())",
            "inline int k() { return 5; }\n#include \"dep/dep.h\"
namespace legacy { inline int k() { return 1; } }\n",
            "finding",
            &["legacy::k()"],
        ),
        (
            "adl",
            "template <class T> int d(T t, long) { return 5; }",
            "(sizeof(B) + d(S{0}, 0))",
            "#include \"dep/dep.h\"
namespace legacy { struct S { int v; }; inline int d(S, int) { return 1; } }\n",
            "diagnostic",
            &["legacy::S", "legacy::d(legacy::S, int)"],
        ),
    ] {
        let dep = header(dep, text, 5);
        let main = format!("{main}{use_f}");
        for standard in STANDARDS {
            let run = run(&format!("twin-{name}"), standard, &main, &[("dep/dep.h", &dep)], "");
            assert_eq!(run.code, 5, "{name}");
            if name == "adl" {
                is_refused(&run, name, &[&["legacy::f()"]], reason, file);
            } else {
                let held = [(&["legacy::f()"][..], reason), (file, "refuted_name")];
                let held = held.map(|(units, why)| (units.to_vec(), why, vec!["m.cpp"]));
                assert_eq!(stays(&run.summary), held, "{name}");
                assert_eq!(run.stop(), "base_verified", "{name}");
            }
            assert!(run.patch.is_empty(), "{name}: {}", run.patch);
        }
    }
}

/// What the staying unit writes itself is written for it: the moved overload,
/// the moved name that an outer one hides, and a call by argument.
#[test]
fn wp636_a_staying_unit_names_its_moved_neighbours() {
    for (name, dep, before, body, expected) in [
        (
            "overload",
            "inline int pick(long) { return 5; }",
            "namespace legacy { inline int pick(int) { return 1; } }",
            "pick(0)",
            "acme::pick(0)",
        ),
        (
            "outer",
            "",
            "inline int k() { return 9; }\nnamespace legacy { inline int k() { return 1; } }",
            "k()",
            "acme::k()",
        ),
        (
            "adl",
            "",
            "namespace legacy { struct S { int v; }; inline int h(S) { return 1; } }
template <class T> int h(T) { return 9; }",
            "h(S{0})",
            "acme::S{0}",
        ),
    ] {
        let dep = header(dep, "sizeof(B)", 5);
        let main = format!(
            "#include \"dep/dep.h\"\n{before}\nnamespace legacy {{ int f() {{ \
             return SIZE() + {body}; }} }}\nint main() {{ return legacy::f(); }}\n"
        );
        for standard in STANDARDS {
            let run = run(&format!("names-{name}"), standard, &main, &[("dep/dep.h", &dep)], "");
            assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
            assert_eq!(run.code, 5, "{name}");
            assert_eq!(pinned(&run), ["legacy::f()"], "{name}");
            assert!(run.patch.contains(expected), "{name}: {}", run.patch);
            one_is_kept(&run);
        }
    }
}

/// A class of the name is in the destination already, in a read-only file:
/// only the class stays. With `stay legacy::M` the ladder loop stops at an
/// internal error on this program.
#[test]
fn wp636_a_class_that_the_destination_has_already_stays() {
    let dep = "#pragma once\nnamespace acme { struct Q { int n = 0; }; }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { struct M; struct N; struct Q { int n = 5; }; }
int main() { return legacy::Q{}.n; }
";
    for standard in STANDARDS {
        for (policy, movers) in [("", 2), ("stay legacy::M", 1)] {
            let tag = format!("class-{movers}");
            let run = run(&tag, standard, main, &[("dep/dep.h", dep)], policy);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert_eq!(run.code, 5, "{tag}");
            assert_eq!(
                stays(&run.summary),
                [(vec!["legacy::Q"], "diagnostic", vec!["m.cpp"])],
                "{tag}"
            );
            assert_eq!(pinned(&run), ["legacy::Q"], "{tag}");
            assert_eq!(run.side("movers").len(), movers, "{tag}");
            run.sides_agree();
        }
    }
}

/// `--judge-rounds` bounds the judgments of the whole run, whatever stays.
#[test]
fn wp636_a_stay_takes_its_judgment_from_the_same_budget() {
    let dep = header("", "sizeof(B)", 5);
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return SIZE(); } }
namespace legacy { int unrelated() { return 7; } }
int main() { return legacy::f() + legacy::unrelated(); }
";
    let extra = [("dep/dep.h", &*dep)];
    let run = migrate_within(1, "wp636-budget", main, &extra, "", JUDGED, None);
    assert_eq!(run.stop(), "budget_exhausted", "{:?}", run.summary);
    assert!(run.patch.is_empty() && stays(&run.summary).is_empty(), "{:?}", run.summary);
    assert_eq!(get_u64(control(&run.summary), "judgments"), Some(1));
}

/// `run` published `m.cpp`, its only unit. GCC gives the program the value
/// that `migrate_at` has from Clang, before and after.
fn gcc_agrees(standard: &str, run: &Run) {
    let Some(gcc) = gcc("an image in which a unit stays") else { return };
    for main in [run.root.join("src/m.cpp"), published(&run.root)] {
        assert_eq!(code_at(standard, &run.root, with_linker(&gcc), &main), Some(run.code));
    }
}

/// The declaration of `hv(N)` would move without its definition. It stays,
/// and the template that takes its address still selects it.
#[test]
fn wp636_a_split_function_stays_whole() {
    let main = "#define OPEN namespace legacy
namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } \
template<class T> int look(T t) { int (*p)(T) = &hv; return p(t); } }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int main() { return legacy::look(legacy::N{3}) - 3; }
";
    for standard in STANDARDS {
        let run = run("split", standard, main, &[], "");
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(run.code, 6);
        let hv = (vec!["legacy::hv(legacy::N)"], "split", vec!["m.cpp"]);
        assert_eq!(stays(&run.summary), [hv], "{standard}");
        assert_eq!(pinned(&run), ["legacy::hv(legacy::N)"]);
        run.sides_agree();
        gcc_agrees(standard, &run);
    }
}

/// The policy keeps `FE`, whose type is local to `make`. `make` stays too.
#[test]
fn wp636_the_function_behind_a_staying_type_stays_too() {
    for (name, make, unit) in [
        ("lambda", "auto make = [] { enum E { a = 7 }; return a; };", "legacy::make"),
        ("function", "auto make() { enum E { a = 7 }; return a; }", "legacy::make()"),
    ] {
        let main = format!(
            "#define UE(x) using FE::x;
namespace legacy {{ inline {make} using FE = decltype(make()); }}
namespace legacy {{ UE(a) }}
namespace legacy {{ inline int g() {{ return static_cast<int>(a); }} }}
int main() {{ return legacy::g(); }}
namespace legacy {{ int unrelated() {{ return 0; }} }}
"
        );
        let policy = "stay legacy::FE\nstay legacy::a\nstay legacy::g\n";
        for standard in STANDARDS {
            let run = run(&format!("behind-{name}"), standard, &main, &[], policy);
            assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
            assert_eq!(run.code, 7, "{name}");
            assert_eq!(stays(&run.summary), [(vec![unit], "opening", vec![])], "{name}");
            assert_eq!(pinned(&run), [unit], "{name}");
            assert_eq!(run.side("movers").len(), 1, "{name}");
            gcc_agrees(standard, &run);
        }
    }
}

/// Every mover stays, and the run still publishes the one edit that is left:
/// an opening without a declaration. The summary counts no mover.
#[test]
fn wp636_an_empty_opening_is_written_though_every_mover_stays() {
    let main = "#define OPEN namespace legacy
#define BOTH(N) OPEN { } namespace N { void f() {} }
BOTH(legacy)
";
    let user = "namespace legacy { void f(); }\nint main() { legacy::f(); }\n";
    // With two passes `f` stays only after a judgment, which the file with the
    // declaration caused.
    for standard in STANDARDS {
        for (passes, stay) in [("1", ("opening", vec![])), ("2", ("split", vec!["b.cpp"]))] {
            let options = [JUDGED, &["--passes", passes]].concat();
            let tag = format!("wp636-empty-{passes}-{standard}");
            let run = migrate_at(standard, &tag, main, &[("b.cpp", user)], "", &options, None);
            assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
            assert_eq!(stays(&run.summary), [(vec!["legacy::f()"], stay.0, stay.1)]);
            assert!(run.side("movers").is_empty(), "{:?}", run.summary);
            let edits: Vec<_> = run.patch.lines().filter(|l| l.starts_with(['+', '-'])).collect();
            let edits = &edits[2..];
            assert_eq!(edits, ["-#define OPEN namespace legacy", "+#define OPEN namespace acme"]);
            let text = fs::read_to_string(run.root.join("stdout")).unwrap();
            assert!(text.contains(" 0 movers, 1 stayers"), "{text}");
        }
    }
}

/// STATED LIMIT, not wanted behaviour: a run on the image of the test above.
/// Nothing moves in it, and still it builds an image, one that drops a
/// namespace opening. The run refuses that image instead of saying that there
/// is nothing to do. It did so before any unit could stay after a judgment.
#[test]
fn wp636_limit_a_second_run_on_an_empty_opening_is_rejected() {
    let main = "#define OPEN namespace acme
#define BOTH(N) OPEN { } namespace N { void f() {} }
BOTH(legacy)
";
    let user = "namespace legacy { void f(); }\nint main() { legacy::f(); }\n";
    let run = run("empty-again", "c++23", main, &[("b.cpp", user)], "");
    assert_eq!(run.stop(), "rejected", "{:?}", run.summary);
    assert!(run.patch.is_empty(), "{}", run.patch);
    assert!(run.side("movers").is_empty() && stays(&run.summary).is_empty(), "{:?}", run.summary);
    assert_eq!(get_u64(control(&run.summary), "judgments"), Some(1));
}

const EXT: &str = "#pragma once
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
namespace acme { namespace ext { inline int z() { return 9; } } }
";
const PICK: &str = "namespace legacy { inline int pick(int) { return 5; } }";

/// The rejection names no moving unit, only a place in one. In the first two
/// programs that is a name, and the engine writes its path (WP-896). Before, and
/// in the others now, the unit stays, and what is beside it moves. The next program is the same one, with a macro
/// of the read-only header in that unit. It calls the overload that moves,
/// and with the unit staying it would call the other one: 5 instead of 9. So
/// that overload stays too (WP-884); in `opening`, where a macro body has the
/// call, all of the file stays. In the last two programs `g` moves with that
/// overload. The value stays 9 in all.
#[test]
fn wp636_the_unit_around_the_place_of_an_error_stays() {
    let enums = ["enum E { a = 4 };", "enum class E { a = 4 }; using enum E;"];
    let mut programs: Vec<_> = enums
        .iter()
        .zip(["plain", "using-enum"])
        .map(|(e, name)| {
            let text = format!(
                "namespace ext {{ {e} }}
namespace legacy {{ int u() {{ return static_cast<int>(ext::a) + MORE; }} }}
int main() {{ return legacy::u(); }}\n"
            );
            (name, text, "", 4, vec![], 3)
        })
        .collect();
    // The opening of `f` is written and that of its declaration is not, so `f`
    // stays before any judgment (WP-726). So do `FE` and `make` below.
    programs.push((
        "opening",
        "#define BODY(N) namespace legacy { } int N::f() { return 4 + MORE; }
namespace legacy { int f(); }
BODY(legacy)
int main() { return legacy::f(); }\n"
            .into(),
        "",
        4,
        vec![vec!["legacy::f()"]],
        2,
    ));
    let kept = "#define UE(x) using FE::x;
namespace legacy { inline MAKE using FE = decltype(make()); }
namespace legacy { UE(a) }
namespace legacy { inline int g() { return static_cast<int>(a) + MORE; } }
int main() { return legacy::g(); }\n";
    for (name, make, unit) in [
        ("kept-lambda", "auto make = [] { enum E { a = 4 }; return a; };", "legacy::make"),
        ("kept-function", "auto make() { enum E { a = 4 }; return a; }", "legacy::make()"),
    ] {
        // `FE` has the first error. With it stays the opening of `UE(a)`, and
        // `g` moves and names `::legacy::a` (since the front end of WP-630).
        let steps = vec![vec!["legacy::FE", unit]];
        programs.push((name, kept.replace("MAKE", make), "stay legacy::a\n", 4, steps, 3));
    }
    let beside = "namespace legacy { int unrelated() { return 0; } }\n";
    for (name, text, policy, value, steps, movers) in programs {
        let main = format!("#include \"dep/dep.h\"\n{PICK}\n{text}{beside}");
        for standard in STANDARDS {
            let extra = [("dep/dep.h", EXT)];
            let run_of = |more, tag: &str| {
                run(&format!("{tag}-{name}"), standard, &main.replace("MORE", more), &extra, policy)
            };
            let right = run_of("0", "around");
            assert_eq!(right.stop(), "refusal_free", "{name}: {:?}", right.summary);
            assert_eq!(right.code, value, "{name}");
            let mut kept = Vec::new();
            for (mut units, reason, mains) in stays(&right.summary) {
                units.sort_unstable();
                assert_eq!((reason, &mains[..]), ("opening", &[][..]), "{name}");
                kept.push(units);
            }
            assert_eq!(kept, steps, "{name}");
            if name.starts_with("kept-") {
                // GCC refuses these sources at C++17, where a using-declaration
                // cannot name an enumeration's scope.
                let g = "+namespace acme { inline int g() \
                         { return static_cast<int>(::legacy::a) + 0; } }";
                assert!(right.patch.lines().any(|l| l == g), "{name}: {}", right.patch);
                // The image of a run in which the policy keeps the same units
                // from the start.
                let by_policy = format!("{policy}stay legacy::FE\nstay legacy::make\n");
                let tag = format!("around-policy-{name}");
                let at_once = run(&tag, standard, &main.replace("MORE", "0"), &extra, &by_policy);
                assert!(stays(&at_once.summary).is_empty(), "{name}: {:?}", at_once.summary);
                let edits = |patch: &str| -> Vec<String> {
                    patch.lines().skip(2).map(str::to_owned).collect()
                };
                assert_eq!(edits(&right.patch), edits(&at_once.patch), "{name}");
            }
            assert_eq!(right.side("movers").len(), movers, "{name}");
            gcc_agrees(standard, &right);
            let wrong = run_of("PICK()", "around-twin");
            assert_eq!(wrong.code, value + 5, "{name}");
            if name.starts_with("kept-") || steps.is_empty() {
                assert_eq!(wrong.stop(), "refusal_free", "{name}: {:?}", wrong.summary);
                assert_eq!(stays(&wrong.summary), stays(&right.summary), "{name}");
                gcc_agrees(standard, &wrong);
                continue;
            }
            if name == "opening" {
                let file = ["legacy::pick(int)", "legacy::unrelated()"];
                is_refused(&wrong, name, &[&["legacy::f()"]], "finding", &file);
                continue;
            }
            // The call in the unit that stayed has a name, and what it names stays
            // for it (WP-884). What is beside them moves.
            assert_eq!(wrong.stop(), "refusal_free", "{name}: {:?}", wrong.summary);
            let mut steps = stays(&right.summary);
            steps.push((vec!["legacy::pick(int)"], "refuted_name", vec!["m.cpp"]));
            assert_eq!(stays(&wrong.summary), steps, "{name}");
            assert_eq!(wrong.side("movers").len(), 1, "{name}");
            gcc_agrees(standard, &wrong);
        }
    }
}

/// `f` is lost if its declaration moves alone, and `go` cannot call the `f`
/// that stays. Each gets a plan of its own. In the second program `go` calls
/// an overload that moves, by a macro, and would then call the other one.
#[test]
fn wp636_one_unit_stays_after_the_other() {
    let main = "#include \"dep/dep.h\"
#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }
BOTH(legacy)
namespace legacy { inline int pick(int) { return 5; } }
namespace legacy { int go() { return f() + MORE; } }
int g();
int main() { return legacy::go() - g(); }
";
    let b = "namespace legacy { namespace { int f() { return 1; } } }
int g() { return legacy::f(); }
";
    let [f, go] = ["legacy::(anonymous namespace)::f()", "legacy::go()"];
    for standard in STANDARDS {
        let extra = [("dep/dep.h", EXT), ("b.cpp", b)];
        let right = run("two", standard, &main.replace("MORE", "0"), &extra, "");
        assert_eq!(right.stop(), "refusal_free", "{:?}", right.summary);
        assert_eq!(right.code, 2);
        assert_eq!(
            stays(&right.summary),
            [(vec![f], "split", vec!["m.cpp"]), (vec![go], "diagnostic", vec!["m.cpp"])]
        );
        let judgments =
            rows(control(&right.summary), "stays").iter().map(|s| get_u64(s, "judgments"));
        assert_eq!(judgments.collect::<Vec<_>>(), [Some(1), Some(1)]);
        assert_eq!(get_u64(control(&right.summary), "judgments"), Some(1));
        let wrong = run("two-twin", standard, &main.replace("MORE", "PICK()"), &extra, "");
        assert_eq!((wrong.stop(), wrong.code), ("refusal_free", 7), "{:?}", wrong.summary);
        // The rest moves, `pick` as the third that stays.
        let kept = [
            (vec![f], "split", vec!["m.cpp"]),
            (vec![go], "diagnostic", vec!["m.cpp"]),
            (vec!["legacy::pick(int)"], "refuted_name", vec!["m.cpp"]),
        ];
        assert_eq!(stays(&wrong.summary), kept);
        same_value(standard, &wrong.root, &wrong.summary, 7);
    }
}

/// Until WP-791 the fold refused each plan in which a class stays that
/// befriends a global class: the run ended `rejected` and published nothing,
/// and the run without the engine ended `fold_error`. `F` stays, and all else
/// moves. The value is a private member of `F` that `::Gl` alone can read, so
/// the image builds only if the friend line still names `::Gl`.
#[test]
fn wp636_a_class_with_a_friend_of_the_global_namespace_stays() {
    let dep = "#pragma once
namespace legacy { struct B { static constexpr int k() { return 4; } }; }
namespace acme { struct Gl {}; }
#define DEPK() B::k()
";
    let main = "#include \"dep/dep.h\"
struct Gl { template <class T> static int read(const T &t) { return t.a; } };
namespace legacy { class F { friend Gl; int a = DEPK(); }; }
int main() { return Gl::read(legacy::F{}); }
";
    for standard in STANDARDS {
        let extra = [("dep/dep.h", dep), B];
        let run = run("global-friend", standard, main, &extra, "");
        assert_eq!(stays(&run.summary), [(vec!["legacy::F"], "diagnostic", vec!["m.cpp"])]);
        assert!(control(&run.summary).get("refused_stay").is_none(), "{:?}", run.summary);
        let tag = format!("wp636-global-friend-ordinary-{standard}");
        let ordinary = migrate_at(standard, &tag, main, &extra, "", &[], None);
        for run in [run, ordinary] {
            assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
            assert_eq!(run.code, 4);
            assert_eq!(run.side("movers").len(), 1, "{:?}", run.summary);
            one_is_kept(&run);
            assert!(run.patch.contains("+namespace acme { int elsewhere()"), "{}", run.patch);
            assert!(!run.patch.contains("m.cpp"), "{}", run.patch);
        }
    }
}

/// KNOWN LOST, not wanted behaviour (WP-683). A header has a using-directive
/// of the old namespace, and only what stays opens that namespace, after
/// that header. The plan writes both names there and has no second choice,
/// and the old one does not exist yet. An opening of the old namespace before
/// the directive would be right. In the second program the stay is a policy's.
/// Then all that the reader reads stays, `Bits` too, and nothing is written.
#[test]
fn wp636_known_loss_a_stay_behind_a_planned_directive_pair_holds_back_the_reader() {
    let headers = [
        ("h.h", "#pragma once\nnamespace legacy { struct Bits { int v = 3; }; }\n"),
        (
            "t.h",
            "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;
inline int each(Bits b) { return b.v; }\n}\n",
        ),
    ];
    let directive = headers[1].1.find("legacy;").unwrap() as u64;
    let judged = "#include \"t.h\"\n#include \"late.h\"\n#include \"dep/dep.h\"
int main() { return each(Bits{}) + legacy::Q{}.n; }\n";
    let policy = "#include \"t.h\"\n#include \"late.h\"\nusing namespace legacy;
int legacy::checks = 1;\nint main() { return each(Bits{}) + 3 + checks; }\n";
    let q = "#pragma once\nnamespace legacy { struct Q { int n = 4; }; }\n";
    let checks = "#pragma once\nnamespace legacy { extern int checks; }\n";
    let dep = "#pragma once\nnamespace acme { struct Q { int n = 0; }; }\n";
    let bits = "diagnostic: expected namespace name: all that m.cpp reads: legacy::Bits";
    let lost = "m.cpp: diagnostic: expected namespace name";
    let taken = "m.cpp: diagnostic: redefinition of 'Q'";
    for (name, main, late, dep, stay, first, kept) in [
        ("judged", judged, q, dep, "", taken, &["diagnostic: legacy::Q", bits][..]),
        ("policy", policy, checks, "#pragma once\n", "stay legacy::checks\n", lost, &[bits]),
    ] {
        let extra = [headers[0], headers[1], ("late.h", late), ("dep/dep.h", dep)];
        for standard in STANDARDS {
            let run = run(&format!("pair-{name}"), standard, main, &extra, stay);
            answered(&run.root, &run.summary, &[first], "base_verified", kept);
            assert_eq!(run.code, 7, "{name}");
            let why = rows(control(&run.summary), "stays").last().unwrap().get("unpublished");
            assert_eq!(rejection(why.unwrap()), [lost], "{name}");
            // With `Bits` staying no name is written, so the choice is read from
            // a run that ends before it stays: one judgment, and the policy keeps
            // what stayed before.
            let flags = [&*format!("-std={standard}")];
            let tag = format!("wp636-pair-{name}-spent-{standard}");
            let stay = if stay.is_empty() { "stay legacy::Q\n" } else { stay };
            let run = migrate_limited("1", &flags, &tag, main, &extra, stay, JUDGED);
            assert_eq!(run.stop(), "budget_exhausted", "{name}");
            let why = control(&run.summary).get("unpublished").unwrap();
            assert_eq!(rejection(why), [lost], "{name}");
            let sites = rows(report(&run.summary), "sites").iter();
            let at = |s: &&Value| {
                get_str(s, "path").unwrap().ends_with("/t.h") && get_u64(s, "lo") == Some(directive)
            };
            let [site] = sites.filter(at).collect::<Vec<_>>()[..] else { panic!("{name}") };
            assert_eq!(rows(site, "classes"), [Value::Str("proposed".into())], "{name}");
            assert_eq!(get_u64(site, "candidates"), Some(1), "{name}");
        }
    }
}

/// STATED LIMIT, not wanted behaviour (WP-693). An opening moves although no
/// unit is in it, so nothing can stay for it: that of a `using enum`, and that
/// of a `static_assert` in a header. Both name what a read-only macro writes.
#[test]
fn wp636_limit_an_opening_without_a_unit_moves_and_is_rejected() {
    let dep = "#pragma once
namespace legacy { struct B { static constexpr int k() { return 4; } }; }
#define DEPK() B::k()\n";
    let using_enum = "#include \"dep/dep.h\"
namespace legacy { template <int N> struct Q { enum class E { ea = 4 }; }; }\n// apart\n// apart
namespace legacy { using enum Q<DEPK()>::E; }\n// apart\n// apart
namespace legacy { int unrelated() { return 0; } }\nint main() { return 0; }\n";
    let own = "#pragma once\n#include \"dep/dep.h\"
namespace legacy { static_assert([] { return DEPK(); }() == 4); }\n";
    let assertion = "#include \"own.h\"\nnamespace legacy { int unrelated() { return 0; } }
int main() { return legacy::unrelated(); }\n";
    let other =
        |include| format!("{include}namespace legacy {{ int elsewhere() {{ return 0; }} }}\n");
    let why = "diagnostic: use of undeclared identifier 'B'";
    let [alone, beside] = ["", "#include \"own.h\"\n"].map(other);
    let programs = [
        (
            "using-enum",
            using_enum,
            vec![("dep/dep.h", dep), ("b.cpp", &*alone)],
            format!("{why}: all of m.cpp: legacy::Q; legacy::unrelated()"),
        ),
        (
            "assert",
            assertion,
            vec![("dep/dep.h", dep), ("own.h", own), ("b.cpp", &*beside)],
            format!(
                "{why}: all of b.cpp; {why}: all of m.cpp: \
legacy::elsewhere(); legacy::unrelated()"
            ),
        ),
    ];
    for standard in STANDARDS {
        for (name, main, extra, stayed) in &programs {
            let run = run(&format!("opening-{name}"), standard, main, extra, "");
            assert_eq!(run.stop(), "rejected", "{name}: {:?}", run.summary);
            assert_eq!(causes(&run.root, &run.summary), [&**stayed], "{name}");
            let last = rejection(control(&run.summary).get("unpublished").unwrap());
            let undeclared =
                last.iter().any(|row| row.contains(": use of undeclared identifier 'B'"));
            assert!(undeclared, "{name}: {last:?}");
            same_value(standard, &run.root, &run.summary, 0);
        }
    }
}
