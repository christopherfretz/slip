//! WP-1119 (`spec/landed/migrate/WP-1119.md`): a reader whose parse of the unchanged source has
//! other digests than the map's is judged again in a fresh process, and only an attempt with
//! the map's digests gives a verdict.
use super::conflict_list::{items, what};
use super::one_pass::ONE_PASS;
use super::unplanned_reader::{apply, value_of};
use super::without_a_verdict::{AMBIGUOUS, B, C, CALL, MAIN, Ran, failing};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::process::Command;

/// `slip_cli::verify_job::map_digests::FIRST_ENV`.
const FIRST: &str = "SLIP_HARNESS_FAIL_R2_FIRST";
const ONE_WORKER: &[&str] = &["--worker-jobs", "16"];
/// The call of this reader has another target in the image: `acme::two(char)`.
const REFUSED: &str = "namespace acme { int two(char){return 5;} }\n\
    namespace legacy { int two(int){return 2;} }\n\
    int c(){return legacy::two('x');}\n";

thread_local! {
    static TIMES: Cell<Option<u64>> = const { Cell::new(None) };
}

/// How many attempts at the named unit fail in the runs of this thread.
pub(super) fn given(command: &mut Command) {
    command.env_remove(FIRST);
    if let Some(times) = TIMES.get() {
        command.env(FIRST, times.to_string());
    }
}

type Files<'a> = &'a [(&'a str, &'a str)];

/// A run in which R2 fails for the first `times` attempts at the unit.
fn run(tag: &str, files: Files<'_>, fails: Option<(&'static str, u64)>, more: &[&str]) -> Ran {
    let main = [AMBIGUOUS, CALL, MAIN].concat();
    run_of(tag, (&main, "c++17"), files, fails, more)
}

