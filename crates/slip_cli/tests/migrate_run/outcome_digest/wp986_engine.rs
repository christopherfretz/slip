//! WP-986, `spec/landed/migrate/WP-986.md` §3: the front end's merge check does not
//! compare what an inline namespace or a using-directive of the destination shows. The
//! programs of `wp506_recheck` and `directive-reader` of `kept_callee` in the engine,
//! without a digest. The engine publishes nothing, or an image that Clang and g++ 13
//! compile and that returns what the source returns. The last two tests are of a use in
//! the run's own units that the move would make ambiguous.
use super::super::conflict_list::at;
use super::super::kept_callee::{apply, directive_reader_files};
use super::super::unplanned_reader::value_of;
use super::super::wp438_judge::run_to_end;
use super::super::wp463_ladders::report;
use super::super::wp506_recheck::{INLINE, files};
use super::*;

const ENGINE: [&str; 5] =
    ["--closed-world", "--placement-assumptions", "--judged-control", "--outcome-digest", "off"];
const LADDERS: [&str; 5] =
    ["--closed-world", "--placement-assumptions", "--site-ladders", "--outcome-digest", "off"];
const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
const ALL: [&str; 4] = ["c++17", "c++20", "c++23", "gnu++23"];
/// `legacy::call` stays, and its call of `f` finds nothing once `legacy::f` has moved.
const STAYS: &str = "stay legacy::call\n";
const LOST_F: [&str; 3] =
    ["spelling", "sema_undeclared_var_use", "use of undeclared identifier 'f'"];
/// Not in the database. `bad` returns 3.
const DRIVER: &str = "int bad();\nint main() { return bad(); }\n";

