//! WP-513. Exercise the first map. A replan can hide the refusal by
//! leaving the declaration in place, at which point the old spelling works.
use super::wp438_judge::run_with_options;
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
        let summary = run_with_options(
            &root,
            "6",
            main,
            "",
            &files,
            &["--site-ladders", "--rounds-dir", dir.to_str().unwrap()],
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
