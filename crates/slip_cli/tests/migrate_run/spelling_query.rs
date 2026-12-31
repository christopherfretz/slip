//! WP-985, `spec/landed/migrate/WP-985.md`: `--spelling-query ask`. At each name
//! that a judged image refutes, the front end says which spellings reach the
//! wanted declaration, and the reader's shard keeps what it says. The compiler of
//! every command is the clang of the images.

use super::emitted_images::{clang, compiled_by};
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_to_end;
use super::*;
use slip_digest::map::with_input;
use slip_digest::spelling::{Obligation, Spelling, check_spellings};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::overlay::Overlay;
use slip_model::spelling_answers::{
    Answer, Candidate, Decided, NotAsked, RefutedName, SpellingAnswers, SpellingList, Word as _,
};
use slip_model::{Phase, Plan, Shard, Status};

const ASK: [&str; 2] = ["--spelling-query", "ask"];
const OFF: [&str; 2] = ["--spelling-query", "off"];

/// `acme` hides the global function, and its own does not take the argument.
const HIDDEN: &str = "int helper(int);
namespace acme { int helper(const char *); }
namespace legacy { int use() { return helper(1); } }
";

/// One reader's image that the run judged.
struct Image {
    shard: Shard,
    bytes: Vec<u8>,
}

struct Ran {
    root: PathBuf,
    code: i32,
    out: String,
    summary: Value,
    patch: String,
    images: Vec<Image>,
}

/// The files under `src`, the first of which is `m.cpp`. A second run in one
/// directory begins without what the first one stored.
fn run_in(root: &Path, files: &[(&str, &str)], options: &[&str]) -> Ran {
    run_within("40", root, files, options)
}

/// The same with so many judgments.
fn run_within(rounds: &str, root: &Path, files: &[(&str, &str)], options: &[&str]) -> Ran {
    let store = root.join("store");
    if store.exists() {
        fs::remove_dir_all(&store).unwrap();
    }
    // A run says once what it does with the digest.
    let own = options.contains(&"--outcome-digest");
    let one_pass = if own { &ONE_PASS[..1] } else { ONE_PASS };
    let options = [one_pass, options].concat();
    let [("m.cpp", main), more @ ..] = files else { panic!("no m.cpp") };
    let (code, out, summary) =
        run_to_end(root, rounds, main, "", more, (&options, "c++20"), |db| {
            compiled_by(db, clang().path.to_str().unwrap());
        });
    let store = Store::open(&store, Access::Shared).unwrap();
    let id = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&id).unwrap().unwrap()).unwrap();
    let mut images = Vec::new();
    for round in (0..40).map(|n| (1 << 63) + n) {
        for reader in &plan.observers {
            if let Some(bytes) = store.read_shard(&id, Phase::Verify, round, &reader.id).unwrap() {
                images.push(Image { shard: Shard::from_bytes(&bytes).unwrap(), bytes });
            }
        }
    }
    assert!(!images.is_empty(), "{out}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Ran { root: root.to_owned(), code, out, summary, patch, images }
}

/// The run with `ask` of a program that ends alike with `off` and `use` (WP-987).
fn ask(tag: &str, main: &str) -> (case_scratch::Scratch, Ran) {
    used::as_off(tag, &[("m.cpp", main)], &used::driver(&["NEW::use"]));
    let root = test_root(&format!("wp985-{tag}"));
    let ran = run_in(&root, &[("m.cpp", main)], &ASK);
    (root, ran)
}

impl Ran {
    fn answers(&self, image: usize) -> &SpellingAnswers {
        self.images[image].shard.spelling_answers.as_ref().expect("an image that was asked")
    }

    /// The one refuted name of the first image.
    fn first(&self) -> &RefutedName {
        let of = self.answers(0);
        let [name] = &of.names[..] else { panic!("{of:?}\n{}", self.out) };
        name
    }

    /// The count at `path` of `spelling_query`.
    fn count(&self, path: &[&str]) -> u64 {
        let of = get_field(&self.summary, "spelling_query").unwrap();
        let (last, path) = path.split_last().unwrap();
        let of = path.iter().fold(of, |of, name| get_field(of, name).unwrap());
        get_u64(of, last).unwrap()
    }

