//! WP-1091 (`spec/landed/migrate/WP-1091.md`). A run writes the list of causes after each
//! judgment, so that one that is stopped leaves that of its last judgment. Nothing that is
//! judged or published depends on it.
use super::conflict_list::{id, items, readers, strings, what};
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp623_unedited::NAME_TEXT;
use super::wp636_stays::{control, same_value};
use super::*;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type Files<'a> = &'a [(&'a str, &'a str)];

/// `acme::` is ambiguous at the call, so the first judgment refuses the reader, and the
/// second accepts its next spelling.
const AMBIGUOUS: &str = "namespace legacy { int k() { return 7; } }
namespace other { namespace acme { int k(); } }
using namespace other;
int g() { return legacy::k(); }
";
/// Nothing speaks against it.
const FINE: &str = "namespace legacy { int k() { return 7; } }
int g() { return legacy::k(); }
";
/// The destination has a better function, so no spelling of the call is accepted.
const PICK: (&str, &str) =
    ("dep/there.h", "#pragma once\nnamespace acme { inline int pick(char) { return 1; } }\n");
const TAKEN: (&str, &str) = (
    "b.cpp",
    "#include \"dep/there.h\"
namespace legacy { inline int pick(unsigned char) { return 2; } }
int b() { char c = 0; return legacy::pick(c); }
",
);
/// The digest differs in the text of a moved name alone, which a line of the steps file accepts.
const NAMED: (&str, &str) = (
    "c.cpp",
    "inline void print(const char *) {}
template <class T> void named() { print(__PRETTY_FUNCTION__); }
namespace legacy { struct U { int n; }; }
int c() { named<legacy::U>(); return 0; }
",
);
const LISTS: [&str; 2] = ["conflicts.json", "conflicts.txt"];
const STEPS: [&str; 2] = ["steps.proposed", "steps.next"];

/// `first`, and a `main` that returns 0 if `g()` and `others` add up to `value`.
fn main_of(first: &str, others: &str, value: i32) -> String {
    format!("{first}int b(); int c();\nint main() {{ return g(){others} - {value}; }}\n")
}

struct Ran {
    root: PathBuf,
    code: i32,
    said: String,
    summary: Value,
}

/// A run in `root`, with a rounds directory if `rounds`. The program returns 0 before it, and
/// after it if it publishes.
fn run(root: &Path, main: &str, files: Files<'_>, steps: &str, rounds: Option<&str>) -> Ran {
    let dir = root.join("rounds");
    let mut options = ONE_PASS.to_vec();
    if rounds.is_some() {
        options.extend(["--rounds-dir", dir.to_str().unwrap()]);
    }
    let limit = rounds.unwrap_or("3");
    let (code, said, summary) =
        run_to_end(root, limit, main, steps, files, (&options, "c++23"), |_| {});
    same_value("c++23", root, &summary, 0);
    Ran { root: root.to_owned(), code, said, summary }
}

impl Ran {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// The run publishes nothing, after so many judgments.
    #[track_caller]
    fn conflicts(&self, judgments: u64) {
        assert_eq!((self.code, self.stop()), (1, "conflicts"), "{}", self.said);
        assert_eq!(get_u64(control(&self.summary), "judgments"), Some(judgments), "{}", self.said);
        assert!(!self.root.join("final.patch").exists(), "{}", self.said);
    }

    fn list(&self, name: &str) -> Value {
        list(&self.root, name)
    }
}

fn text(root: &Path, name: &str) -> String {
    fs::read_to_string(root.join("rounds").join(name)).unwrap()
}

fn list(root: &Path, name: &str) -> Value {
    json::parse(text(root, name).as_bytes()).unwrap()
}

