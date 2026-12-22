use super::*;

fn migrate(tag: &str, src: &str) -> (Value, String) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "3", src, "", &[], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (summary, patch)
}

/// A tag whose class has in-class members. The wrap covers the whole written
/// class, so its members' text moves back with it. The other member of the
/// opening should still move.
#[test]
fn wp466_wrap_of_a_class_with_members_keeps_the_opening() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int v; int get() const { return v; } }; int other(){return 0;} }
int main(){return legacy::other();}
";
    let (summary, patch) = migrate("wp466-members", src);
    let r = report(&summary);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    let kinds: Vec<_> = rows(r, "repairs").iter().map(|x| get_str(x, "kind")).collect();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(kinds, [Some("wrap")]);
    assert!(words.contains("namespace acme { int other()"), "{words}");
}

fn wrapped(tag: &str, src: &str, runs: usize, nkeys: usize) -> String {
    let root = test_root(tag);
    let summary = run_with_options(&root, "3", src, "", &[], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let repairs = rows(report(&summary), "repairs");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{repairs:?} {patch}");
    let [wrap, diagnostic] = repairs else { panic!("{repairs:?} {patch}") };
    assert_eq!(get_str(diagnostic, "kind"), Some("no_subject"));
    assert!(rows(diagnostic, "keys").is_empty());
    let [skip] = rows(diagnostic, "skipped") else { panic!("{diagnostic:?}") };
    assert_eq!(get_str(skip, "kind"), Some("wrap"));
    assert_eq!(get_str(skip, "reason"), Some("covered_by_same_round_wrap"));
    assert_eq!(get_str(wrap, "kind"), Some("wrap"), "{repairs:?} {patch}");
    assert_eq!(
        patch
            .lines()
            .filter(|s| s.starts_with('+'))
            .map(|s| s.matches("} namespace legacy {").count())
            .sum::<usize>(),
        runs,
        "{patch}"
    );
    assert_eq!(rows(wrap, "keys").len(), nkeys);
    assert!(patch.contains("return acme::other()"), "{patch}");
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    patch.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn wp466_contiguous_definition_shares_the_class_cut() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int S::get() const { return 0; } int other(){return 0;} }
int main(){return legacy::other();}
";
    let words = wrapped("wp466-outofline", src, 1, 1);
    assert!(words.contains("namespace legacy { struct S { int get() const; }; int S::get() const { return 0; } } namespace acme { int other()"), "{words}");
}

#[test]
fn wp466_separated_definition_keeps_the_intervening_mover() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int other(){return 0;} int S::get() const { return 0; } }
int main(){return legacy::other();}
";
    let words = wrapped("wp466-separated", src, 2, 1);
    assert!(
        words.contains("namespace acme { int other(){return 0;} } namespace legacy { int S::get()"),
        "{words}"
    );
}

#[test]
fn wp466_specialisation_shares_the_primary_cut() {
    specialisation("wp466-spec", "template<class T>", "");
}

// The primary's first token comes from a macro, preventing a free wrap cut.
#[test]
fn wp466_specialisation_shares_the_primary_hard_pin() {
    specialisation("wp466-spec-pin", "HEADER", "#define HEADER template<class T>\n");
}

fn specialisation(tag: &str, prefix: &str, macros: &str) {
    let program = "namespace acme { int B; }
namespace legacy { template<class T> struct B { int v; }; template<> struct B<int> { int w; }; int other(){return 0;} }
namespace legacy { int third(){return 0;} }
int main(){ legacy::B<int> b{1}; return legacy::other() + legacy::third() + b.w - 1; }
";
    let src = format!("{macros}{}", program.replace("template<class T>", prefix));
    let root = test_root(tag);
    let summary = run_with_options(&root, "3", &src, "", &[], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(summary.get("stayer_census").unwrap(), "movers"), Some(2));
    let unit = if macros.is_empty() {
        let [wrap, diagnostic] = rows(result, "repairs") else { panic!("{result:?}") };
        assert_eq!(get_str(wrap, "kind"), Some("wrap"));
        assert_eq!(get_str(diagnostic, "kind"), Some("no_subject"));
        assert!(rows(diagnostic, "keys").is_empty());
        let [skip] = rows(diagnostic, "skipped") else { panic!("{diagnostic:?}") };
        assert_eq!(get_str(skip, "kind"), Some("wrap"));
        assert_eq!(get_str(skip, "reason"), Some("covered_by_same_round_wrap"));
        assert!(rows(result, "replans").is_empty());
        wrap
    } else {
        let [pin] = rows(result, "repairs") else { panic!("{result:?}") };
        assert_eq!(get_str(pin, "kind"), Some("hard_pin"));
        assert!(rows(pin, "keys").contains(pin.get("target").unwrap()));
        let [step] = rows(result, "replans") else { panic!("{result:?}") };
        assert_eq!(rows(step, "pins"), rows(pin, "keys"));
        assert_eq!(step.get("verify_round"), pin.get("verify_round"));
        pin
    };
    let lo = src.find("B<int>").unwrap() as u64;
    let site = rows(result.get("ledger").unwrap(), "refuted")
        .iter()
        .find(|r| get_u64(r.get("site").unwrap(), "lo") == Some(lo))
        .unwrap();
    assert_eq!(get_str(site, "quality"), Some("follow"));
    assert_eq!(rows(unit, "keys").len(), 2);
    let pins = rows(result, "pins");
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[0].get("element"), pins[1].get("element"));
    assert!(pins.iter().any(|p| get_str(p, "edge") == Some("primary_specialization")));
    assert!(pins.iter().all(|p| rows(unit, "keys").contains(p.get("key").unwrap())));
    assert_eq!(site.get("verify_round"), unit.get("verify_round"));
    assert_eq!(rows(result, "blame").len(), 2);
    assert!(rows(&rows(result, "blame")[1], "refutations").is_empty());
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(words.matches("} namespace legacy {").count(), 1);
    assert!(patch.contains("return acme::other() + acme::third()"), "{patch}");
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    let cut = "namespace legacy { template<class T> struct B { int v; }; template<> struct B<int> { int w; }; } namespace acme { int other()";
    assert!(words.contains(&cut.replace("template<class T>", prefix)), "{words}");
}

