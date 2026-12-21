//! Review probes for WP-509: stringized writes whose literal is read at compile time.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const CONSTEXPR: &str = r"namespace legacy { constexpr int f(int x) { return x+1; } }
constexpr int len(const char* s) { int n = 0; while (s[n]) ++n; return n; }
#define CHECK(x) ((void)(x), len(#x))
template<int N> struct Pick { static int v() { return N; } };
int main() { return Pick<(CHECK(legacy::f(1)))>::v(); }
namespace legacy { int spare; }
";

const SIZED: &str = r#"namespace legacy { constexpr int f(int x) { return x+1; } }
#define CHECK(x) static_assert(((void)(x), sizeof(#x) == 13), "")
CHECK(legacy::f(1));
int main() { return legacy::f(1); }
namespace legacy { int spare; }
"#;

fn show(root: &Path, summary: &Value, tag: &str) -> String {
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    eprintln!("== {tag} summary verdicts: {:?}", rows(summary, "units").iter().map(|u| (get_str(u, "verdict"), get_str(u, "main_path"))).collect::<Vec<_>>());
    eprintln!("== {tag} patch:\n{patch}");
    patch
}

#[test]
fn zz_wp509_constexpr_decayed_literal_with_ladders() {
    let root = test_root("zz-wp509-constexpr-on");
    let summary = run_with_options(&root, "6", CONSTEXPR, "", &[], &["--site-ladders"]);
    let ladder = report(&summary);
    eprintln!("== ladder sites {:?}", rows(ladder, "sites"));
    eprintln!("== ladder blame {:?}", rows(ladder, "blame"));
    let patch = show(&root, &summary, "on");
    // The literal's length is a template argument: renaming changes Pick<N>.
    assert!(!patch.contains("CHECK(acme::f(1))"), "compile-time result changed and was published");
}

#[test]
fn zz_wp509_constexpr_decayed_literal_ordinary() {
    let root = test_root("zz-wp509-constexpr-off");
    let summary = run_with_options(&root, "6", CONSTEXPR, "", &[], &[]);
    let patch = show(&root, &summary, "off");
    assert!(!patch.contains("CHECK(acme::f(1))"), "compile-time result changed and was published");
}

#[test]
fn zz_wp509_sized_literal_is_refuted_at_the_write() {
    let root = test_root("zz-wp509-sized");
    let summary = run_with_options(&root, "6", SIZED, "", &[], &["--site-ladders"]);
    let ladder = report(&summary);
    let patch = show(&root, &summary, "sized");
    eprintln!("== sized sites {:?}", rows(ladder, "sites"));
    assert!(!patch.contains("CHECK(acme::f(1))"), "{patch}");
    let at = SIZED.find("legacy::f(1));").unwrap() as u64;
    let site = rows(ladder, "sites").iter().find(|s| get_u64(s, "lo") == Some(at)).expect("site at the stringized argument");
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert!(rows(site, "refutations").iter().any(|r| get_u64(r, "rung") == Some(1)), "no refutation at the write: {site:?}");
}