/// The names of the lists of single judgments.
fn of_judgments(root: &Path) -> Vec<String> {
    let names = fs::read_dir(root.join("rounds")).unwrap();
    let names = names.map(|file| file.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter(|name| name.contains("conflicts.judgment-")).collect();
    names.sort_unstable();
    names
}

/// The files of the first `n` judgments.
fn first(n: u64) -> Vec<String> {
    (1..=n)
        .flat_map(|k| ["json", "txt"].map(|end| format!("conflicts.judgment-{k}.{end}")))
        .collect()
}

/// `doc` without its fields `names`.
fn without(doc: &Value, names: &[&str]) -> Value {
    let Value::Object(fields) = doc else { panic!("{doc:?}") };
    let left = fields.iter().filter(|(name, _)| !names.contains(&&**name));
    Value::Object(left.cloned().collect())
}

/// The main files of the first readers of each item.
fn mains(list: &Value) -> Vec<Vec<&str>> {
    let of = |item| strings(readers(item), "first").into_iter();
    items(list)
        .iter()
        .map(|item| of(item).map(|main| main.rsplit('/').next().unwrap()).collect())
        .collect()
}

/// (1), (2), (5): a run with one refused reader of two has the list of each judgment. The search
/// ends on the image of the second, whose list is the final one but for what only the end says.
#[test]
fn wp1091_a_judgment_leaves_its_list() {
    let root = test_root("wp1091-one");
    let ran = run(&root, &main_of(FINE, " + b()", 9), &[PICK, TAKEN], "", Some("3"));
    ran.conflicts(2);
    assert_eq!(of_judgments(&root), first(2), "{}", ran.said);
    let judged = ran.list("conflicts.judgment-1.json");
    assert_eq!(get_u64(&judged, "of_judgment"), Some(1), "{judged:?}");
    assert_eq!(get_str(&judged, "search"), Some("went_on"), "{judged:?}");
    let [item] = items(&judged) else { panic!("{judged:?}") };
    assert_eq!(what(item), ["collision/binding", "denotes_other", "conflict", "refused"]);
    assert_eq!(mains(&judged), [["b.cpp"]]);
    let words = text(&root, "conflicts.judgment-1.txt");
    assert!(words.contains("the list of judgment 1, after which the search went on\n"), "{words}");

    let last = ran.list("conflicts.json");
    for name in ["of_judgment", "trial", "search"] {
        assert_eq!(last.get(name), None, "{last:?}");
    }
    assert!(!text(&root, "conflicts.txt").contains("of judgment"), "{last:?}");
    assert_eq!(id(item), id(&items(&last)[0]));
    let judged = ran.list("conflicts.judgment-2.json");
    let but_tried = |list: &Value| -> Vec<_> {
        items(list).iter().map(|item| without(item, &["tried"])).collect()
    };
    assert_eq!(but_tried(&judged), but_tried(&last));
    // The header counts the same readers, by the same judge.
    let header = |list| without(list, &["items", "of_judgment", "trial", "search", "why_stopped"]);
    assert_eq!(header(&judged), header(&last));
    assert_eq!(text(&root, STEPS[0]), "rename legacy::pick pick_legacy function\n");
    assert!(root.join("rounds").join(STEPS[1]).exists());
}

/// Two judgments have two lists. The first names the reader that the second accepts.
#[test]
fn wp1091_each_judgment_has_its_own_list() {
    let root = test_root("wp1091-two");
    let ran = run(&root, &main_of(AMBIGUOUS, " + b()", 9), &[PICK, TAKEN], "", Some("3"));
    ran.conflicts(2);
    assert_eq!(of_judgments(&root), first(2), "{}", ran.said);
    let [one, two] = [1, 2].map(|k| ran.list(&format!("conflicts.judgment-{k}.json")));
    assert_eq!([&one, &two].map(|list| get_u64(list, "of_judgment")), [Some(1), Some(2)]);
    let named = |list: &Value| mains(list).concat().join(" ");
    assert!(named(&one).contains("m.cpp") && named(&one).contains("b.cpp"), "{one:?}");
    assert_eq!(named(&two), "b.cpp", "{two:?}");
    let accepted = |list| get_u64(get_field(list, "readers").unwrap(), "accepted");
    assert_eq!([&one, &two].map(accepted), [Some(0), Some(1)]);
}

/// (3): the second judgment accepts all. The tree is published, and no list is left.
#[test]
fn wp1091_a_published_run_leaves_no_list() {
    let root = test_root("wp1091-published");
    let ran = run(&root, &main_of(AMBIGUOUS, "", 7), &[], "", Some("3"));
    assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{}", ran.said);
    assert_eq!(get_u64(control(&ran.summary), "judgments"), Some(2), "{}", ran.said);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+int g() { return ::acme::k(); }"), "{patch}");
    // It had one: the log says where it was.
    let log = text(&root, "run.log");
    assert!(log.contains("conflicts.judgment-1.json"), "{log}");
    assert_eq!(of_judgments(&root), [""; 0], "{}", ran.said);
    assert!(!root.join("rounds/conflicts.json").exists());
}

/// (4): without a rounds directory nothing is written, and the output is the same.
#[test]
fn wp1091_without_a_rounds_directory_nothing_is_written() {
    let main = main_of(AMBIGUOUS, " + b()", 9);
    let root = test_root("wp1091-no-directory");
    let ran = run(&root, &main, &[PICK, TAKEN], "", None);
    ran.conflicts(2);
    let mut left: Vec<_> = fs::read_dir(&*root)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort_unstable();
    // `prog` is the program that the test built.
    assert_eq!(left, ["exit", "policy", "prog", "src", "stdout", "store", "summary.json"]);
    assert!(!ran.said.contains("conflicts.judgment"), "{}", ran.said);
}

/// (6): a line accepts the text of `c.cpp`. It counts in each judgment as at the end
/// (`spec/landed/migrate/WP-1146.md` §1): no list has the item, and each has the other items as
/// they are without the line.
#[test]
fn wp1091_the_list_of_a_judgment_applies_the_line() {
    let main = main_of(AMBIGUOUS, " + b() + c()", 9);
    let files = [PICK, TAKEN, NAMED];
    let root = test_root("wp1091-waived");
    let mut lists = Vec::new();
    for steps in ["", NAME_TEXT] {
        let ran = run(&root, &main, &files, steps, Some("3"));
        ran.conflicts(2);
        let judged = [1, 2].map(|k| ran.list(&format!("conflicts.judgment-{k}.json")));
        lists.push((judged, ran.list("conflicts.json")));
        fs::remove_dir_all(root.join("store")).unwrap();
    }
    let [(plain, end), (judged, waived)] = &lists[..] else { unreachable!() };
    let accepted = |list| get_u64(get_field(list, "readers").unwrap(), "accepted").unwrap();
    for (plain, judged) in plain.iter().chain([end]).zip(judged.iter().chain([waived])) {
        let (of_text, left): (Vec<_>, Vec<_>) =
            items(plain).iter().partition(|item| what(item)[1] == "name_text");
        assert_eq!(of_text.len(), 1, "{plain:?}");
        assert_eq!(items(judged).iter().collect::<Vec<_>>(), left, "{judged:?}");
        assert!(!mains(judged).concat().contains(&"c.cpp"), "{judged:?}");
        assert_eq!(accepted(judged), accepted(plain) + 1, "{judged:?}");
    }

    // Alone, the line publishes, once the search has ended.
    let root = test_root("wp1091-waived-alone");
    let ran = run(&root, &main_of(AMBIGUOUS, " + c()", 7), &[NAMED], NAME_TEXT, Some("3"));
    assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{}", ran.said);
    assert_eq!(get_u64(control(&ran.summary), "judgments"), Some(2), "{}", ran.said);
    let by_line = get_field(&ran.summary, "waived_name_text").unwrap();
    assert_eq!(rows(by_line, "items").len(), 1, "{by_line:?}");
    assert_eq!(of_judgments(&root), [""; 0], "{}", ran.said);
}

/// (7): a run removes the lists of the one before it, also of judgments that it does not reach,
/// and no other file.
#[test]
fn wp1091_a_run_removes_the_lists_of_the_one_before() {
    let root = test_root("wp1091-again");
    run(&root, &main_of(AMBIGUOUS, " + b()", 9), &[PICK, TAKEN], "", Some("3")).conflicts(2);
    assert_eq!(of_judgments(&root), first(2));
    let others = ["conflicts.judgment-x.json", "conflicts.judgment-1.json.old"];
    for name in others.iter().chain(&["conflicts.judgment-41.json"]) {
        fs::write(root.join("rounds").join(name), "{}\n").unwrap();
    }
    // It may judge once.
    run(&root, &main_of(FINE, " + b()", 9), &[PICK, TAKEN], "", Some("1")).conflicts(1);
    let mut left = first(1);
    left.extend(others.map(str::to_owned));
    left.sort_unstable();
    assert_eq!(of_judgments(&root), left);
    assert_eq!(get_u64(&list(&root, LISTS[0]), "version"), Some(1));

    // A run that ends before its first judgment has none.
    let rounds = root.join("rounds");
    let options = [ONE_PASS, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let parse = (&options[..], "c++23");
    let (code, said) =
        wp438_judge::run_text(&root, "3", FINE, "no such line\n", &[], parse, |_| {});
    assert!(code > 1, "{said}");
    left.retain(|name| others.contains(&&**name));
    assert_eq!(of_judgments(&root), left);
}

/// (8), STOP TEST: a run is stopped in its second judgment. The list of the first is there and
/// whole, and there is no final list.
#[test]
fn wp1091_a_stopped_run_leaves_the_list_of_its_last_judgment() {
    // Each reader of the header is judged again, one after the other.
    const READERS: usize = 150;
    let root = test_root("wp1091-stopped");
    stopped(&root, AMBIGUOUS, READERS, &["--judge-rounds", "3"], 1);

    assert_eq!(of_judgments(&root), first(1));
    let judged = list(&root, "conflicts.judgment-1.json");
    assert_eq!(get_u64(&judged, "of_judgment"), Some(1), "{judged:?}");
    let counts = get_field(&judged, "readers").unwrap();
    assert_eq!(get_u64(counts, "total"), Some(READERS as u64), "{judged:?}");
    assert!(!items(&judged).is_empty(), "{judged:?}");
    for name in LISTS.iter().chain(&STEPS) {
        assert!(!root.join("rounds").join(name).exists(), "{name}");
    }
    assert!(!root.join("final.patch").exists());
}

/// The command of a run over the `units` of `root/src`, with a rounds directory.
fn slip(root: &Path, units: &[&str], options: &[&str]) -> Command {
    let src = root.join("src");
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), units, "c++23");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(ONE_PASS));
    args.extend(os(options));
    args.extend(os(&["--quiet"]));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--rounds-dir", root.join("rounds")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let mut slip: Command = proc::program(slip_bin());
    slip.args(&args).env("SLIP_HARNESS", "1").stdout(Stdio::null()).stderr(Stdio::null());
    slip
}