type Files = Vec<(&'static str, String)>;

struct Run {
    root: case_scratch::Scratch,
    code: i32,
    summary: Value,
    patch: String,
    at: String,
}

fn run(tag: &str, files: &Files, policy: &str, options: &[&str], standard: &str) -> Run {
    let at = format!("wp986-{tag}-{}", standard.replace('+', "p"));
    let root = test_root(&at);
    let rounds = root.join("rounds");
    let options = [options, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (main, more): (Vec<_>, Vec<_>) = files.iter().partition(|(path, _)| *path == "m.cpp");
    let more: Vec<_> = more.iter().map(|(path, text)| (*path, text.as_str())).collect();
    let parse = (&options[..], standard);
    let (code, _, summary) = run_to_end(&root, "20", &main[0].1, policy, &more, parse, |_| {});
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Run { root, code, summary, patch, at }
}

impl Run {
    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// Nothing is published. Class, kind and message of each cause, and the list.
    fn causes(&self) -> (Vec<[String; 3]>, Value) {
        assert_eq!((self.code, self.stop(), &*self.patch), (1, "conflicts", ""), "{}", self.at);
        let list =
            json::parse(&fs::read(self.root.join("rounds/conflicts.json")).unwrap()).unwrap();
        let causes = rows(&list, "items").iter();
        let causes = causes
            .map(|item| ["class", "kind", "message"].map(|key| get_str(item, key).unwrap().into()));
        (causes.collect(), list)
    }

    /// The patch opens `acme` for the texts of `moved`, and for the two `pick` after the
    /// first of them. The program returns `value` before and after.
    fn publishes(&self, moved: &[&str], driver: &str, value: i32) {
        assert_eq!((self.code, self.stop()), (0, "refusal_free"), "{}", self.at);
        let opened: Vec<_> = self.patch.lines().filter(|l| l.starts_with("+namespace")).collect();
        let mut expected: Vec<_> =
            moved.iter().map(|text| format!("+namespace acme {{ {text} }}")).collect();
        expected.insert(1.min(expected.len()), "+namespace acme {".to_owned());
        assert_eq!(opened, expected, "{}\n{}", self.at, self.patch);
        fs::write(self.root.join("src/driver.cpp"), driver).unwrap();
        let units = ["m.cpp", "good.cpp", "driver.cpp"];
        assert_eq!(value_of(&self.root, "src", &units, &self.standard()), value, "{}", self.at);
        apply(&self.root);
        assert_eq!(value_of(&self.root, "src", &units, &self.standard()), value, "{}", self.at);
    }

    fn standard(&self) -> String {
        self.at.rsplit('-').next().unwrap().replace('p', "+")
    }
}

/// The engine rejects the first image, for the `f` that `legacy::call` does not find any
/// more, and publishes nothing. With `--back-out` it takes back what that needs. `moves`
/// has the name that the inline namespace has too, and moves.
fn engine(tag: &str, moves: &str, tied: bool) {
    let files = files(INLINE, moves, tied);
    for standard in STANDARDS {
        let (causes, _) = run(tag, &files, STAYS, &ENGINE, standard).causes();
        assert_eq!(causes, [LOST_F], "{tag} {standard}");
        let options = [&ENGINE[..], &["--back-out"]].concat();
        let ended = run(&format!("{tag}-back-out"), &files, STAYS, &options, standard);
        ended.publishes(&[moves], DRIVER, 3);
    }
}

#[test]
fn wp986_the_engine_moves_a_function_beside_a_class_of_an_inline_namespace() {
    engine("engine-collision", "int A() { return 1; }", false);
}

#[test]
fn wp986_the_engine_moves_a_template_beside_a_class_of_an_inline_namespace() {
    engine("engine-template", "template<class T> struct A {};", false);
}

#[test]
fn wp986_the_engine_moves_both_beside_the_classes_of_an_inline_namespace() {
    engine("engine-reset", "template<class T> struct A {}; int B() { return 1; }", false);
}

#[test]
fn wp986_the_engine_moves_the_function_where_a_specialization_stays() {
    engine("engine-withdraw", "int B() { return 1; }", true);
}

/// The overload that only `c.cpp` reads would answer the call. One item has that, of the
/// kind `denotes_other`: the front end accepts the move, so the reader has the binding of
/// the name. The old check refused it, and the list had the rows `Changed` and
/// `DerivedChanged` in its place.
#[test]
fn wp986_the_engine_lists_one_proof_for_a_call_that_finds_another_function() {
    let files = directive_reader_files();
    for standard in ALL {
        let ended = run("engine-directive", &files, "", &ENGINE, standard);
        let (causes, list) = ended.causes();
        let expected = [
            ["collision/declaration", "sema_redefinition", "redefinition of 'Opt'"],
            [
                "proof",
                "denotes_other",
                "the name of an entity without a name is bound to \
                 <different definition-time candidate set>",
            ],
            ["spelling", "sema_no_member", "no member named 'x' in 'acme::Opt'"],
        ];
        assert_eq!(causes, expected, "{standard}");
        let mut of = rows(&rows(&list, "items")[1], "entities").iter();
        let go = of.find(|e| get_str(e, "name") == Some("legacy::go")).expect("the caller");
        assert_eq!(get_str(go, "role"), Some("enclosing"), "{standard}");
        assert_eq!(value_of(&ended.root, "src", &["m.cpp", "c.cpp"], standard), 8, "{standard}");
    }
}

/// `reader` names the class of the inline namespace. It would be ambiguous beside the
/// template that moves.
const MOVES: &str = "template<class T> struct A {};";
const AMBIGUOUS: &str = "reference to 'A' is ambiguous";
const OWN_DRIVER: &str = "int bad();\nint reader();\nint main() { return bad() + reader(); }\n";

fn own_use() -> Files {
    let mut files = files(INLINE, MOVES, false);
    files[2].1.push_str("int reader() { acme::A a; return int(sizeof a); }\n");
    files
}

/// Line and column of the use in `good.cpp`.
fn place_of_use(files: &Files) -> (u64, u64) {
    let (line, text) =
        files[2].1.lines().enumerate().find(|(_, line)| line.contains("reader()")).unwrap();
    (line as u64 + 1, text.find("A a;").unwrap() as u64 + 1)
}

/// The engine refuses the image at the use. With `--back-out` the template stays.
#[test]
fn wp986_the_engine_refuses_a_move_that_makes_a_use_ambiguous() {
    let files = own_use();
    let (line, column) = place_of_use(&files);
    for standard in STANDARDS {
        let (causes, list) = run("engine-own", &files, STAYS, &ENGINE, standard).causes();
        let ambiguous = ["spelling", "sema_ambiguous_reference", AMBIGUOUS];
        assert_eq!(causes, [ambiguous, LOST_F], "{standard}");
        assert_eq!(at(&rows(&list, "items")[0]), ("good.cpp", line, column), "{standard}");
        let options = [&ENGINE[..], &["--back-out"]].concat();
        let ended = run("engine-own-back-out", &files, STAYS, &options, standard);
        ended.publishes(&[], OWN_DRIVER, 4);
    }
}

/// The ladders are refused at the use too. They then keep the template, and publish the
/// rest: `reader` finds the class that it found.
#[test]
fn wp986_the_ladders_keep_a_template_that_makes_a_use_ambiguous() {
    let files = own_use();
    // The first image, of which the front end reports the place, moves all of the file.
    let image = files[2].1.replace("legacy", "acme");
    let place = image.rfind("A a;").unwrap() as u64;
    for standard in STANDARDS {
        let ended = run("ladders-own", &files, STAYS, &LADDERS, standard);
        let census = ended.summary.get("stayer_census").unwrap();
        let template =
            rows(census, "rows").iter().find(|r| get_str(r, "name") == Some("legacy::A"));
        let template = template.unwrap_or_else(|| panic!("{standard}: {census:?}"));
        let ladders = report(&ended.summary);
        let pin = rows(ladders, "pins").iter().find(|p| p.get("key") == template.get("key"));
        assert_eq!(get_str(pin.unwrap(), "reason"), Some("diagnostic"), "{standard}");
        let refusals = rows(ladders, "blame").iter().flat_map(|round| rows(round, "refutations"));
        let mut refusals = refusals.filter(|r| r.get("target") == template.get("key"));
        let evidence = refusals.next().unwrap().get("evidence").unwrap();
        assert_eq!(get_str(evidence, "message"), Some(AMBIGUOUS), "{standard}");
        let subject = &rows(evidence, "sites")[0];
        assert!(get_str(subject, "path").unwrap().ends_with("/good.cpp"), "{subject:?}");
        assert_eq!(get_u64(subject, "lo"), Some(place), "{subject:?}");
        ended.publishes(&["int both(){return 0;}", "int both();"], OWN_DRIVER, 4);
    }
}