    /// Published, with the line `new` in the image.
    fn published(&self, new: &str) {
        assert_eq!(self.code, 0, "{}", self.out);
        assert!(self.patch.contains(&format!("\n+{new}\n")), "{}", self.patch);
        assert!(
            self.images.last().unwrap().shard.spelling_answers.as_ref().unwrap().names.is_empty()
        );
    }
}

fn listed(name: &RefutedName) -> &SpellingList {
    let Answer::Listed(list) = &name.answer else { panic!("{name:?}") };
    list
}

/// `name` behind what a candidate writes in front of it.
fn written(candidate: &Candidate, name: &str) -> String {
    assert_eq!(candidate.text.replaced, 0);
    let root = if candidate.text.rooted { "::" } else { "" };
    let path: String = candidate.text.components.iter().flat_map(|c| [c.as_str(), "::"]).collect();
    format!("{root}{path}{name}")
}

fn first_binding(list: &SpellingList) -> &Candidate {
    list.candidates.iter().find(|c| c.decided == Decided::Binds).expect("a candidate that binds")
}

/// What the spelling check says of `name` in the one place where `text`, a file of
/// its own, has it: whether it is the declaration of the image's obligation.
fn binds(ran: &Ran, text: &str, name: &str) -> Spelling {
    let shard = &ran.images[0].shard;
    let store = Store::open(&ran.root.join("store"), Access::Shared).unwrap();
    let overlay = shard.binding.as_ref().unwrap().overlay.unwrap();
    let overlay =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &overlay).unwrap().unwrap())
            .unwrap();
    let key = overlay.spellings[usize::try_from(ran.first().index).unwrap()].key;
    let plan = Digest::from_hex(get_str(&ran.summary, "plan").unwrap()).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan).unwrap().unwrap()).unwrap();
    let mut observer = plan.observers[0].clone();
    let main = observer.main.path.clone();
    let main = std::str::from_utf8(&main).unwrap();
    let image = main.replace("m.cpp", "by_hand.cpp");
    fs::write(&image, text).unwrap();
    for word in &mut observer.command.argv {
        *word = String::from_utf8(word.clone()).unwrap().replace("m.cpp", "by_hand.cpp").into();
    }
    let lo = u32::try_from(text.find(&format!("return {name}")).unwrap() + 7).unwrap();
    let hi = lo + u32::try_from(name.len()).unwrap();
    let obligation = Obligation { file: image.into_bytes(), lo, hi, key };
    let rules = RuleTable::new(Vec::new()).unwrap();
    let mut options = ParseOptions::default();
    options.written_refs = true;
    options.decl_extents_only = true;
    options.pp_record = true;
    let (shard, said) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        with_input(unit, &<[u8]>::to_vec, |input| {
            let none = slip_digest::ReadOnly::NO_FILE;
            check_spellings(unit, input, &rules, none, &[], &[], &[], &[obligation])
        })
        .unwrap()
    })
    .unwrap();
    assert_eq!(shard.outcome.errors, 0, "{:?}", shard.outcome);
    said.unwrap().pop().unwrap()
}

/// The image has an error, so its shard has no spelling section. The front end is
/// asked all the same, and its list has the spelling that binds when it is
/// written into the image by hand.
#[test]
fn wp985_a_hidden_name_has_a_candidate_that_binds_when_it_is_written() {
    let (_root, ran) = ask("hidden", HIDDEN);
    let first = &ran.images[0].shard;
    assert_eq!(first.outcome.status, Status::Diagnosed);
    let said = &first.outcome.message;
    assert!(said.ends_with("m.cpp:3:37: no matching function for call to 'helper'"), "{said}");
    assert_eq!((&first.spellings, &first.verdict), (&None, &None));
    let name = ran.first();
    assert_eq!((name.diagnosed, &*name.name), (true, "acme::helper(const char *)"));
    let list = listed(name);
    assert!(list.site.unit_has_errors);
    let candidate = written(first_binding(list), "helper");
    assert_eq!(candidate, "::helper");
    let image =
        HIDDEN.replace("legacy", "acme").replace("return helper", &format!("return {candidate}"));
    assert_eq!(binds(&ran, &image, &candidate), Spelling::Holds);
    ran.published("namespace acme { int use() { return ::helper(1); } }");
    for path in [&["asked"][..], &["answered"], &["with_binding_candidate_first"]] {
        assert_eq!(ran.count(path), 1, "{path:?}");
        assert_eq!(ran.count(&[&["in_a_diagnosed_image"], path].concat()), 1, "{path:?}");
        assert_eq!(ran.count(&[&["in_a_clean_image"], path].concat()), 0, "{path:?}");
    }
    assert_eq!((ran.count(&["images"]), ran.count(&["images_failed"])), (2, 0));
}

