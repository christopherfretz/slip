//! Review probes, WP-509 round 2.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const F: &str = "namespace legacy { constexpr int f(int x) { return x+1; } }\n";
const G: &str = "namespace legacy { constexpr int g(int x) { return x+2; } }\n";
const H: &str = "namespace legacy { constexpr int h(int x) { return x+3; } }\n";
const MAIN: &str = "int main() { return legacy::f(1); }\nnamespace legacy { int spare; }\n";

fn qualities(source: &str, summary: &Value) -> Vec<(String, Option<String>, Option<String>, String)> {
    let map = report(summary);
    let first = &rows(map, "blame")[0];
    let ledger = rows(map.get("ledger").unwrap(), "refuted");
    let mut out = Vec::new();
    for e in rows(first, "refutations") {
        let target = e.get("target").unwrap();
        let lo = get_u64(target, "lo");
        let name = lo.map_or("null".to_string(), |lo| source[lo as usize..lo as usize + 9].to_string());
        let entry = ledger.iter().find(|v| {
            v.get("site") == e.get("target") && v.get("verify_round") == first.get("verify_round")
        });
        let quality = entry.and_then(|v| get_str(v, "quality")).map(str::to_string);
        let via = e.get("evidence").and_then(|ev| get_str(ev, "via")).map(str::to_string);
        let firstbit = format!("{:?}", e.get("evidence").and_then(|ev| ev.get("first")));
        out.push((name, quality, via, firstbit));
    }
    out
}

// A later (non-first) diagnostic whose expansion hits two live writes.
// Design B.1: any later diagnostic of a reader is `follow`; a `vote` is a
// binding slot in a reader that parsed. WP-509 spec: helped counts readers
// with a direct vote or FIRST diagnostic at the origin.
#[test]
fn zz_wp509r2_follow_with_two_hits_stays_follow() {
    let source = format!(
        "{F}{G}{H}#define ONE(x) static_assert(((void)(x), sizeof(#x) == 13), \"\")\n\
#define TWO(x,y) static_assert(((void)(x),(void)(y), sizeof(#x) + sizeof(#y) == 26), \"\")\n\
ONE(legacy::f(1));\nTWO(legacy::g(1),legacy::h(1));\n{MAIN}"
    );
    let root = test_root("zz-wp509r2-follow");
    let summary = run_with_options(&root, "6", &source, "", &[], &["--site-ladders"]);
    let q = qualities(&source, &summary);
    eprintln!("ZZ follow-two-hits refutations: {q:?}");
    let map = report(&summary);
    for s in rows(map, "sites") {
        eprintln!("ZZ site {:?}", s);
    }
    for (name, quality, _, _) in &q {
        if name.starts_with("legacy::g") || name.starts_with("legacy::h") {
            assert_eq!(quality.as_deref(), Some("follow"), "{name}: {q:?}");
        }
    }
}

// The literal that changed is fed by a stringization spelled in another
// macro's definition (LEN); the argument write legacy::f(1) does not feed
// any literal. The refutation must not name the argument write.
#[test]
fn zz_wp509r2_body_stringization_is_not_blamed_on_the_argument() {
    let source = format!(
        "{F}{G}#define STR(x) #x\n#define LEN sizeof(STR(legacy::g(1)))\n\
#define CHECK(x) static_assert(((void)(x), LEN == 13), \"\")\n\
CHECK(legacy::f(1));\n{MAIN}"
    );
    let root = test_root("zz-wp509r2-body");
    let summary = run_with_options(&root, "6", &source, "", &[], &["--site-ladders"]);
    let q = qualities(&source, &summary);
    eprintln!("ZZ body-stringization refutations: {q:?}");
    eprintln!("ZZ stop {:?}", get_str(&summary, "stop_reason"));
    let map = report(&summary);
    for s in rows(map, "sites") {
        eprintln!("ZZ site {:?}", s);
    }
    eprintln!("ZZ patch {}", fs::read_to_string(root.join("final.patch")).unwrap_or_default());
    let f_at = source.find("CHECK(legacy::f").unwrap() + 6;
    for e in rows(&rows(map, "blame")[0], "refutations") {
        let lo = e.get("target").and_then(|t| get_u64(t, "lo"));
        assert_ne!(lo, Some(f_at as u64), "argument write blamed: {e:?}");
    }
}
