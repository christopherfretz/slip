//! WP-513. Exercise the first map. A replan can hide the refusal by
//! leaving the declaration in place, at which point the old spelling works.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;
use slip_model::Shard;
use slip_model::verdict::VerdictKind;

const LOOKUP: &str =
    "namespace legacy { inline int fixed(){return 1;} }\nusing namespace legacy;\n";
// The position builtin defeats nominal lookup of the new opening. The
// conditional diagnostic also rules out the exact split retry. The judge
// can check the literal and the delivered reference on the actual image.
const PRELUDE: &str = r#"#include "dep/lookup.h"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy { struct KnownBits { static int shl(int a,int b){return a+b;} }; }
void fail(const char *);
int CAT(marker_,__LINE__);
"#;
const EXPECT: &str = r#"#define EXPECT_EQ(x,y) ((x)==(y)?(void)0:fail(true ? #x : "error"))
"#;
const CALL: &str = "inline void test(){EXPECT_EQ(KnownBits::shl(1,2), 2);}\n";

struct Run {
    root: case_scratch::Scratch,
    summary: Value,
    first: Value,
}

impl Run {
    fn map(tag: &str, extra: &str, macros: &str, call: &str, other: Option<&str>) -> Self {
        Self::ordered(tag, extra, macros, call, other, false)
    }

    fn ordered(
        tag: &str,
        extra: &str,
        macros: &str,
        call: &str,
        other: Option<&str>,
        reverse: bool,
    ) -> Self {
        Self::configured(tag, [extra, macros, call], other, reverse, &["--site-ladders"])
    }

    fn configured(
        tag: &str,
        [extra, macros, call]: [&str; 3],
        other: Option<&str>,
        reverse: bool,
        options: &[&str],
    ) -> Self {
        let root = test_root(tag);
        let dir = root.join("rounds");
        let mut files = vec![("dep/lookup.h", LOOKUP)];
        let src = format!("{PRELUDE}{extra}{macros}{call}");
        let main = if let Some(second) = other {
            files.extend([("foo.h", src.as_str()), ("b.cpp", second)]);
            "#include \"foo.h\"\n"
        } else {
            &src
        };
        let summary = run_configured(
            &root,
            "6",
            main,
            "",
            &files,
            &[options, &["--rounds-dir", dir.to_str().unwrap()]].concat(),
            |db| {
                if reverse {
                    write_cdb(
                        db.parent().unwrap(),
                        oracle::oracle().as_command_word(),
                        &["b.cpp", "m.cpp"],
                    );
                }
            },
        );
        let pass = &rows(report(&summary), "blame")[0];
        let round = get_u64(pass, "verify_round").unwrap();
        let first = json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap())
            .unwrap();
        Self { root, summary, first }
    }

    fn first_map(&self) -> &Value {
        self.first.get("site_ladders").unwrap()
    }

    fn stringized(&self) -> Vec<&Value> {
        rows(self.first_map(), "sites")
            .iter()
            .filter(|s| rows(s, "classes").iter().any(|c| c.as_str() == Some("stringized")))
            .collect()
    }

    fn accepted(&self, readers: usize) {
        let result = report(&self.summary);
        assert!(rows(result, "pins").is_empty(), "{result:?}");
        let [pass] = rows(result, "blame") else { panic!("{result:?}") };
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"));
        let sites = self.stringized();
        let writes: Vec<_> = sites.iter().filter(|s| get_u64(s, "candidates") != Some(0)).collect();
        let [write] = writes.as_slice() else { panic!("{sites:?}") };
        assert!(rows(write, "classes").iter().any(|v| v.as_str() == Some("spell_rejected")));
        assert_eq!(get_u64(write, "candidates"), Some(1));
        assert_eq!(get_u64(write, "rung"), Some(1));
        assert_eq!(get_str(write, "comparison"), Some("confirmed"));
        assert!(rows(write, "refutations").is_empty());
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap();
        assert!(patch.contains("::acme::KnownBits::shl(1,2)"), "{patch}");
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let digest = |v: &Value, k| Digest::from_hex(get_str(v, k).unwrap()).unwrap();
        let units = rows(&self.summary, "units");
        assert_eq!(units.len(), readers);
        for unit in units {
            let bytes = store
                .read_shard(
                    &digest(&self.summary, "plan"),
                    Phase::Verify,
                    get_u64(pass, "verify_round").unwrap(),
                    &digest(unit, "observer"),
                )
                .unwrap()
                .unwrap();
            let shard = Shard::from_bytes(&bytes).unwrap();
            assert!(
                shard.verdict.unwrap().kind == VerdictKind::Verified || shard.by_outcome.is_some()
            );
            assert_eq!(shard.relaxed.iter().flatten().map(|pair| pair.strings).sum::<u64>(), 1);
        }
    }

    fn no_offer(&self) {
        let sites = self.stringized();
        let [site] = sites.as_slice() else { panic!("{sites:?}") };
        assert!(rows(site, "classes").iter().any(|v| v.as_str() == Some("spell_rejected")));
        assert_eq!(get_u64(site, "candidates"), Some(0));
        assert_eq!(get_u64(site, "rung"), Some(0));
        assert_eq!(get_u64(&rows(site, "refutations")[0], "rung"), Some(0));
        assert_eq!(rows(report(&self.summary), "pins").len(), 1);
    }
}

