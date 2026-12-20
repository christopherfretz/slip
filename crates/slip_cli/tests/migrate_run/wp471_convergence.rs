//! Refused P0 spellings are proposals. Compare each post-image binding.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn check(tag: &str, class: &str, source: &str, files: &[(&str, &str)], wrong: bool, text: &str) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "10", source, "", files, &["--site-ladders"]);
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{result:?}");
    let site = rows(result, "sites")
        .iter()
        .find(|s| rows(s, "classes").iter().any(|v| v.as_str() == Some(class)))
        .unwrap();
    assert_eq!(get_str(site, "comparison"), Some("confirmed"));
    assert_eq!(get_u64(site, "rung"), Some(if wrong { 2 } else { 1 }));
    assert_eq!(rows(site, "refutations").len(), usize::from(wrong));
    if wrong {
        assert_eq!(get_u64(&rows(site, "refutations")[0], "rung"), Some(1));
        assert_eq!(get_u64(&rows(result, "blame")[0], "sites_refuted"), Some(1));
    }
    assert!(rows(result, "pins").is_empty());
    assert!(result.get("no_candidate_by_class").unwrap().get(class).is_none());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains(text), "{patch}");
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}

#[test]
fn wp471_refused_dependent_call_and_local_alias() {
    // The first candidate in the twin compiles and returns five.
    for wrong in [false, true] {
        let alias = if wrong { "using acme=Other;" } else { "" };
        let source = format!(
            "namespace legacy {{ template<class T> int pick(T a) {{return a;}} }}
struct Other {{ template<class T> static int pick(T) {{return 5;}} }};
template<class T> int call(T a) {{ {alias} return legacy::pick(a); }}
int main(){{return call(0);}}
"
        );
        check(
            if wrong { "wp471-alias" } else { "wp471-pick" },
            "spell_rejected",
            &source,
            &[],
            wrong,
            if wrong { "return ::acme::pick(a)" } else { "return acme::pick(a)" },
        );
    }
}

const FILES: [(&str, &str); 2] = [
    (
        "dep/ro.h",
        "namespace legacy {
namespace sys { namespace inner { inline int stays() {return 2;} } }
namespace yaml { inline int stay_yaml(){return 1;} }
}
",
    ),
    (
        "api.h",
        "#include \"dep/ro.h\"
namespace legacy {
namespace sys { namespace inner {} }
namespace yaml { struct IO { void set(int x); }; }
}
",
    ),
];

#[test]
fn wp471_refused_member_declarator_and_competing_io() {
    for wrong in [false, true] {
        let competitor = if wrong {
            "namespace bad { namespace acme { namespace yaml { struct IO {void set(int);}; } } }
using namespace bad;"
        } else {
            ""
        };
        let source = format!(
            "#include \"api.h\"
using namespace legacy;
using namespace sys::inner;
{competitor}
void yaml::IO::set(int x) {{ (void)x; }}
"
        );
        check(
            if wrong { "wp471-other-io" } else { "wp471-io" },
            "declarator_placement_unknown",
            &source,
            &FILES,
            wrong,
            if wrong { "void ::acme::yaml::IO::set" } else { "void acme::yaml::IO::set" },
        );
    }
}

#[test]
fn wp471_valid_declarator_for_a_different_class_is_refuted() {
    // The name after preprocessing is valid and defines other::yaml::IO::set.
    // Both qualified spellings would silently change the class.
    let root = test_root("wp471-macro-io");
    let source = "#include \"api.h\"
using namespace legacy;
using namespace sys::inner;
namespace other { namespace yaml { struct IO {void set(int);}; } }
#define acme other
void yaml::IO::set(int x) { (void)x; }
";
    let summary = run_with_options(&root, "10", source, "", &FILES, &["--site-ladders"]);
    let result = report(&summary);
    let site = rows(result, "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(source.find("yaml::IO").unwrap() as u64))
        .unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(&rows(site, "refutations")[0], "reason"), Some("binding"));
    assert_eq!(get_str(site, "comparison"), Some("confirmed"));
    assert_eq!(get_u64(site, "rung"), Some(0));
    let pass = &rows(result, "blame")[0];
    assert_eq!(get_u64(pass, "units_refuted"), Some(1));
    assert_eq!(get_u64(pass.get("pins_by_repair").unwrap(), "hard_pin"), Some(1));
    assert_eq!(get_u64(pass.get("repairs").unwrap(), "hard_pin"), Some(1));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+void "), "{patch}");
    wp343_compile_image(
        "wp471-macro-io",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}