/// The image has no error: the name finds another type. As it stands, the check by
/// hand says the same.
#[test]
fn wp985_a_name_that_binds_elsewhere_has_a_candidate_that_binds() {
    let main = "struct T { int v; };
namespace acme { struct T { int v; }; }
namespace legacy { int use() { return T{1}.v; } }
";
    let (_root, ran) = ask("elsewhere", main);
    let first = &ran.images[0].shard;
    assert_eq!(first.outcome.status, Status::Ok);
    let refuted: Vec<_> =
        first.spellings.as_ref().unwrap().failed.iter().map(|f| f.index).collect();
    let name = ran.first();
    assert_eq!((name.diagnosed, &*name.name, refuted), (false, "acme::T", vec![name.index]));
    let candidate = written(first_binding(listed(name)), "T");
    assert_eq!(candidate, "::T");
    let image = main.replace("legacy", "acme");
    let found = Spelling::Fails { found: name.found, found_name: name.name.clone() };
    assert_eq!(binds(&ran, &image, "T"), found);
    let image = image.replace("return T", &format!("return {candidate}"));
    assert_eq!(binds(&ran, &image, &candidate), Spelling::Holds);
    ran.published("namespace acme { int use() { return ::T{1}.v; } }");
    assert_eq!(ran.count(&["in_a_clean_image", "calibration", "Agrees"]), 1);
    assert_eq!(ran.count(&["in_a_diagnosed_image", "asked"]), 0);
}

/// The judge obliges the class in front of a member and not the member, so the
/// question is for the class. The word for a member is in `slip_digest`'s
/// `wp985_a_member_of_a_class_has_a_word`.
#[test]
fn wp985_a_member_of_a_hidden_class_is_asked_at_the_class() {
    let (_root, ran) = ask(
        "member",
        "struct T { static constexpr int k = 1; };
namespace acme { struct T { static constexpr int k = 2; }; }
namespace legacy { int use() { return T::k; } }
",
    );
    let list = listed(ran.first());
    assert_eq!((list.site.role.word(), &*written(first_binding(list), "T")), ("Nns", "::T"));
    ran.published("namespace acme { int use() { return ::T::k; } }");
}

/// The type is hidden by a function, and the front end stops at the name: it
/// records none.
#[test]
fn wp985_an_error_at_a_name_without_a_row_is_not_asked() {
    let (_root, ran) = ask(
        "no-row",
        "struct T { int v; };
namespace acme { void T(); }
namespace legacy { int use() { return (new T{1})->v; } }
",
    );
    let said = &ran.images[0].shard.outcome.message;
    assert!(said.ends_with("m.cpp:3:42: expected a type"), "{said}");
    let name = ran.first();
    assert_eq!((name.found, &*name.name), (None, ""));
    assert_eq!(name.answer, Answer::NotAsked(NotAsked::NoRow));
    assert_eq!((ran.count(&["asked"]), ran.count(&["not_asked", "no_row"])), (0, 1));
    ran.published("namespace acme { int use() { return (new ::T{1})->v; } }");
}

/// Here the front end's error is behind the name. Nothing says that the image
/// refutes the name, so it is only counted.
#[test]
fn wp985_a_name_without_a_row_and_without_an_error_is_counted() {
    let (_root, ran) = ask(
        "unanswered",
        "struct T { int v; };
namespace acme { void T(); }
namespace legacy { int use() { T t{1}; return t.v; } }
",
    );
    assert_eq!(ran.answers(0), &SpellingAnswers { unanswered: 1, ..SpellingAnswers::default() });
    assert_eq!(ran.count(&["unanswered_in_a_diagnosed_image"]), 1);
}