#[test]
fn wp513_expect_eq_writes_only_the_moving_argument() {
    let call = "inline void test(){EXPECT_EQ(KnownBits::shl(1,2), 2); EXPECT_EQ(fixed(), 1);}\n";
    let run = Run::map("wp513-mixed", "", EXPECT, call, None);
    run.accepted(1);
    let sites = run.stringized();
    assert_eq!(sites.len(), 2);
    let fixed = sites.iter().find(|s| get_u64(s, "rung") == Some(0)).unwrap();
    assert_eq!(get_u64(fixed, "candidates"), Some(0));
    assert!(rows(fixed, "refutations").is_empty());
    assert!(
        fs::read_to_string(run.root.join("final.patch"))
            .unwrap()
            .contains("EXPECT_EQ(::acme::KnownBits::shl(1,2), 2); EXPECT_EQ(fixed(), 1);")
    );
}

#[test]
fn wp513_shared_argument_has_one_candidate_and_two_accepting_readers() {
    Run::map("wp513-shared", "", EXPECT, CALL, Some("#include \"foo.h\"\n")).accepted(2);
}

#[test]
fn wp513_both_deliveries_of_one_argument_agree() {
    let twice = EXPECT.replace("(x)==", "((x)+(x))==");
    Run::map("wp513-twice", "", &twice, CALL, None).accepted(1);
}