/// The same with the text of `m.cpp` and a standard.
fn run_of(
    tag: &str,
    (main, standard): (&str, &str),
    files: Files<'_>,
    fails: Option<(&'static str, u64)>,
    more: &[&str],
) -> Ran {
    let root = test_root(&format!("wp1119-{tag}"));
    for (file, _) in files {
        fs::create_dir_all(root.join("src").join(file).parent().unwrap()).unwrap();
    }
    let [rounds, declared] = ["rounds", "declared"].map(|f| root.join(f).display().to_string());
    let places = ["--rounds-dir", &rounds, "--declared", &declared];
    let options = [ONE_PASS, &places, more].concat();
    TIMES.set(fails.map(|(_, times)| times));
    let (code, said, summary) = failing(fails.map(|(unit, _)| unit), || {
        run_to_end(&root, "3", main, "", files, (&options, standard), |_| {})
    });
    TIMES.set(None);
    Ran { root, code, said, summary }
}

const PLAIN: Files<'_> = &[("b.cpp", B), ("c.cpp", C)];

fn judgments(ran: &Ran) -> u64 {
    get_u64(ran.control(), "judgments").unwrap()
}

/// `readers`, `attempts` and `without_a_verdict_after`, which the two reports have alike.
fn counted(ran: &Ran) -> Option<[u64; 3]> {
    let of = |v: &Value| {
        let again = get_field(v, "judged_again")?;
        let names = ["readers", "attempts", "without_a_verdict_after"];
        Some(names.map(|name| get_u64(again, name).unwrap()))
    };
    assert_eq!(of(&ran.summary), of(ran.control()));
    of(&ran.summary)
}

/// The lines of the log that have `text`.
fn logged(ran: &Ran, text: &str) -> Vec<String> {
    let log = fs::read_to_string(ran.root.join("rounds/run.log")).unwrap();
    log.lines().filter(|line| line.contains(text)).map(str::to_owned).collect()
}

/// The ends of the lines that say who is judged again.
fn again(ran: &Ran) -> Vec<String> {
    let src = format!("{}/", ran.root.join("src").display());
    let end = |line: String| line.split_once("reader judged again: ").unwrap().1.replace(&src, "");
    logged(ran, "reader judged again: ").into_iter().map(end).collect()
}

fn patch(ran: &Ran) -> Vec<u8> {
    fs::read(ran.root.join("final.patch")).unwrap()
}

/// The files of evidence, by name, each with the root of the run taken out.
fn evidence(ran: &Ran) -> BTreeMap<String, String> {
    let root = ran.root.display().to_string();
    let files = fs::read_dir(ran.root.join("rounds")).unwrap().map(|entry| entry.unwrap());
    let named = files.map(|file| (file.file_name().into_string().unwrap(), file.path()));
    let ours = named.filter(|(name, _)| name.starts_with("source-digest."));
    ours.map(|(name, path)| (name, fs::read_to_string(path).unwrap().replace(&root, ""))).collect()
}

/// Without the switch, nobody is judged again and nothing says so.
#[test]
fn wp1119_a_reader_that_fails_once_or_twice_is_accepted_after_it() {
    let whole = run("whole", PLAIN, None, &[]);
    whole.published("c++17");
    assert_eq!((counted(&whole), again(&whole).len(), evidence(&whole).len()), (None, 0, 0));
    let judged = judgments(&whole);
    for times in [1, 2] {
        let ran = run(&format!("fails-{times}"), PLAIN, Some(("c.cpp", times)), &[]);
        // `published` applies the patch.
        let same = [&whole, &ran].map(patch);
        assert_eq!(same[0], same[1]);
        ran.published("c++17");
        assert_eq!(judgments(&ran), judged);
        assert_eq!(counted(&ran), Some([1, times * judged, 0]));
        let line = |k| {
            format!("c.cpp, its pre-image digests were not the map's (declared c.cpp; attempt {k})")
        };
        let lines: Vec<_> = (0..judged).flat_map(|_| (1..=times).map(line)).collect();
        assert_eq!(again(&ran), lines);
        assert_eq!(evidence(&ran).len() as u64, times * judged);
    }
}

/// There is no fourth attempt. The item and its words are those of WP-1072.
#[test]
fn wp1119_a_reader_that_fails_three_times_has_no_verdict() {
    for (tag, times) in [("three", 3), ("always", 1000)] {
        let ran = run(tag, PLAIN, Some(("c.cpp", times)), &[]);
        ran.waits_for_c();
        let judged = judgments(&ran);
        assert_eq!(counted(&ran), Some([1, 2 * judged, 1]));
        assert_eq!(again(&ran).len() as u64, 2 * judged);
        assert_eq!(evidence(&ran).len() as u64, 3 * judged);
        let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
        let head = text.split("\n\n").next().unwrap();
        let line = format!(
            "judged again, as the source had other digests than the map's: 1 reader(s), \
             {} more attempt(s), 1 without a verdict after them",
            2 * judged
        );
        assert!(head.lines().any(|l| l == line), "{text}");
    }
}

/// The second attempt refuses what the first had no verdict for, as without the failure.
#[test]
fn wp1119_a_refusal_stays_one() {
    let files = [("b.cpp", B), ("c.cpp", REFUSED)];
    let lists = [None, Some(("c.cpp", 1))].map(|fails| {
        let ran = run(if fails.is_some() { "no-then-no" } else { "no" }, &files, fails, &[]);
        assert_eq!(ran.code, 1, "{}", ran.said);
        for file in ["final.patch", "vfs.json", "declared"] {
            assert!(!ran.root.join(file).exists(), "{file}: {}", ran.said);
        }
        let judged = judgments(&ran);
        assert_eq!(counted(&ran), fails.map(|_| [1, judged, 0]), "{}", ran.said);
        let list = ran.list();
        assert_eq!(get_u64(get_field(&list, "readers").unwrap(), "refused"), Some(1), "{list:?}");
        assert_eq!(get_u64(get_field(&list, "readers").unwrap(), "no_verdict"), Some(0));
        let items = items(&list).iter();
        let said =
            items.map(|i| (what(i).map(str::to_owned), get_str(i, "message").unwrap().to_owned()));
        (judged, said.collect::<Vec<_>>())
    });
    assert_eq!(lists[0], lists[1]);
    assert!(!lists[0].1.is_empty());
}

#[test]
fn wp1119_two_readers_of_one_judgment_are_judged_again() {
    let files = [("one/b.cpp", B), ("two/b.cpp", C)];
    let ran = run("two", &files, Some(("b.cpp", 1)), ONE_WORKER);
    let stop = get_str(&ran.summary, "stop_reason");
    assert_eq!((ran.code, stop), (0, Some("refusal_free")), "{}", ran.said);
    let judged = judgments(&ran);
    assert_eq!(counted(&ran), Some([2, 2 * judged, 0]));
    let lines = again(&ran);
    for unit in ["one/b.cpp, ", "two/b.cpp, "] {
        let of = lines.iter().filter(|line| line.starts_with(unit)).count() as u64;
        assert_eq!(of, judged, "{lines:?}");
    }
}

/// With `--worker-jobs 16` and one job at a time, one process judges every reader, and the
/// reader that is judged again gets another.
#[test]
fn wp1119_the_next_attempt_has_a_process_of_its_own() {
    let ran = run("process", PLAIN, Some(("b.cpp", 2)), ONE_WORKER);
    ran.published("c++17");
    let lines = logged(&ran, "b.cpp is judged in the new process ");
    assert_eq!(lines.len() as u64, 2 * judgments(&ran), "{lines:?}");
    let pid = |text: &str| text.trim().parse::<u32>().unwrap();
    for two in lines.chunks(2) {
        let [first, second] = two else { panic!("{lines:?}") };
        let of = |line: &str| {
            let (now, before) = line.split_once(", after the process ").unwrap();
            [pid(before), pid(now.rsplit(' ').next().unwrap())]
        };
        let ([a, b], [same, c]) = (of(first), of(second));
        assert_eq!(b, same);
        assert!(a != b && b != c && a != c, "{lines:?}");
    }
}

/// Each failed attempt leaves a file, and two that differ from the map in the same way leave
/// the same: here the switch is the only difference.
#[test]
fn wp1119_each_failed_attempt_leaves_what_it_had() {
    let ran = run("evidence", PLAIN, Some(("c.cpp", 2)), &[]);
    let files = evidence(&ran);
    assert_eq!(files.len() as u64, 2 * judgments(&ran), "{files:?}");
    let of = |k: u64| {
        let end = format!(".{k}.txt");
        let found: Vec<_> = files.iter().filter(|(name, _)| name.ends_with(&end)).collect();
        // `source-digest.<reader>.<attempt>.txt`: the other judgments have a number more.
        let first = found.into_iter().find(|(name, _)| name.split('.').count() == 4);
        first.unwrap_or_else(|| panic!("{:?}", files.keys())).1
    };
    assert_eq!(of(1), of(2));
    let lines: Vec<_> = of(1).lines().collect();
    assert_eq!(lines[..2], ["the parse is of this job", "reader /src/c.cpp"]);
    assert!(lines[2].ends_with("(first: declared /src/c.cpp; 1 differ)"), "{lines:?}");
    let group = "group declared /src/c.cpp: a second walk of this parse gives the same";
    assert!(lines.contains(&group), "{lines:?}");
    for (kind, name) in [("unit", " legacy::two()"), ("unit", " c()")] {
        let found = lines.iter().any(|line| line.starts_with(kind) && line.ends_with(name));
        assert!(found, "{name}: {lines:?}");
    }
    let count = |kind: &str| lines.iter().filter(|line| line.starts_with(kind)).count();
    assert!(count("bytes ") == count("unit ") && count("unit ") >= 2, "{lines:?}");
    assert!(lines.iter().all(|line| !line.contains("a second time")), "{lines:?}");
}

/// The program of `docs/requests/KO2-type-in-the-value-of-a-const-array.md`, without its use of `a`.
const KO2: &str = "struct S { int m[3]; };\n\
    template <class T> int f(T, S *s) { const int &n = s->m[1]; return n; }\n\
    constexpr int a[3] = {1, 2, 3};\n";

/// A constant pointer to the array of [`KO2`]. Its value has the type of the array that was
/// evaluated first (`spec/landed/migrate/WP-1130.md` §2), so a parse without the option gives it
/// another digest. The value of the array itself has one digest in both.
const POINTER: &str = "constexpr const void *p = &a;\nconst void *q() { return p; }\n";

/// `spec/landed/migrate/WP-1135.md` §1. The judge's parse evaluates `n` and so meets `int[3]`
/// before `a`. The front end names that type in the value of a pointer to `a`, so the map has
/// the judge's digests only if its parse evaluates `n` too. It did so in the value of `a` until
/// WP-1130: the last reader alone shows the option.
#[test]
fn wp1135_a_reader_whose_const_array_the_judge_evaluates_second_has_a_verdict() {
    let reader = [KO2, C].concat();
    // The same reader without the template has no reference to evaluate.
    let plain = reader.replace(KO2.lines().nth(1).unwrap(), "");
    let pointer = [KO2, POINTER, C].concat();
    for (tag, reader) in [("ko2", reader), ("ko2-plain", plain), ("ko2-pointer", pointer)] {
        let ran = run(tag, &[("b.cpp", B), ("c.cpp", &reader)], None, &[]);
        ran.published("c++17");
        assert_eq!((counted(&ran), again(&ran).len(), evidence(&ran).len()), (None, 0, 0));
    }
}

/// The whole program of the request with `more` after the array, in the namespace that moves.
fn moving(more: &str) -> String {
    let uses = "int g(int i) { return a[i]; }\n}\nint c(){return legacy::g(1);}\n";
    ["namespace legacy {\n", KO2, more, uses].concat()
}

/// Of the two programs, the one with the pointer shows the option.
#[test]
fn wp1135_the_same_declarations_move() {
    for (tag, more) in [("ko2-moves", ""), ("ko2-pointer-moves", POINTER)] {
        let ran = run(tag, &[("b.cpp", B), ("c.cpp", &moving(more))], None, &[]);
        ran.published("c++17");
        assert_eq!(counted(&ran), None);
    }
}

/// A macro's body names a specialization whose argument is the address of a `const` array. With
/// equal sums the written names of the expansions are compared between the image's parse and one
/// more parse of the source (`BodyChecks::equal_sums`). The image's has the option and so meets
/// `int[3]` before the array of `t`. Without it in the other, `h` has another key there.
#[test]
fn wp1135_a_macro_body_that_names_such_a_specialization_is_published() {
    let reader = "namespace legacy {\n\
        struct S { int m[3]; };\n\
        template <class U> int f(U, S *s) { const int &n = s->m[1]; return n; }\n\
        template <auto P> struct X {};\n\
        struct T { const int m[3]; };\n\
        extern const T t;\n\
        const T t = {{4,5,6}};\n\
        inline int h(X<static_cast<const void *>(&t.m)>) { return 7; }\n\
        }\n\
        #define CALL(x) (legacy::h({}) + (x))\n\
        int g() { return CALL(1); }\n\
        int c(){return g();}\n";
    let main = "int b(); int c();\nint main(){return b()*10+c();}\n";
    let units = ["m.cpp", "b.cpp", "c.cpp"];
    let files = [("b.cpp", B), ("c.cpp", reader)];
    let ran = run_of("macro-body", (main, "c++20"), &files, None, &[]);
    let stop = get_str(&ran.summary, "stop_reason");
    assert_eq!((ran.code, stop), (0, Some("refusal_free")), "{}", ran.said);
    assert_eq!(counted(&ran), None);
    assert_eq!(value_of(&ran.root, "src", &units, "c++20"), 18);
    apply(&ran.root);
    let text = fs::read_to_string(ran.root.join("src/c.cpp")).unwrap();
    assert!(text.contains("acme::h({}) + (x)"), "{text}");
    assert_eq!(value_of(&ran.root, "src", &units, "c++20"), 18);
}

/// `slip units --store <store> <args>` on the plan of `ran`, of `c.cpp`.
fn units(ran: &Ran, args: &[&str]) -> (Option<i32>, String, String) {
    let mut slip = proc::program(env!("CARGO_BIN_EXE_slip"));
    slip.args(["units", "--plan", get_str(&ran.summary, "plan").unwrap(), "--store"]);
    slip.arg(ran.root.join("store")).args(["--only", "c.cpp", "--fields"]).args(args);
    let out = slip.output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// The run of a program with the array of KO2 and [`POINTER`], in the namespace that moves, and
/// the key of the value of the pointer.
fn replayed(tag: &str) -> (Ran, String) {
    let ran = run(tag, &[("b.cpp", B), ("c.cpp", &moving(POINTER))], None, &[]);
    assert_eq!(ran.code, 0, "{}", ran.said);
    let (code, listed, err) = units(&ran, &[]);
    assert_eq!(code, Some(0), "{err}");
    let value = listed.lines().find(|line| line.ends_with("\tlegacy::p::<value>"));
    let key = value.unwrap_or_else(|| panic!("{listed}")).split('\t').nth(1).unwrap().to_owned();
    (ran, key)
}

/// Both sides were parsed again and have the digests of their shards, and the unit is equal.
fn is_equal(ran: &Ran, key: &str, round: u64) {
    let (code, said, err) = units(ran, &["--diff", key, "--round", &round.to_string()]);
    assert_eq!(code, Some(0), "round {round}: {err}");
    assert_eq!(said.lines().nth(1), Some("equal"), "{said}");
    for side in ["pre\tunit\t", "post\tunit\t"] {
        assert_eq!(said.lines().filter(|line| line.starts_with(side)).count(), 1, "{said}");
    }
}

/// `slip verify` of the image that `ran` published, as the round `round`.
fn verified_by_hand(ran: &Ran, round: u64) {
    let [plan, overlay] = ["plan", "overlay"].map(|name| get_str(&ran.summary, name).unwrap());
    let round = round.to_string();
    for args in [
        &["parse", "-j", "1", "--plan", plan][..],
        &["verify", "-j", "1", "--plan", plan, "--overlay", overlay, "--round", &round],
    ] {
        let mut args = os(args);
        args.extend(["--store".into(), ran.root.join("store").into()]);
        if args[0] == "verify" {
            args.extend(["--declared".into(), ran.root.join("declared").into()]);
        }
        let (code, out, err) = run_slip_env(&args, None);
        assert_eq!(code, 0, "{out}\n{err}");
    }
}

/// `spec/landed/migrate/WP-1135.md` §1: `slip units --fields --diff` parses both sides of a
/// judgment again, and each parse has the option of the shard that it is compared with. A
/// `slip verify` has it on neither side, and nor have the parses that are compared with it.
#[test]
fn wp1140_the_replay_of_a_judgment_has_the_option_of_its_shards() {
    let (ran, key) = replayed("ko2-replayed");
    let passes = rows(&ran.summary, "judge_passes");
    assert!(!passes.is_empty());
    for pass in passes {
        is_equal(&ran, &key, get_u64(pass, "verify_round").unwrap());
    }
    verified_by_hand(&ran, 5);
    is_equal(&ran, &key, 5);
}

/// The limit of `spec/landed/migrate/WP-1135.md` §2. A shard does not say with which options it
/// was made. Its round does, unless `slip verify` is given one that only a run has: then the
/// image is parsed again with the option, and the command ends with an error and no answer.
#[test]
fn gap_wp1140_a_verify_by_hand_in_a_round_of_a_run_is_not_replayed() {
    let (ran, key) = replayed("ko2-by-hand");
    let round = (1 << 63) + 1000;
    verified_by_hand(&ran, round);
    let (code, said, err) = units(&ran, &["--diff", &key, "--round", &round.to_string()]);
    assert_eq!((code, &*said), (Some(3), ""), "{err}");
    assert!(err.contains("post-image TU digest differs: stored "), "{err}");
}

/// A reader whose edit changes which array is evaluated first. With `X` in `acme` the call
/// finds the template there too, whose default argument has the value `value`. If that
/// evaluates an `S`, the image meets `int[3]` before `a`, and the source `const int[3]`.
fn exchange(value: &str, more: &str) -> String {
    format!(
        "struct S {{ int m[3]; }};\n\
         namespace acme {{ template <class T, int N = {value}> int pick(T, long) {{ return N; }} }}\n\
         namespace legacy {{ struct X {{}}; inline int pick(X, int) {{ return 1; }} }}\n\
         int u() {{ return pick(legacy::X{{}}, 0); }}\n\
         constexpr int a[3] = {{1, 2, 3}};\n\
         int c() {{ return u() * a[1]; }}\n{more}"
    )
}

const NO_ARRAY: &str = "sizeof(T)";
const AN_ARRAY: &str = "S{{sizeof(T) == 1, 2, 3}}.m[1]";

/// `spec/landed/migrate/WP-1130.md` §1. Nothing of `a` changed, and its value has no type that
/// says what was evaluated before it. Before, the reader was refused for it.
#[test]
fn wp1130_an_edit_that_exchanges_two_evaluations_has_a_verdict() {
    for (tag, value) in [("no-exchange", NO_ARRAY), ("exchange", AN_ARRAY)] {
        let ran = run(tag, &[("b.cpp", B), ("c.cpp", &exchange(value, ""))], None, &[]);
        ran.published("c++17");
        assert_eq!(counted(&ran), None);
    }
}

/// The same where Slip's own records judge and not the front end's outcome digest: the
/// digest of the value of `a` is of `spec/digest-kinds.md` §1.7, `array_value`.
#[test]
fn wp1130_the_records_accept_an_edit_that_exchanges_two_evaluations() {
    for (tag, value) in [("no-exchange", NO_ARRAY), ("exchange", AN_ARRAY)] {
        let root = test_root(&format!("wp1130-records-{tag}"));
        let main = [AMBIGUOUS, CALL, MAIN].concat();
        let files: Files<'_> = &[("b.cpp", B), ("c.cpp", &exchange(value, ""))];
        let options: &[&str] = &["--judged-control", "--records-only"];
        let (code, said, summary) =
            run_to_end(&root, "3", &main, "", files, (options, "c++17"), |_| {});
        Ran { root, code, said, summary }.published("c++17");
    }
}

/// The limit of `spec/landed/migrate/WP-1130.md` §2. The value of `p` has the type of the array
/// it designates, as the front end recorded it, and that is still the type evaluated first. So
/// the reader is refused although nothing of `p` changed. The cure is the front end's.
#[test]
fn gap_wp1130_a_pointer_that_designates_an_array_is_by_order() {
    let run =
        |tag, value| run(tag, &[("b.cpp", B), ("c.cpp", &exchange(value, POINTER))], None, &[]);
    run("designated-no-exchange", NO_ARRAY).published("c++17");

    let ran = run("designated", AN_ARRAY);
    assert_eq!(ran.code, 1, "{}", ran.said);
    assert!(!ran.root.join("final.patch").exists(), "{}", ran.said);
    // It has a verdict: both sides of the source are parsed alike.
    assert_eq!(counted(&ran), None);
    let list = ran.list();
    let counts = get_field(&list, "readers").unwrap();
    let counts = ["refused", "no_verdict"].map(|name| get_u64(counts, name));
    assert_eq!(counts, [Some(1), Some(0)], "{list:?}");
    let [item] = items(&list) else { panic!("{list:?}") };
    let said = get_str(item, "message").unwrap();
    assert!(said.ends_with("1 live row(s) are not equal, first variable `p` different"), "{said}");
}
