//! Repair a real refused spelling only after both writes and the original fail.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn repair(tag: &str, source: &str, policy: &str, name: &str, kinds: &[&str]) -> (Value, String) {
    repair_after(2, tag, source, policy, name, kinds)
}

/// [`repair`] of a site that offers `written` spellings, each refuted before the
/// name as written is.
fn repair_after(
    written: usize,
    tag: &str,
    source: &str,
    policy: &str,
    name: &str,
    kinds: &[&str],
) -> (Value, String) {
    let root = test_root(tag);
    let flags = if kinds == ["co_location"] {
        &["--site-ladders", "--no-old-spelling-aliases"][..]
    } else {
        &["--site-ladders"]
    };
    let summary = run_with_options(&root, "10", source, policy, &[], flags);
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{result:?}");
    assert!(rows(&summary, "frozen_observers").is_empty());
    let lo = source.find(name).unwrap() as u64;
    let site = rows(result, "sites").iter().find(|s| get_u64(s, "lo") == Some(lo)).unwrap();
    if kinds.last() == Some(&"co_location") {
        // After the pinned family is replanned, the original is the
        // only spelling. Both failed candidates belong to the first map.
        let [step] = rows(result, "replans") else { panic!("{result:?}") };
        let [pin] = rows(result, "pins") else { panic!("{result:?}") };
        assert_eq!(step.get("verify_round"), pin.get("verify_round"));
        assert_eq!(rows(step, "pins"), std::slice::from_ref(pin.get("key").unwrap()));
        assert_eq!(get_u64(step.get("counts").unwrap(), "spell_rejected"), Some(1));
        assert_eq!(rows(pin, "classes"), [Value::Str("spell_rejected".into())]);
        assert_eq!(rows(site, "classes"), [Value::Str("unedited".into())]);
        assert_eq!(get_u64(site, "candidates"), Some(0));
        // The original lookup failed too. It works only after the family
        // is held. An unedited site on the new map is not a retraction.
        let [failure] = rows(&rows(result, "blame")[written], "refutations") else {
            panic!("{result:?}")
        };
        assert_eq!(get_str(failure, "reason"), Some("diagnostic"));
        assert_eq!(get_str(failure, "blame"), Some("unedited"));
        for field in ["path", "lo", "hi", "slot"] {
            assert_eq!(pin.get(field), site.get(field));
            assert_eq!(failure.get("target").unwrap().get(field), site.get(field));
        }
    } else {
        assert_eq!(rows(site, "classes"), [Value::Str("spell_rejected".into())]);
        assert_eq!(get_u64(site, "candidates"), Some(written as u64));
    }
    assert_eq!(get_str(site, "comparison"), Some("confirmed"));
    assert_eq!(get_u64(site, "rung"), Some(0));
    let failures = rows(site, "refutations");
    assert_eq!(failures.len(), written + kinds.len());
    let blame = rows(result, "blame");
    for (i, failure) in failures.iter().enumerate() {
        assert_eq!(get_u64(failure, "rung"), Some(if i < written { i as u64 + 1 } else { 0 }));
        assert_eq!(failure.get("verify_round"), blame[i].get("verify_round"));
    }
    let repairs = rows(result, "repairs");
    assert_eq!(repairs.len(), kinds.len());
    for (i, (attempt, &kind)) in repairs.iter().zip(kinds).enumerate() {
        assert_eq!(get_str(attempt, "kind"), Some(kind));
        assert_eq!(attempt.get("lo"), site.get("lo"));
        assert_eq!(attempt.get("hi"), site.get("hi"));
        assert_eq!(attempt.get("verify_round"), failures[written + i].get("verify_round"));
    }
    let [pin] = rows(result, "pins") else { panic!("{result:?}") };
    let last = repairs.last().unwrap();
    if kinds.last() != Some(&"co_location") {
        assert_eq!(pin.get("classes"), site.get("classes"));
    }
    assert_eq!(pin.get("repair"), last.get("kind"));
    assert_eq!(pin.get("verify_round"), last.get("verify_round"));
    assert_eq!(rows(last, "keys"), std::slice::from_ref(pin.get("key").unwrap()));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let (src, vfs) = (root.join("src"), root.join("vfs.json"));
    wp343_compile_image(tag, &src, &vfs, &["m.cpp"], &patch);
    let [before, after] = [None, Some(vfs.as_path())]
        .map(|vfs| clang_runs_fixture(&src.join("m.cpp"), &root.join("program"), vfs));
    assert_eq!(before, after, "{tag}: the program's result\n{patch}");
    if kinds.last() == Some(&"co_location") {
        wp463_ladders::wp489_stepback::pre_pinned_twin(&root, "10", source, &[], policy, &summary);
    }
    (summary, patch)
}

