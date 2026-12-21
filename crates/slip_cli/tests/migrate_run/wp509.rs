//! WP-509. The planner offers the write. The reader judges both copies.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use slip_model::Shard;
use slip_model::verdict::VerdictKind;

const HEADER: &str =
    "namespace legacy { inline int f(int x) { return x+1; } }\nvoid fail(const char *);\n";
const ACCEPT: &str = "#include \"foo.h\"\nvoid test(){ EXPECT_EQ(legacy::f(1), 2); }\n";
const PASTE: &str = "#include \"foo.h\"\nnamespace legacy {int spare;}\n";
const STRICT: &str = r"#define STR_(x) #x
#define STR(x) STR_(x)
#ifdef PASTE
#define EXPECT_EQ(x,y) ((x)(1)==(y)?(void)0:fail(STR(x ## _n)))
#else
#define EXPECT_EQ(x,y) ((x)(1)==(y)?(void)0:fail(#x))
#endif
static void test(){ EXPECT_EQ(legacy::f, 2); }
";

#[test]
fn wp509_expect_eq_judges_the_write_and_records_one_changed_string() {
    let root = test_root("wp509-expect-eq");
    let header = format!("{HEADER}#define EXPECT_EQ(x,y) ((x)==(y)?(void)0:fail(#x))\n");
    let summary =
        run_with_options(&root, "4", ACCEPT, "", &[("foo.h", &header)], &["--site-ladders"]);
    let ladder = report(&summary);
    assert!(rows(ladder, "pins").is_empty(), "{ladder:?}");
    let [pass] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("EXPECT_EQ(acme::f(1), 2)"), "{patch}");
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let id = |row: &Value, field| Digest::from_hex(get_str(row, field).unwrap()).unwrap();
    let raw = store
        .read_shard(
            &id(&summary, "plan"),
            Phase::Verify,
            get_u64(pass, "verify_round").unwrap(),
            &id(&rows(&summary, "units")[0], "observer"),
        )
        .unwrap()
        .unwrap();
    let shard = Shard::from_bytes(&raw).unwrap();
    assert!(shard.verdict.unwrap().kind == VerdictKind::Verified || shard.by_outcome.is_some());
    assert_eq!(shard.relaxed.iter().flatten().map(|pair| pair.strings).sum::<u64>(), 1);
}

#[test]
fn wp509_pasted_argument_is_refuted_at_the_write() {
    let root = test_root("wp509-strict");
    // The pasting reader alone has no proposal. The plain reader offers
    // one at these same bytes, so the paste must reject a real write.
    let header = format!("{HEADER}{STRICT}");
    let dir = root.join("rounds");
    let summary = run_with_options(
        &root,
        "6",
        PASTE,
        "",
        &[("foo.h", &header), ("b.cpp", "#define PASTE\n#include \"foo.h\"\n")],
        &["--site-ladders", "--rounds-dir", dir.to_str().unwrap()],
    );
    let ladder = report(&summary);
    let at = header.find("legacy::f").unwrap() as u64;
    let call = rows(ladder, "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(at) && get_str(s, "path").unwrap().ends_with("/foo.h"))
        .unwrap();
    assert_eq!(get_u64(call, "rung"), Some(0));
    assert_eq!(get_u64(&rows(call, "refutations")[0], "rung"), Some(1));
    assert!(!fs::read_to_string(root.join("final.patch")).unwrap().contains("EXPECT_EQ(acme::f"));
    let passes = rows(ladder, "blame");
    assert!(passes.len() >= 2);
    for (i, pass) in passes.iter().enumerate() {
        let round = get_u64(pass, "verify_round").unwrap();
        let doc = json::parse(&fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap())
            .unwrap();
        assert_eq!(get_u64(&doc, "verify_round"), Some(round));
        assert_eq!(rows(doc.get("site_ladders").unwrap(), "blame"), &passes[..=i]);
    }
}
