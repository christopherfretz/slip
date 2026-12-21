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
        &["--site-ladders", "--no-old-spelling-aliases", "--rounds-dir", dir.to_str().unwrap()],
    );
    let ladder = report(&summary);
    let at = header.find("legacy::f").unwrap() as u64;
    let call = rows(ladder, "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(at) && get_str(s, "path").unwrap().ends_with("/foo.h"))
        .unwrap();
    assert_eq!(get_u64(call, "rung"), Some(0));
    assert_eq!(get_u64(&rows(call, "refutations")[0], "rung"), Some(1));
    let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
    assert_eq!(get_u64(pin.get("origin").unwrap(), "lo"), Some(at));
    assert_eq!(pin.get("direct"), Some(&Value::Bool(true)));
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

const PASTED_CALL: &str = "#define DISCARD(...)\n#define XX(x) (#x, DISCARD(prefix_ ## x) x)\n";

#[test]
fn wp509_first_and_follow_pin_chains_keep_emission_order_and_closure_edges() {
    let root = test_root("wp509-causes");
    let source = format!(
        "namespace legacy {{ template<class T> struct Box {{}}; }}\n\
         namespace legacy {{ template<> struct Box<int> {{}}; }}\n\
         namespace legacy {{ int another() {{return 1;}} }}\n\
         {PASTED_CALL}#define XX_TYPE(x) DISCARD(prefix_ ## x) x\n\
         int main(){{return sizeof(XX_TYPE(legacy::Box<long>)) + XX(legacy::another());}}\n\
         namespace legacy {{ int spare; }}\n"
    );
    let summary = run_with_options(
        &root,
        "4",
        &source,
        "",
        &[],
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    let ladder = report(&summary);
    let pins = rows(ladder, "pins");
    assert_eq!(pins.len(), 3, "{ladder:?}");
    let at = |name| source.find(name).unwrap() as u64;
    let first = at("legacy::Box");
    let follow = at("legacy::another");
    let origin = |pin: &Value| get_u64(pin.get("origin").unwrap(), "lo").unwrap();
    let direct = pins
        .iter()
        .find(|p| origin(p) == first && p.get("direct") == Some(&Value::Bool(true)))
        .unwrap();
    let closure = pins.iter().find(|p| p.get("direct") == Some(&Value::Bool(false))).unwrap();
    assert_eq!(closure.get("via"), direct.get("key"));
    assert_eq!(closure.get("origin"), direct.get("origin"));
    assert_eq!(closure.get("element"), direct.get("element"));
    assert_eq!(get_str(closure, "edge"), Some("primary_specialization"));
    let ledger = ladder.get("ledger").unwrap();
    for pin in pins {
        let root = origin(pin) == first;
        assert!(root || origin(pin) == follow);
        assert_eq!(pin.get("first_diagnostic"), Some(&Value::Bool(true)));
        let pass = &rows(ladder, "blame")[usize::from(!root)];
        assert_eq!(pin.get("verify_round"), pass.get("verify_round"));
        let element = &rows(ladder, "elements")[get_u64(pin, "element").unwrap() as usize];
        assert_eq!(element.get("origin"), pin.get("origin"));
        assert_eq!(get_str(element, "kind"), Some("hard_pin"));
        assert!(rows(element, "keys").contains(pin.get("key").unwrap()));
        assert_eq!(get_u64(element, "helped"), Some(1));
        let skipped = rows(element, "skipped");
        assert_eq!(skipped.len(), 4);
        for (row, kind) in
            skipped.iter().zip(["wrap", "forwarder", "old_spelling_alias", "co_location"])
        {
            assert_eq!(get_str(row, "kind"), Some(kind));
            assert!(!get_str(row, "reason").unwrap().is_empty());
        }
        let entry =
            rows(ledger, "refuted").iter().find(|r| r.get("site") == pin.get("origin")).unwrap();
        assert_eq!(get_str(entry, "quality"), Some("root"));
    }
}

#[test]
fn wp509_pin_harms_a_previously_accepted_reader_through_its_first_diagnostic() {
    let root = test_root("wp509-harmed");
    let header = format!("namespace legacy {{ inline int f() {{ return 1; }} }}\n{PASTED_CALL}");
    let source = "#include \"foo.h\"\nnamespace legacy { int spare; }\nint main(){return XX(legacy::f());}\n";
    let other = "#include \"foo.h\"\nnamespace legacy { int g(){return XX(f());} }\n";
    let summary = run_with_options(
        &root,
        "6",
        source,
        "",
        &[("foo.h", &header), ("b.cpp", other)],
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    let ladder = report(&summary);
    let reader = rows(&summary, "units")
        .iter()
        .find(|u| get_str(u, "main_path").unwrap().ends_with("/b.cpp"))
        .unwrap()
        .get("observer")
        .unwrap();
    let passes = rows(ladder, "blame");
    assert!(rows(&passes[0], "newly_rejected").is_empty());
    let [new] = rows(&passes[1], "newly_rejected") else { panic!("{ladder:?}") };
    assert_eq!(new.get("reader"), Some(reader));
    assert_eq!(get_u64(new.get("first").unwrap(), "lo"), Some(other.find("f()").unwrap() as u64));
    let elements = rows(ladder, "elements");
    assert_eq!(rows(new, "elements"), std::slice::from_ref(elements[0].get("id").unwrap()));
    assert_eq!(get_u64(&elements[0], "helped"), Some(1));
    assert_eq!(get_u64(&elements[0], "harmed"), Some(1));
    assert_eq!(rows(&elements[0], "harmed_readers"), std::slice::from_ref(reader));
    assert_eq!(get_u64(&elements[1], "generation"), Some(1));
    assert_eq!(elements[1].get("cause"), elements[0].get("id"));
}

#[test]
fn wp509_stopped_after_first_judgment_has_a_complete_checkpoint() {
    use std::time::{Duration, Instant};
    let root = test_root("wp509-interrupted");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("m.cpp"), PASTE).unwrap();
    fs::write(src.join("foo.h"), format!("{HEADER}{STRICT}")).unwrap();
    fs::write(src.join("b.cpp"), "#define PASTE\n#include \"foo.h\"\n").unwrap();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "b.cpp"]);
    let dir = root.join("rounds");
    let summary = root.join("summary.json");
    let mut child = proc::program(slip_bin())
        .env("SLIP_HARNESS", "1")
        .args([
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "-j",
            "1",
            "--site-ladders",
            "--judge-rounds",
            "6",
            "--db",
        ])
        .arg(db)
        .arg("--owned")
        .arg(&src)
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(&summary)
        .arg("--rounds-dir")
        .arg(&dir)
        .spawn()
        .unwrap();
    let path = dir.join(format!("site-ladders-{}.json", 1_u64 << 63));
    let start = Instant::now();
    while !path.is_file()
        && child.try_wait().unwrap().is_none()
        && start.elapsed() < Duration::from_mins(1)
    {
        std::thread::sleep(Duration::from_millis(2));
    }
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success() && !summary.exists(), "{status:?}");
    let doc = json::parse(&fs::read(path).unwrap()).unwrap();
    let [pass] = rows(doc.get("site_ladders").unwrap(), "blame") else { panic!("{doc:?}") };
    assert_eq!(pass.get("verify_round"), doc.get("verify_round"));
    assert_eq!(get_u64(pass, "sites_refuted"), Some(1));
    assert_eq!(get_str(&rows(pass, "refutations")[0], "blame"), Some("edited"));
}