#[test]
fn wp471_wraps_only_the_recursive_template_at_a_refused_call() {
    // The macro redirects both generated qualifications. The recursive call
    // needs pick back in legacy, while the sibling can still move.
    let source = "namespace missing {}
namespace legacy {
template<class T> int pick(T t) {
#define acme missing
return t ? legacy::pick(t-1) : 0;
#undef acme
}
int other(){return 5;}
}
int main(){return legacy::other()-5;}
";
    let (_, patch) = repair("wp471-wrap", source, "", "legacy::pick", &["wrap"]);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("namespace legacy { template<class T> int pick"));
    assert!(words.contains("} namespace acme {"));
    assert!(patch.contains("return acme::other()-5"));
}

#[test]
fn wp471_refused_call_wraps_both_declarations_around_an_independent_mover() {
    // The refused call forces a single repair for both writers of pick.
    // Each needs a separate cut on its own side of other.
    let source = "namespace missing {}
namespace legacy {
template<class T> int pick(T t); int other(){return 5;} template<class T> int pick(T t) {
#define acme missing
return t ? legacy::pick(t-1) : 0;
#undef acme
}
}
int main(){return legacy::other()-5;}
";
    let (_, patch) = repair("wp471-separated", source, "", "legacy::pick", &["wrap"]);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(
        words.matches("} namespace legacy { template<class T> int pick").count(),
        2,
        "{patch}"
    );
    assert!(
        words.contains("} namespace acme { int other(){return 5;} } namespace legacy {"),
        "{patch}"
    );
    assert!(patch.contains("return acme::other()-5"), "{patch}");
}

#[test]
fn wp471_refuted_forwarder_falls_through_to_co_location() {
    // Parentheses suppress ADL, and the name has no spelling to offer: Kiln
    // gives a dependent name no owner (WP-567). Importing the moved template
    // restores lookup, but brings a better `acme::f` too, and the judge
    // refutes the call it changes.
    for (tag, other, main) in [
        (
            "wp471-forwarder",
            "inline int f(int) { return 9; }",
            "int main() { return legacy::call(3) - legacy::unrelated(); }",
        ),
        (
            "wp471-forwarder-template",
            "template<class T> int f(T *) { return 9; }",
            "int main() { int v = 0; return legacy::call(&v) - legacy::unrelated(); }",
        ),
    ] {
        let source = format!(
            "namespace acme {{ {other} }}
namespace legacy {{ template<class T> int f(T x){{return 4;}} }}
namespace legacy {{ template<class T> int call(T x){{return (f)(x);}} }}
namespace legacy {{ int unrelated() {{ return 3; }} }}
{main}
"
        );
        let policy = "stay legacy::call\n";
        let kinds = ["forwarder", "co_location"];
        let (summary, patch) = repair_after(0, tag, &source, policy, "f)(x)", &kinds);
        let result = report(&summary);
        let import = &rows(result, "repairs")[0];
        assert_eq!(get_str(import, "text"), Some(" namespace legacy { using ::acme::f; } "));
        assert_eq!(rows(import, "created").len(), 2);
        assert!(rows(import, "keys").is_empty());
        assert_eq!(get_str(&rows(result, "pins")[0], "reason"), Some("finding"));
        assert!(!patch.contains("using "));
        assert!(patch.contains("- acme::unrelated()"));
    }
}