#[test]
fn wp513_one_wrong_reader_refutes_the_write_and_steps_back() {
    let bad = "#ifdef BAD\nnamespace other { struct KnownBits { static int shl(int,int){return 5;} }; }\n#define acme other\n#endif\n";
    let run = Run::map("wp513-wrong", bad, EXPECT, CALL, Some("#define BAD\n#include \"foo.h\"\n"));
    let sites = run.stringized();
    let [site] = sites.as_slice() else { panic!("{sites:?}") };
    assert_eq!(get_u64(site, "candidates"), Some(1));
    assert_eq!(get_str(site, "comparison"), Some("refuted"));
    let [failure] = rows(site, "refutations") else { panic!("{site:?}") };
    assert_eq!(get_u64(failure, "rung"), Some(1));
    assert_eq!(get_str(failure, "reason"), Some("binding"));
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert_eq!(rows(report(&run.summary), "pins").len(), 1);
    assert!(fs::read_to_string(run.root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp513_pasted_and_stringized_operand_has_no_offer() {
    let paste = EXPECT.replace("(x)==", "(DISCARD(prefix_ ## x) x)==");
    Run::map("wp513-paste", "#define DISCARD(...)\n", &paste, CALL, None).no_offer();
}

#[test]
fn wp513_argument_delivered_from_body_text_has_no_offer() {
    let body = "#define FIXED() EXPECT_EQ(KnownBits::shl(1,2), 2)\ninline void test(){FIXED();}\n";
    Run::map("wp513-body", "", EXPECT, body, None).no_offer();
}

#[test]
fn wp513_different_landings_have_no_candidate_and_count_the_cause() {
    let other = "struct Other { static int shl(int,int){return 5;} };\n";
    let split = EXPECT.replace("(y)", "([](){using KnownBits=Other; return (x);}())");
    let run = Run::map("wp513-disagree", other, &split, CALL, None);
    run.no_offer();
    let counts = run.first_map().get("no_candidate_by_class").unwrap();
    assert_eq!(get_u64(counts, "uses_disagree"), Some(1), "{counts:?}");
}

#[test]
fn wp513_forwarded_and_variadic_arguments_follow_the_record() {
    let outer = "#define OUT(expr) EXPECT_EQ(expr,2)\n";
    let call = "inline void test(){OUT(KnownBits::shl(1,2));}\n";
    Run::map("wp513-forward", outer, EXPECT, call, None).accepted(1);
    let var = "#define EXPECT_EQ(y,...) ((__VA_ARGS__)==(y)?(void)0:fail(true ? #__VA_ARGS__ : \"error\"))\n";
    let call = "inline void test(){EXPECT_EQ(2,KnownBits::shl(1,2));}\n";
    Run::map("wp513-variadic", "", var, call, None).accepted(1);
}

#[test]
fn wp513_macro_name_empty_and_discarded_arguments_do_not_supply_a_stringized_site() {
    let extra = "#define ARG KnownBits\n#define EMPTY(x) #x\n";
    let call = r"inline void test(){EXPECT_EQ(ARG::shl(1,2), 2); fail(EMPTY());}
#if 0
void unused(){ EXPECT_EQ(KnownBits::shl(1,2),2); }
#endif
";
    let run = Run::map("wp513-inactive", extra, EXPECT, call, None);
    assert!(run.stringized().is_empty());
    let patch = fs::read_to_string(run.root.join("final.patch")).unwrap();
    assert!(patch.contains("+#define ARG ::acme::KnownBits"), "{patch}");
    assert!(!patch.lines().any(|s| s.starts_with('+') && s.contains("EXPECT_EQ(")));
}

/// `#define BAD` makes the reader paste and stringize the argument. The other
/// reader has `plain`.
fn paste_macros(plain: &str) -> String {
    format!(
        r#"#ifdef BAD
#define DISCARD(...)
#define EXPECT_EQ(x,y) ((DISCARD(prefix_ ## x) x)==(y)?(void)0:fail(true ? #x : "error"))
#else
{plain}#endif
"#
    )
}

fn shared_paste(tag: &str, plain: &str, reverse: bool) -> Run {
    let macros = paste_macros(plain);
    Run::ordered(tag, "", &macros, CALL, Some("#define BAD\n#include \"foo.h\"\n"), reverse)
}

#[test]
fn wp513_paste_in_another_reader_excludes_the_new_argument_offer_in_both_orders() {
    for reverse in [false, true] {
        let run = shared_paste("wp513-shared-paste", EXPECT, reverse);
        run.no_offer();
        let counts = run.first_map().get("no_candidate_by_class").unwrap();
        assert_eq!(get_u64(counts, "pasted"), Some(1), "{counts:?}");
        let [site] = run.stringized()[..] else { panic!() };
        assert!(rows(site, "classes").iter().any(|c| c.as_str() == Some("pasted")));
        let ladder = report(&run.summary);
        let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
        assert_eq!(get_str(pin, "repair"), Some("hard_pin"));
        assert_eq!(pin.get("direct"), Some(&Value::Bool(true)));
        let origin = pin.get("origin").unwrap();
        for field in ["path", "lo", "hi"] {
            assert_eq!(origin.get(field), site.get(field));
        }
        assert_eq!(get_str(&run.summary, "stop_reason"), Some("base_verified"));
        let gate = rows(&run.summary, "rounds")[0].get("publication").unwrap();
        assert_eq!(get_u64(gate, "unverified"), Some(0));
        assert!(rows(run.summary.get("sides").unwrap(), "movers").is_empty());
        assert!(fs::read_to_string(run.root.join("final.patch")).unwrap().is_empty());
    }
}

fn paste_diagnostic<'a>(pass: &'a Value, bad: &Value, site: &Value, post: &str) -> &'a Value {
    let [failure] = rows(pass, "refutations") else { panic!("{pass:?}") };
    assert_eq!(failure.get("reader"), bad.get("observer"));
    assert_eq!(get_str(failure, "reason"), Some("diagnostic"));
    assert_eq!(get_u64(pass, "units_refuted"), Some(0));
    let evidence = failure.get("evidence").unwrap();
    assert!(get_str(evidence, "message").unwrap().contains("pasting formed 'prefix_::'"));
    assert_eq!(evidence.get("first"), Some(&Value::Bool(true)));
    let [caret, expansion] = rows(evidence, "sites") else { panic!("{evidence:?}") };
    assert_eq!(get_str(caret, "kind"), Some("Caret"));
    assert_eq!(caret.get("path"), site.get("path"));
    assert_eq!(get_u64(caret, "lo"), Some(post.find("## x").unwrap() as u64));
    assert_eq!(caret.get("hi"), caret.get("lo"));
    assert_eq!(get_str(expansion, "kind"), Some("Expansion"));
    assert_eq!(expansion.get("path"), site.get("path"));
    assert_eq!(get_u64(expansion, "lo"), Some(post.rfind("EXPECT_EQ(").unwrap() as u64));
    assert_eq!(get_u64(expansion, "hi"), Some(post.rfind(");}").unwrap() as u64));
    failure
}

/// File names without the directory.
type Names = Vec<String>;

/// The image of one judgment, for a place that it keeps: the readers that
/// state what the name means there, the files that have an edit, and those of
/// them that `b.cpp` reads. `b.cpp` read the place too and refutes nothing.
fn kept_place(run: &Run, pass: &Value, site: &Value) -> [Names; 3] {
    let store = Store::open(&run.root.join("store"), Access::Shared).unwrap();
    let digest = |v: &Value, k| Digest::from_hex(get_str(v, k).unwrap()).unwrap();
    let name = |path: &str| path.rsplit('/').next().unwrap().to_owned();
    let units: Vec<_> = rows(&run.summary, "units")
        .iter()
        .map(|u| (digest(u, "observer"), name(get_str(u, "main_path").unwrap())))
        .collect();
    let bytes = store.read_object(Object::Overlay, &digest(pass, "overlay")).unwrap().unwrap();
    let image = Overlay::from_bytes(&bytes).unwrap();
    let bad = units.iter().find(|(_, main)| main == "b.cpp").unwrap().0;
    let plan = digest(&run.summary, "plan");
    let round = get_u64(pass, "verify_round").unwrap();
    let bytes = store.read_shard(&plan, Phase::Verify, round, &bad).unwrap().unwrap();
    let shard = Shard::from_bytes(&bytes).unwrap();
    let (inputs, spellings) = (shard.inputs.unwrap(), shard.spellings.unwrap());
    assert!(spellings.failed.is_empty(), "{spellings:?}");

    let place = (get_u64(site, "lo").unwrap(), get_u64(site, "hi").unwrap());
    let mut stated = Names::new();
    for role in image.spelling_roles.iter().filter(|r| (r.pre_lo, r.pre_hi) == place) {
        stated.push(units.iter().find(|(id, _)| *id == role.observer).unwrap().1.clone());
        let mut held = spellings.held.iter();
        assert!(held.any(|s| (s.first..s.first + s.count).contains(&role.spelling)));
    }
    let edited: Vec<_> = image.files.iter().filter(|f| f.pre != f.post).collect();
    let names = |read: bool| {
        let files = edited.iter().filter(|f| !read || inputs.iter().any(|i| i.path == f.path));
        files.map(|f| name(std::str::from_utf8(&f.path).unwrap())).collect()
    };
    [stated, names(false), names(true)]
}

#[test]
fn wp513_existing_file_offer_is_refuted_via_the_paste_invocation() {
    // The first reader's ordinary file offer still reaches the judge.
    // The caret is on ## in the definition, but the recorded invocation
    // contains exactly one edited argument in the pasting reader.
    let run = shared_paste("wp513-file-paste", "inline void EXPECT_EQ(int,int){}\n", false);
    let [site] = run.stringized()[..] else { panic!() };
    assert_eq!(get_u64(site, "candidates"), Some(1));
    let ladder = report(&run.summary);
    let [first, base, recheck] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    let bad = rows(&run.summary, "units")
        .iter()
        .find(|u| get_str(u, "main_path").unwrap().ends_with("/b.cpp"))
        .unwrap();
    let source = fs::read_to_string(run.root.join("src/foo.h")).unwrap();
    let post = source
        .replace("namespace legacy", "namespace acme")
        .replace("EXPECT_EQ(KnownBits", "EXPECT_EQ(::acme::KnownBits");
    let ledger = rows(ladder.get("ledger").unwrap(), "refuted");
    let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
    let origin = pin.get("origin").unwrap();
    for field in ["path", "lo", "hi", "slot"] {
        assert_eq!(origin.get(field), site.get(field));
    }
    let final_site = rows(ladder, "sites")
        .iter()
        .find(|s| s.get("lo") == site.get("lo") && s.get("path") == site.get("path"))
        .unwrap();
    let [one, zero] = rows(final_site, "refutations") else { panic!("{final_site:?}") };
    assert_eq!(rows(site, "refutations"), std::slice::from_ref(one));
    let counts = first.get("counts").unwrap();
    assert_eq!(get_u64(counts, "edited"), Some(1));
    assert_eq!(get_u64(counts, "unattributed"), Some(0));
    assert_eq!(get_u64(first, "sites_refuted"), Some(1));
    let failure = paste_diagnostic(first, bad, site, &post);
    assert_eq!(get_str(failure, "blame"), Some("edited"));
    assert_eq!(failure.get("target"), Some(origin));
    assert_eq!(get_str(failure.get("evidence").unwrap(), "via"), Some("expansion"));
    assert_eq!(get_u64(one, "rung"), Some(1));
    assert_eq!(one.get("verify_round"), first.get("verify_round"));
    let entry = ledger
        .iter()
        .find(|e| {
            e.get("site") == Some(origin) && e.get("verify_round") == first.get("verify_round")
        })
        .unwrap();
    assert_eq!(get_str(entry, "quality"), Some("root"));
    assert_eq!(get_u64(zero, "rung"), Some(0));
    assert_eq!(zero.get("verify_round"), base.get("verify_round"));
    assert_eq!(get_str(pin, "repair"), Some("hard_pin"));
    assert_eq!(pin.get("direct"), Some(&Value::Bool(true)));
    assert_eq!(pin.get("verify_round"), base.get("verify_round"));
    assert!(rows(ladder.get("withdrawal").unwrap(), "events").is_empty());
    // Only the other reader states what the kept name means. The pasting one
    // reads no edited file, since the last image has none. So the place is
    // confirmed without it (WP-798), and nothing is published.
    let [stated, edited, read] = kept_place(&run, recheck, final_site);
    assert_eq!(stated, ["m.cpp"]);
    assert!(edited.is_empty() && read.is_empty(), "{edited:?} {read:?}");
    assert!(rows(recheck, "refutations").is_empty());
    assert_eq!(recheck.get("run_wide"), Some(&Value::Null));
    assert_eq!(get_str(final_site, "comparison"), Some("confirmed"));
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("base_verified"));
    assert_eq!(run.summary.get("overlay"), recheck.get("overlay"));
    assert!(rows(run.summary.get("sides").unwrap(), "movers").is_empty());
    assert!(fs::read_to_string(run.root.join("final.patch")).unwrap().is_empty());
}