/// `SIGTERM` to a run over `readers` units that include `header`, once the list of judgment
/// `number` is there.
fn stopped(root: &Path, header: &str, readers: usize, options: &[&str], number: u64) {
    use std::os::unix::process::ExitStatusExt as _;

    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let inline = header.replace("int k() {", "inline int k() {");
    let inline = inline.replace("int g() {", "inline int g() {");
    fs::write(src.join("h.h"), format!("#pragma once\n{inline}")).unwrap();
    let units: Vec<_> = (0..readers).map(|n| format!("u{n}.cpp")).collect();
    for (n, unit) in units.iter().enumerate() {
        let body = format!("#include \"h.h\"\nint of_{n}() {{ return g() + {n}; }}\n");
        fs::write(src.join(unit), body).unwrap();
    }
    let names: Vec<_> = units.iter().map(|unit| &**unit).collect();
    let mut slip = slip(root, &names, options).spawn().unwrap();
    // It has its name when it is whole.
    let there = root.join(format!("rounds/conflicts.judgment-{number}.json"));
    let since = Instant::now();
    let mut ended = None;
    while !there.exists() && ended.is_none() && since.elapsed() < Duration::from_mins(5) {
        std::thread::sleep(Duration::from_millis(2));
        ended = slip.try_wait().unwrap();
    }
    let pid = slip.id().to_string();
    let killed =
        ended.is_none() && proc::tool("kill").args(["-TERM", &pid]).status().unwrap().success();
    let status = slip.wait().unwrap();
    assert!(killed, "the run ended before it was stopped: {ended:?}");
    assert_eq!(status.signal(), Some(15), "{status:?}");
}