/// The stored bytes and what the run says are the same whatever the order of the
/// workers: two readers have the hidden name, and a third one has another.
#[test]
fn wp985_two_runs_store_the_same_answers() {
    let root = test_root("wp985-twice");
    let other = "namespace lib { int f(int); } using lib::f;
namespace acme { int f(int); }
namespace legacy { int other() { return f(1); } }
";
    let second = HIDDEN.replace("use()", "used()");
    let files = [("m.cpp", HIDDEN), ("n.cpp", &*second), ("o.cpp", other)];
    let runs =
        ["1", "3", "3"].map(|jobs| run_in(&root, &files, &[&ASK[..], &["-j", jobs]].concat()));
    let names: usize = (0..3).map(|image| runs[0].answers(image).names.len()).sum();
    assert_eq!(names, 3, "{}", runs[0].out);
    let calls = used::driver(&["NEW::use", "NEW::used", "NEW::other"]);
    used::as_off("twice", &files, &calls);
    for ran in &runs[1..] {
        assert_eq!(ran.patch, runs[0].patch);
        let query = |ran: &Ran| get_field(&ran.summary, "spelling_query").cloned();
        assert_eq!(query(ran), query(&runs[0]));
        let bytes =
            |ran: &Ran| ran.images.iter().map(|image| image.bytes.clone()).collect::<Vec<_>>();
        assert_eq!(bytes(ran), bytes(&runs[0]));
    }
}

/// The summary without what measures the run.
fn unmeasured(of: &Value) -> Value {
    match of {
        Value::Object(fields) => {
            let measures = |name: &str| {
                name.ends_with("_ns")
                    || name.contains("_time")
                    || name.contains("peak")
                    || name.contains("rss")
                    || name.contains("bytes_max")
            };
            let fields = fields.iter().filter(|(name, _)| !measures(name));
            Value::Object(fields.map(|(name, of)| (name.clone(), unmeasured(of))).collect())
        }
        Value::Array(all) => Value::Array(all.iter().map(unmeasured).collect()),
        other => other.clone(),
    }
}

/// `off` is the default, and with it nothing is asked. With `ask` the run ends as
/// without it: the shards have one section more, and the summary one field.
#[test]
fn wp985_nothing_but_the_answers_changes() {
    let copied = "namespace legacy { inline int g() { return 7; } struct S { int v; }; }
int main() { legacy::S s{0}; return legacy::g() - 7 + s.v; }
";
    used::as_off("moved", &[("m.cpp", copied)], "");
    for (tag, main) in [("hidden", HIDDEN), ("moved", copied)] {
        let root = test_root(&format!("wp985-off-{tag}"));
        let files = [("m.cpp", main)];
        let [none, off, ask] = [&[][..], &OFF, &ASK].map(|options| run_in(&root, &files, options));
        assert!(get_field(&none.summary, "spelling_query").is_none());
        for (ran, asked) in [(&off, false), (&ask, true)] {
            assert_eq!((ran.code, &ran.out, &ran.patch), (none.code, &none.out, &none.patch));
            assert_eq!(ran.images.len(), none.images.len(), "{tag}");
            for (image, before) in ran.images.iter().zip(&none.images) {
                assert_eq!(image.shard.spelling_answers.is_some(), asked);
                let without = Shard { spelling_answers: None, ..image.shard.clone() };
                assert_eq!(without.to_bytes(), before.bytes, "{tag}");
            }
            let mut summary = unmeasured(&ran.summary);
            let Value::Object(fields) = &mut summary else { panic!() };
            fields.retain(|(name, _)| !asked || name != "spelling_query");
            assert_eq!(summary, unmeasured(&none.summary), "{tag}");
        }
    }
}

#[test]
fn wp985_the_option_needs_the_judged_control() {
    for (options, said) in [
        (
            &["--site-ladders", "--spelling-query", "ask"][..],
            "`--spelling-query ask` requires `--judged-control`",
        ),
        (
            &["--judged-control", "--spelling-query", "x"],
            "`--spelling-query` takes `off`, `ask` or `use`",
        ),
    ] {
        let command = ["migrate", "run", "--db", "x", "--owned", "x", "--from", "a", "--to", "b"];
        let (code, _, err) =
            run_slip_switched(&os(&[&command[..], options].concat()), Some("1"), None);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains(said), "{err}");
    }
}

#[path = "spelling_query/used.rs"]
mod used;