/// The same place, but another class moves in a file that the pasting reader
/// reads: the header of the place, or its own main file. The reader states
/// nothing for the place and refutes nothing, and that is no confirmation.
#[test]
fn wp798_a_pasting_reader_that_an_edit_reaches_leaves_the_place_unobserved() {
    const MOVES: &str = "namespace legacy { struct Other { int x; }; }\n";
    let macros = paste_macros("inline void EXPECT_EQ(int,int){}\n");
    let bad = "#define BAD\n#include \"foo.h\"\n";
    let own = format!("{bad}{MOVES}");
    for (tag, extra, other, file) in [
        ("wp798-paste-header", MOVES, bad, "foo.h"),
        ("wp798-paste-main", "", own.as_str(), "b.cpp"),
    ] {
        let run = Run::map(tag, extra, &macros, CALL, Some(other));
        let ladder = report(&run.summary);
        let last = rows(ladder, "blame").last().unwrap();
        let [site] = run.stringized()[..] else { panic!() };
        let site = rows(ladder, "sites")
            .iter()
            .find(|s| s.get("lo") == site.get("lo") && s.get("path") == site.get("path"))
            .unwrap();
        let [stated, edited, read] = kept_place(&run, last, site);
        assert_eq!(stated, ["m.cpp"], "{tag}");
        assert_eq!([edited, read], [[file], [file]], "{tag}");
        assert!(rows(last, "refutations").is_empty(), "{tag}: {last:?}");
        assert_eq!(get_str(site, "comparison"), Some("unobserved"), "{tag}");
        assert_eq!(
            rows(last.get("run_wide").unwrap(), "reasons"),
            [Value::Str("site_unobserved".into())],
            "{tag}"
        );
        assert_eq!(get_str(&run.summary, "stop_reason"), Some("verify_rejected"), "{tag}");
        assert!(fs::read_to_string(run.root.join("final.patch")).unwrap().is_empty(), "{tag}");
    }
}