/// WP-1099 (1): the search tries a step in the second judgment, and throws it away. So the
/// highest list is not that of the image that the search keeps. It names a reader that the end
/// accepts, and has no item of the final list. Those are the items of the first. A batch of
/// several steps that more readers gain by is kept (WP-1110 §1): then the highest list is that
/// of the end.
#[test]
fn wp1099_the_highest_list_can_be_of_a_trial_that_is_thrown_away() {
    use super::reread_definitions::{STAY, repairs, run_files};

    let root = test_root("wp1099-trial");
    let ended = run_files(&root, &repairs(0), STAY, 1, &["--judge-rounds", "2"]);
    assert_eq!(ended.code, Some(1));
    let out = root.join("out");
    assert_eq!(of_judgments(&out), first(2));
    let [one, two] = [1, 2].map(|k| list(&out, &format!("conflicts.judgment-{k}.json")));
    let last = list(&out, LISTS[0]);
    let trial = |list: &Value| list.get("trial").and_then(Value::as_bool);
    assert_eq!([&one, &two].map(trial), [Some(false), Some(true)]);
    let ids = |list: &Value| items(list).iter().map(|i| id(i).to_owned()).collect::<Vec<_>>();
    assert_eq!(ids(&one), ids(&last));
    assert!(ids(&two).iter().all(|id| !ids(&last).contains(id)), "{two:?}");
    assert_eq!(mains(&two), [["c.cpp"]; 3], "{two:?}");
    assert!(!mains(&last).concat().contains(&"c.cpp"), "{last:?}");

    let root = test_root("wp1110-kept");
    let ended = run_files(&root, &repairs(4), STAY, 1, &["--judge-rounds", "2"]);
    assert_eq!(ended.code, Some(1));
    let out = root.join("out");
    assert_eq!(of_judgments(&out), first(2));
    let (two, last) = (list(&out, "conflicts.judgment-2.json"), list(&out, LISTS[0]));
    assert_eq!(ids(&two), ids(&last));
    assert_eq!(mains(&last), [["c.cpp"]; 3], "{last:?}");
}