/// With the unrelated declaration in a separate opening, it moves whether
/// the class can be wrapped or has to stay by a hard pin.
#[test]
fn wp466_wrap_never_strands_an_independent_opening() {
    for inline in [true, false] {
        let src = if inline {
            "namespace acme { using S=int; }
namespace legacy { struct S { int get() const { return 0; } }; }
namespace legacy { int other(){return 0;} }
int main(){return legacy::other();}
"
        } else {
            "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int S::get() const { return 0; } }
namespace legacy { int other(){return 0;} }
int main(){return legacy::other();}
"
        };
        let (summary, patch) = migrate(if inline { "wp466-inl" } else { "wp466-ool" }, src);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "inline {inline}");
        assert_eq!(get_str(&rows(report(&summary), "repairs")[0], "kind"), Some("wrap"));
        assert!(patch.contains("return acme::other()"), "inline {inline}: {patch}");
    }
}

/// The intervening function would bind S to int after the two cuts.
/// Refute that trial, undo all four insertions and retry the original tag.
/// An independent opening can still move.
#[test]
fn wp466_refuted_multi_cut_trial() {
    let tag = "wp466-wrong-cut";
    let root = test_root(tag);
    let src = "namespace acme { using S=int; }
namespace legacy { struct S { int get() const; }; int other(){return S{}.get();} int S::get() const { return 0; } }
namespace legacy { int third(){return 0;} }
int main(){return legacy::third();}
";
    let summary = run_with_options(&root, "3", src, "", &[], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let repairs = rows(report(&summary), "repairs");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let [wrap, diagnostic, pin] = repairs else { panic!("{repairs:?}") };
    assert_eq!(get_str(wrap, "kind"), Some("wrap"));
    assert_eq!(get_str(diagnostic, "kind"), Some("no_subject"));
    assert_eq!(get_str(pin, "kind"), Some("hard_pin"));
    assert_eq!(get_u64(pin, "lo"), get_u64(wrap, "lo"));
    assert_eq!(rows(pin, "keys"), rows(wrap, "keys"));
    assert_eq!(get_u64(pin, "verify_round"), get_u64(wrap, "verify_round").map(|n| n + 1));
    // The fresh map separates S from other. Both other and third move.
    let census = summary.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(2));
    assert_eq!(get_u64(census, "stayers"), Some(1));
    assert_eq!(get_u64(census.get("by_rule").unwrap(), "S6:pin"), Some(1));
    assert!(patch.contains("+namespace acme { int third()"));
    let [step] = rows(report(&summary), "replans") else { panic!("{summary:?}") };
    assert_eq!(step.get("verify_round"), pin.get("verify_round"));
    assert_eq!(rows(step, "pins"), rows(pin, "keys"));
    // Replanning with S held keeps its definition and declaration
    // together while moving the intervening function with a repaired use.
    let added = patch.lines().find(|s| s.starts_with("+namespace acme { }")).unwrap();
    assert_eq!(added.matches("} namespace legacy {").count(), 2);
    assert!(added.contains("namespace legacy { struct S { int get() const; }; }"));
    assert!(added.contains("namespace acme { int other(){return ::legacy::S{}.get();} }"));
    assert!(added.contains("namespace legacy { int S::get() const { return 0; } }"));
    let [_, _, last] = rows(report(&summary), "blame") else { panic!("{summary:?}") };
    assert!(rows(last, "refutations").is_empty());
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    wp489_stepback::pre_pinned_maps(&root, "3", src, &[], "", &summary, (2, 2));
}