#[test]
fn wp513_paste_with_only_a_delivered_body_write_stays_unattributed() {
    // Kiln WP-5496. Neither the caret nor the recorded invocation covers
    // the edit to ARG's definition. Delivery alone cannot assign blame.
    let macros = r#"#ifdef BAD
#define DISCARD(...)
#define TRY_PASTE(x) DISCARD(prefix_ ## x)
#define EXPECT_EQ(x,y) ((TRY_PASTE(x) x)==(y)?(void)0:fail(true ? #x : "error"))
#else
inline void EXPECT_EQ(int,int){}
#endif
"#;
    let run = Run::map(
        "wp513-body-paste",
        "#define ARG KnownBits\n",
        macros,
        &CALL.replace("KnownBits", "ARG"),
        Some("#define BAD\n#include \"foo.h\"\n"),
    );
    let source = fs::read_to_string(run.root.join("src/foo.h")).unwrap();
    let offset = source.find("ARG KnownBits").unwrap() + "ARG ".len();
    let site = rows(run.first_map(), "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(offset as u64))
        .unwrap();
    assert_eq!(get_u64(site, "candidates"), Some(1));
    assert!(rows(site, "refutations").is_empty());
    let ladder = report(&run.summary);
    let [pass, recheck] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    assert_eq!(get_u64(pass.get("counts").unwrap(), "unattributed"), Some(1));
    assert_eq!(get_u64(pass, "sites_refuted"), Some(0));
    let bad = rows(&run.summary, "units")
        .iter()
        .find(|u| get_str(u, "main_path").unwrap().ends_with("/b.cpp"))
        .unwrap();
    let post = source
        .replace("namespace legacy", "namespace acme")
        .replace("ARG KnownBits", "ARG ::acme::KnownBits");
    let failure = paste_diagnostic(pass, bad, site, &post);
    assert_eq!(get_str(failure, "blame"), Some("unattributed"));
    assert_eq!(failure.get("target"), Some(&Value::Null));
    assert!(failure.get("evidence").unwrap().get("via").is_none());
    assert!(rows(ladder, "pins").is_empty());
    let withdrawal = ladder.get("withdrawal").unwrap();
    assert_eq!(rows(withdrawal, "readers"), std::slice::from_ref(bad.get("observer").unwrap()));
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    assert_eq!(get_u64(event, "writes"), Some(2));
    assert_eq!(
        rows(withdrawal, "recheck_rounds"),
        std::slice::from_ref(recheck.get("verify_round").unwrap())
    );
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("base_verified"));
    assert!(rows(run.summary.get("sides").unwrap(), "movers").is_empty());
    assert!(fs::read_to_string(run.root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp513_a_paste_only_reader_has_no_delivered_name_to_claim() {
    // No expression, stringization or written reference to KnownBits
    // survives in the second reader. Its paste still consumes the token.
    let macros = format!(
        "#ifdef BAD\n#define DROP(...)\n#define EXPECT_EQ(x,y) DROP(prefix_ ## x)\n#else\n{EXPECT}#endif\n"
    );
    let run =
        Run::map("wp513-paste-only", "", &macros, CALL, Some("#define BAD\n#include \"foo.h\"\n"));
    run.no_offer();
    let counts = run.first_map().get("no_candidate_by_class").unwrap();
    assert_eq!(get_u64(counts, "pasted"), Some(1));
}

#[test]
fn wp513_identical_text_for_different_overloads_is_not_consensus() {
    let functions =
        "namespace legacy { inline int fn(int x){return x;} inline int fn(double){return 0;} }\n";
    let call = "inline void test(){ EXPECT_EQ(fn, 2); }\n";
    // Each overload alone asks for exactly the same bytes at the same site.
    for (left, right, agrees) in [("1", "1", true), ("1.", "1.", true), ("1", "1.", false)] {
        let macros = EXPECT.replace("(x)==", &format!("(x({left}) + x({right}))=="));
        let run = Run::map("wp513-overloads", functions, &macros, call, None);
        let [site] = run.stringized()[..] else { panic!() };
        assert_eq!(get_u64(site, "candidates"), Some(u64::from(agrees)), "{site:?}");
        let causes = run.first_map().get("no_candidate_by_class").unwrap();
        let patch = fs::read_to_string(run.root.join("final.patch")).unwrap();
        assert_eq!(patch.contains("EXPECT_EQ(::acme::fn, 2)"), agrees);
        if agrees {
            assert_eq!(get_str(site, "comparison"), Some("confirmed"));
            assert!(causes.get("uses_disagree").is_none());
        } else {
            assert_eq!(get_u64(causes, "uses_disagree"), Some(1));
            assert_eq!(get_u64(site, "rung"), Some(0));
        }
    }
}

#[test]
fn wp513_paste_on_the_last_argument_token_in_another_reader_excludes_the_offer() {
    // The independent file spelling of legacy::KnownBits already has a
    // mapped edit. Use global lookup through the old namespace instead.
    let macros = r#"#ifdef BAD
#define DROP(...)
#define EXPECT_EQ(x,y) DROP(x ## _t)
#else
#define EXPECT_EQ(x,y) ((x::shl(1,2))==(y)?(void)0:fail(true ? #x : "error"))
#endif
"#;
    let call = "inline void test(){EXPECT_EQ(::KnownBits,2);}\n";
    let single = Run::map("wp513-last-control", "", macros, call, None);
    let [site] = single.stringized()[..] else { panic!() };
    assert_eq!(get_u64(site, "candidates"), Some(1));
    assert_eq!(get_str(site, "comparison"), Some("confirmed"));
    for reverse in [false, true] {
        let run = Run::ordered(
            "wp513-last-paste",
            "",
            macros,
            call,
            Some("#define BAD\n#include \"foo.h\"\n"),
            reverse,
        );
        run.no_offer();
        let [site] = run.stringized()[..] else { panic!() };
        let source = fs::read_to_string(run.root.join("src/foo.h")).unwrap();
        let lo = source.find("::KnownBits,2").unwrap() as u64;
        assert_eq!(get_u64(site, "lo"), Some(lo));
        assert_eq!(get_u64(site, "hi"), Some(lo + 11));
        assert_eq!(
            get_u64(run.first_map().get("no_candidate_by_class").unwrap(), "pasted"),
            Some(1)
        );
        assert_eq!(get_str(&run.summary, "stop_reason"), Some("base_verified"));
        assert!(fs::read(run.root.join("final.patch")).unwrap().is_empty());
    }
}

#[test]
fn wp513_qualified_argument_keeps_its_mapped_reroot() {
    for (before, after) in
        [("legacy::KnownBits", "acme::KnownBits"), ("::legacy::KnownBits", "::acme::KnownBits")]
    {
        let call = CALL.replace("KnownBits", before);
        let run = Run::map("wp513-reroot", "", EXPECT, &call, None);
        let [site] = run.stringized()[..] else { panic!() };
        assert_eq!(rows(site, "classes").len(), 1, "{site:?}");
        assert_eq!(get_u64(site, "candidates"), Some(1));
        assert_eq!(get_u64(site, "rung"), Some(1));
        assert_eq!(get_str(site, "comparison"), Some("reader"));
        assert!(rows(site, "refutations").is_empty());
        assert!(rows(report(&run.summary), "pins").is_empty());
        let patch = fs::read_to_string(run.root.join("final.patch")).unwrap();
        assert!(patch.contains(&format!("EXPECT_EQ({after}::shl(1,2), 2)")), "{patch}");
    }
}

#[test]
fn wp513_refused_reroot_cannot_offer_the_same_invalid_tokens() {
    let call = CALL.replace("KnownBits", "legacy/*gap*/::KnownBits");
    // The unchanged call must refute at base and pin its subject.
    let options = &["--site-ladders", "--no-old-spelling-aliases"];
    let run = Run::configured("wp513-reroot-gap", ["", EXPECT, &call], None, false, options);
    let [site] = run.stringized()[..] else { panic!() };
    assert!(
        rows(site, "classes").iter().any(|v| v.as_str() == Some("comment_in_name")),
        "{site:?}"
    );
    assert_eq!(get_u64(site, "candidates"), Some(0));
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert_eq!(get_u64(&rows(site, "refutations")[0], "rung"), Some(0));
    assert_eq!(rows(report(&run.summary), "pins").len(), 1);
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("base_verified"));
    assert!(fs::read(run.root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp513_staying_stringized_argument_with_refused_spelling_gets_no_offer() {
    // KnownBits stays in legacy::a (policy stay) while test() moves to acme::a.
    // Because `inline namespace b { namespace a {} }` makes `::legacy::a`
    // ambiguous to nominal namespace-path lookup, spell_reference refuses
    // Proposal::Spell { side: Side::S, view: legacy::a }. Only moving subjects
    // (`Side::M`) may receive a T1 stringized-argument offer: `Side::S` must
    // get candidates 0 and no rung-1 refutation (killing the claims.rs:1032
    // mutant `argument_offer(tier, side)` -> `argument_offer(tier, Side::M)`).
    let root = test_root("wp513-staying-side-s");
    let dir = root.join("rounds");
    let src = format!(
        "void fail(const char *);\n\
         {EXPECT}\
         namespace legacy {{\n\
           namespace a {{ struct KnownBits {{ static int shl(int a,int b){{return a+b;}} }}; }}\n\
           inline namespace b {{ namespace a {{}} }}\n\
         }}\n\
         namespace legacy::a {{ inline void test(){{ EXPECT_EQ(KnownBits::shl(1,2), 2); }} }}\n"
    );
    let summary = run_configured(
        &root,
        "6",
        &src,
        "stay legacy::a::KnownBits\n",
        &[],
        &["--site-ladders", "--rounds-dir", dir.to_str().unwrap()],
        |_| {},
    );
    let pass = &rows(report(&summary), "blame")[0];
    let round = get_u64(pass, "verify_round").unwrap();
    let first =
        json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap()).unwrap();
    let sites: Vec<_> = rows(first.get("site_ladders").unwrap(), "sites")
        .iter()
        .filter(|s| rows(s, "classes").iter().any(|c| c.as_str() == Some("stringized")))
        .collect();
    let [site] = sites[..] else { panic!("expected one stringized site: {first:?}") };
    assert_eq!(get_u64(site, "candidates"), Some(0), "{site:?}");
    assert_eq!(get_u64(site, "rung"), Some(0), "{site:?}");
    assert!(
        !rows(site, "refutations").iter().any(|r| get_u64(r, "rung") == Some(1)),
        "staying Side::S argument must never be tried or refuted at rung 1: {site:?}"
    );
    let ladder = report(&summary);
    for s in rows(ladder, "sites") {
        if s.get("lo") == site.get("lo") && s.get("path") == site.get("path") {
            assert_eq!(get_u64(s, "candidates"), Some(0), "{s:?}");
            assert!(
                !rows(s, "refutations").iter().any(|r| get_u64(r, "rung") == Some(1)),
                "staying Side::S argument must never be refuted at rung 1: {s:?}"
            );
        }
    }
}