/// WP-1099 (2): the given steps file has the name of a list of a judgment. The start of the run
/// does not remove it, no judgment writes over it, and neither does a publication remove it.
/// That judgment has no list, and the log says so. The others have theirs.
#[test]
fn wp1099_a_given_steps_file_is_not_written_over() {
    const ALL_MOVE: &str = "# my steps\n";
    const ONE_STAYS: &str = "# my steps\nstay legacy::pick\n";
    for (name, steps, left) in [
        // The run publishes.
        ("conflicts.judgment-1.json", ONE_STAYS, None),
        ("conflicts.judgment-1.json", ALL_MOVE, Some(2)),
        ("conflicts.judgment-2.txt", ALL_MOVE, Some(1)),
        // No judgment has the number.
        ("conflicts.judgment-41.json", ALL_MOVE, None),
    ] {
        let publishes = steps == ONE_STAYS;
        let root = test_root("wp1099-given");
        let (src, rounds) = (root.join("src"), root.join("rounds"));
        fs::create_dir_all(src.join("dep")).unwrap();
        fs::create_dir(&rounds).unwrap();
        for (name, text) in [("m.cpp", &*main_of(AMBIGUOUS, " + b()", 9)), PICK, TAKEN] {
            fs::write(src.join(name), text).unwrap();
        }
        let given = rounds.join(name);
        fs::write(&given, steps).unwrap();
        let options = ["--judge-rounds", "3", "--policy", given.to_str().unwrap()];
        let status = slip(&root, &["m.cpp", "b.cpp"], &options).status().unwrap();
        assert_eq!(status.code(), Some(i32::from(!publishes)), "{name}");
        assert_eq!(root.join("final.patch").exists(), publishes, "{name}");

        let now = fs::read_to_string(&given).ok();
        assert_eq!(now.as_deref(), Some(steps), "{name}");
        let mut files = match left {
            Some(number) => {
                let other = format!("conflicts.judgment-{number}.");
                first(2).into_iter().filter(|name| name.starts_with(&other)).collect()
            }
            None if publishes => Vec::new(),
            None => first(2),
        };
        files.push(name.to_owned());
        files.sort_unstable();
        assert_eq!(of_judgments(&root), files, "{name}");
        let log = text(&root, "run.log");
        let said = format!(": not written, {} is the given steps file", given.display());
        let lines = log.lines().filter(|line| line.ends_with(&said)).count();
        assert_eq!(lines, usize::from(!name.contains("41")), "{name}: {log}");
    }
}