/// `(f)(x)` finds what the definition sees, in `legacy`. The forwarder gives it
/// the moved template alone, also when `legacy` declares a better overload after
/// it: no such declaration is found by the call, before or after.
#[test]
fn wp471_forwarder_serves_a_dependent_call_without_adl() {
    let forwarded = " namespace legacy { using ::acme::f; } ";
    let class = "namespace legacy { struct A { int v; }; }\n";
    let moved_class = "namespace acme { struct A { int v; }; }";
    for (tag, before, value, later, argument, stays, expected) in [
        ("wp471-forwarded", "", "x", "", "3", "", vec![]),
        (
            "wp471-forwarded-later",
            "",
            "4",
            "inline int f(int) { return 9; }",
            "3",
            "",
            vec!["namespace acme { inline int f(int) { return 9; } }"],
        ),
        (
            "wp471-forwarded-class",
            class,
            "4",
            "inline int f(A) { return 9; }",
            "legacy::A{1}",
            "",
            vec![moved_class, "namespace acme { inline int f(A) { return 9; } }"],
        ),
        (
            "wp471-forwarded-class-stays",
            class,
            "4",
            "inline int f(A) { return 9; }",
            "legacy::A{1}",
            "stay legacy::A\n",
            vec!["namespace acme { inline int f(::legacy::A) { return 9; } }"],
        ),
    ] {
        let later = if later.is_empty() {
            String::new()
        } else {
            format!("namespace legacy {{ {later} }}\n")
        };
        let result = i32::from(value == "4");
        let source = format!(
            "{before}namespace legacy {{ template<class T> int f(T x){{return {value};}} }}
namespace legacy {{ template<class T> int call(T x){{return (f)(x);}} }}
{later}namespace legacy {{ int unrelated() {{ return 3; }} }}
int main() {{ return legacy::call({argument}) - legacy::unrelated(); }}
"
        );
        let root = test_root(tag);
        fs::create_dir_all(&root).unwrap();
        let policy = root.join("policy");
        fs::write(&policy, format!("stay legacy::call\n{stays}")).unwrap();
        let policy = policy.to_str().unwrap();
        let (patch, verified, summary) = wp343_run_image(
            tag,
            &[("dep/none.h", ""), ("m.cpp", &source)],
            &["m.cpp"],
            true,
            None,
            &["--site-ladders", "--judge-rounds", "10", "--policy", policy],
            &|src, vfs| {
                let (main, program) = (src.join("m.cpp"), root.join("program"));
                for vfs in [None, Some(vfs)] {
                    assert_eq!(clang_runs_fixture(&main, &program, vfs), result, "{tag}");
                }
            },
        );
        wp343_verified(tag, &verified, &patch);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
        let ladders = report(&summary);
        let [import] = rows(ladders, "repairs") else { panic!("{tag}: {ladders:?}") };
        assert_eq!(get_str(import, "text"), Some(forwarded), "{tag}");
        assert!(rows(ladders, "pins").is_empty(), "{tag}");
        let added: Vec<_> = patch
            .lines()
            .filter(|l| !l.starts_with("+++"))
            .filter_map(|l| l.strip_prefix('+'))
            .map(str::to_owned)
            .collect();
        let main = format!(
            "int main() {{ return legacy::call({}) - acme::unrelated(); }}",
            if stays.is_empty() { argument.replace("legacy", "acme") } else { argument.into() }
        );
        let mut lines: Vec<String> = expected.into_iter().map(str::to_owned).collect();
        let at = usize::from(lines.first().is_some_and(|l| l == moved_class));
        lines.insert(
            at,
            format!(
                "namespace acme {{ template<class T> int f(T x){{return {value};}} }} {forwarded}"
            ),
        );
        lines.extend(["namespace acme { int unrelated() { return 3; } }".to_owned(), main]);
        assert_eq!(added, lines, "{tag}");
    }
}

#[test]
fn wp471_co_locates_a_split_overload_family_at_the_refused_site() {
    // The later overload is invisible at the call. It supplies a split
    // family for co-location once both redirected spellings fail.
    let source = "namespace missing {}
namespace legacy { template<class T> int pick(T t){return t;} }
namespace legacy { int unrelated() { return 3; } }
template<class T> int use(T x){
#define acme missing
return legacy::pick(x);
#undef acme
}
namespace legacy { int pick(long* x){return 0;} }
int main(){return use(3)-legacy::unrelated();}
";
    let (summary, patch) = repair(
        "wp471-co-location",
        source,
        "stay legacy::pick(long*)\n",
        "legacy::pick",
        &["co_location"],
    );
    let skipped = rows(&rows(report(&summary), "repairs")[0], "skipped");
    assert_eq!(get_str(&skipped[0], "kind"), Some("wrap"));
    assert_eq!(get_str(&skipped[1], "kind"), Some("forwarder"));
    assert!(!patch.contains("+namespace acme { template"));
    assert!(patch.contains("return use(3)-acme::unrelated()"));
}