/// WP-1099 (4): a plan that looks past a collision judges, and writes no list of a judgment.
/// The run has its `conflicts.json` by then.
#[test]
fn wp1099_a_plan_that_looks_past_writes_no_list() {
    let b = "namespace acme { struct S { int z; }; }
namespace legacy { struct S { int a; }; }
int b() { legacy::S s{2}; return s.a; }
";
    let main = format!("{FINE}int b();\nint main() {{ return g() + b() - 9; }}\n");
    let root = test_root("wp1099-look-past");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("b.cpp"), b).unwrap();
    fs::write(src.join("m.cpp"), main).unwrap();
    let options = ["--judge-rounds", "3", "--look-past", "2"];
    let status = slip(&root, &["m.cpp", "b.cpp"], &options).status().unwrap();
    assert_eq!(status.code(), Some(1));
    let log = text(&root, "run.log");
    assert!(log.contains("[judgment 2]"), "{log}");
    assert_eq!(of_judgments(&root), first(1), "{log}");
}

/// WP-1099 (5): one reader is refused by the records and accepted for its texts, and nothing is
/// against the others. The image is refused for more than its readers: the moved `hook` would
/// become the one that a read-only header declares. The list of the judgment counts the reader
/// as one that the digest accepts over the records, as the final list does.
#[test]
fn wp1099_a_reader_accepted_for_its_texts_is_counted_in_an_image_that_is_refused() {
    let hook = "#pragma once\nnamespace acme { int hook(int); }\n";
    let main = "namespace legacy { int hook(int x) { return x; } }
int c();
int main() { return legacy::hook(0) + c(); }
";
    // Verify has findings of `Info`, which gets another key when the operator moves in.
    let spelled = "#define STR(x) (sizeof(x) ? #x : \"\")
inline void report(const char *) {}
namespace acme {
struct OS { static constexpr int bits = 3; };
template <class T> struct limit { static constexpr int value = 8; };
}
namespace legacy { enum Kind { A, B }; bool operator<(Kind, acme::OS); struct U { int n; }; }
namespace acme {
template <class T> struct Info { static_assert(T::bits < limit<T>::value, \"x\"); };
}
namespace legacy {
bool operator<(Kind, acme::OS) { return true; }
int says() { report(STR(legacy::U)); return 0; }
}
int c() {
  return sizeof(acme::Info<acme::OS>) - 1 + !(legacy::A < acme::OS()) + legacy::says();
}
";
    let b = "#include \"dep/there.h\"\n";
    let root = test_root("wp1099-in-core");
    let files = [(PICK.0, hook), ("b.cpp", b), ("c.cpp", spelled)];
    run(&root, main, &files, "", Some("3")).conflicts(1);
    assert_eq!(of_judgments(&root), first(1));
    for name in ["conflicts.judgment-1.json", LISTS[0]] {
        let list = list(&root, name);
        let counts = ["decided_by_digest_over_records", "not_decided"];
        assert_eq!(counts.map(|of| get_u64(&list, of)), [Some(1), Some(0)], "{name}: {list:?}");
        let merged = items(&list).iter().filter(|item| what(item)[1] == "ownership_merge");
        assert_eq!(merged.count(), 1, "{name}: {list:?}");
    }
}

/// WP-1099 (6): each pass of `--passes` has a search of its own. The first one here has four
/// judgments. The run is stopped in the second pass, after one more: the lists of the first
/// pass are there, and the numbers went on.
#[test]
fn wp1099_the_numbers_go_on_through_the_passes() {
    // What no reader accepts stays, and the next pass tries it again.
    let header = format!(
        "{AMBIGUOUS}namespace acme {{ inline int pick(char) {{ return 1; }} }}
namespace legacy {{ inline int pick(unsigned char) {{ return 2; }} }}
inline int b() {{ char c = 0; return legacy::pick(c); }}
"
    );
    let root = test_root("wp1099-passes");
    let options = ["--judge-rounds", "5", "--back-out", "--passes", "2"];
    stopped(&root, &header, 30, &options, 5);
    let log = text(&root, "run.log");
    assert_eq!(of_judgments(&root), first(5), "{log}");
    assert_eq!(get_u64(&list(&root, "conflicts.judgment-5.json"), "of_judgment"), Some(5));
}
