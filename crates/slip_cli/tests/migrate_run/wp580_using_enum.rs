//! WP-580 (`spec/landed/migrate/WP-580.md`): `using enum E;` is the
//! declaration that holds the enumerators it introduces, as a using-declaration
//! holds its names. A name found through it is respelled, and no pin names one
//! of its shadows, which no members fact records as a unit.
use super::*;

/// The ordinary run, and the run whose sites are judged by ladders.
const MODES: [(&str, &[&str]); 2] =
    [("ordinary", &[]), ("ladders", &["--site-ladders", "--judge-rounds", "10"])];
const APART: &str = "// apart\n// apart\n";

struct Ran {
    patch: String,
    report: Value,
    summary: Value,
}

impl Ran {
    /// The lines the patch adds.
    fn added(&self) -> Vec<&str> {
        self.patch
            .lines()
            .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
            .map(|l| &l[1..])
            .collect()
    }

    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// The first round's sites refused for `reason`.
    fn refused(&self, reason: &str) -> Option<u64> {
        let rounds = get_field(&self.summary, "rounds").and_then(Value::as_array).unwrap();
        get_u64(get_field(&rounds[0], "sites_by_reason").unwrap(), reason)
    }

    fn pins_added(&self) -> u64 {
        let rounds = get_field(&self.summary, "rounds").and_then(Value::as_array).unwrap();
        rounds.iter().filter_map(|r| get_u64(r, "pins_added")).sum()
    }

    /// The names verify finds still in the old root, though no kept list has them.
    fn stale(&self) -> Vec<&str> {
        let agreement = get_field(&self.report, "agreement").unwrap();
        let stale = get_field(agreement, "stale").and_then(Value::as_array).unwrap();
        stale
            .iter()
            .flat_map(|s| get_field(s, "entities").and_then(Value::as_array).unwrap())
            .map(|e| get_str(e, "name").unwrap())
            .collect()
    }
}

/// `declarations`, then a `main` that returns the value of `result`, which is 4.
/// The run ends with exit 0, Clang links the program before and after the edit,
/// and both programs return 4.
fn ran(tag: &str, mode: &[&str], declarations: &str, result: &str, policy: &str) -> Ran {
    let source = format!("{declarations}\nint main() {{ return static_cast<int>({result}); }}\n");
    let policies = test_root(&format!("wp580-policy-{tag}"));
    let policy_file = policies.join("policy");
    fs::write(&policy_file, policy).unwrap();
    let mut options = vec!["--policy", policy_file.to_str().unwrap()];
    options.extend(mode);
    let (patch, report, summary) = wp343_run_image(
        &format!("wp580-{tag}"),
        &[("a.cpp", &source)],
        &["a.cpp"],
        false,
        None,
        &options,
        &|src, vfs| {
            let (main, program) = (src.join("a.cpp"), src.join("program"));
            assert_eq!(clang_runs_fixture(&main, &program, None), 4, "{tag}: before");
            let image = vfs.exists().then_some(vfs);
            assert_eq!(clang_runs_fixture(&main, &program, image), 4, "{tag}: after");
        },
    );
    Ran { patch, report, summary }
}

/// [`ran`] in both modes: no site is refused, verify accepts the image, and the
/// patch adds each line of `added`.
fn moves(tag: &str, declarations: &str, result: &str, policy: &str, added: &[&str]) {
    for (mode, options) in MODES {
        let tag = format!("{tag}-{mode}");
        let run = ran(&tag, options, declarations, result, policy);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {}", run.patch);
        assert_eq!(run.pins_added(), 0, "{tag}: {:?}", run.summary);
        wp343_verified(&tag, &run.report, &run.patch);
        for line in added {
            assert!(run.added().contains(line), "{tag}: no `{line}`:\n{}", run.patch);
        }
    }
}

const NAMED: &str = "int main() { return static_cast<int>(acme::a); }";

#[test]
fn wp580_a_name_found_through_a_using_enum_is_respelled() {
    let both = "namespace acme { enum class E { a = 4 }; using enum E; }";
    moves("named", &both.replace("acme", "legacy"), "legacy::a", "", &[both, NAMED]);
    // An unscoped enumeration of another namespace, named relatively.
    let nested = "namespace acme { namespace in { enum E { a = 4 }; } using enum in::E; }";
    moves("unscoped", &nested.replace("acme", "legacy"), "legacy::a", "", &[nested, NAMED]);
    // The enumeration through an alias, and an enumeration of a class.
    let alias = "namespace acme { enum class E { a = 4 }; using A = E; using enum A; }";
    moves("alias", &alias.replace("acme", "legacy"), "legacy::a", "", &[alias, NAMED]);
    let member = "namespace acme { struct S { enum class E { a = 4 }; }; using enum S::E; }";
    moves("member", &member.replace("acme", "legacy"), "legacy::a", "", &[member, NAMED]);
}

/// The enumeration stays by policy; the namespace part with the declaration moves.
#[test]
fn wp580_the_enumeration_stays_and_the_declaration_moves() {
    let source = format!(
        "namespace legacy {{ enum class E {{ a = 4 }}; }}\n{APART}\
         namespace legacy {{ using enum E; int f() {{ return 0; }} }}"
    );
    moves(
        "enum-stays",
        &source,
        "legacy::a) + legacy::f(",
        "stay legacy::E\n",
        &[
            "namespace acme { using enum ::legacy::E; int f() { return 0; } }",
            "int main() { return static_cast<int>(acme::a) + acme::f(); }",
        ],
    );
}

/// The enumeration moves; the declaration is in a namespace that does not, or in
/// no namespace.
#[test]
fn wp580_the_enumeration_moves_and_the_declaration_stays() {
    let e = "namespace legacy { enum class E { a = 4, b = 5 }; }\n";
    let named = "namespace other { using enum acme::E; }";
    moves("other", &format!("{e}{}", named.replace("acme", "legacy")), "other::a", "", &[named]);
    moves("global", &format!("{e}using enum legacy::E;"), "a", "", &["using enum acme::E;"]);
}

#[test]
fn wp580_a_user_that_stays_names_the_moved_declaration() {
    let source = format!(
        "namespace legacy {{ enum class E {{ a = 4 }}; using enum E; }}\n{APART}\
         namespace legacy {{ int u() {{ return static_cast<int>(a); }} }}"
    );
    moves(
        "user-stays",
        &source,
        "legacy::u()",
        "stay legacy::u\n",
        &["namespace legacy { int u() { return static_cast<int>(::acme::a); } }"],
    );
}

/// At class scope and at block scope the declaration has no shadow in a
/// namespace: only its own name is respelled.
#[test]
fn wp580_a_using_enum_in_a_class_or_a_block() {
    let e = "namespace legacy { enum class E { a = 4 }; }\n";
    let inside = "namespace acme { enum class E { a = 4 }; struct S { using enum E; }; }";
    let use_inside = "int main() { return static_cast<int>(acme::S::a); }";
    let source = inside.replace("acme", "legacy");
    moves("class-in", &source, "legacy::S::a", "", &[inside, use_inside]);
    let outside = "struct T { using enum acme::E; };";
    let source = format!("{e}{}", outside.replace("acme", "legacy"));
    moves("class-out", &source, "T::a", "", &[outside]);
    let inside = "namespace acme { enum class E { a = 4 }; \
                  int f() { using enum E; return static_cast<int>(a); } }";
    moves("block-in", &inside.replace("acme", "legacy"), "legacy::f()", "", &[inside]);
    let outside = "int g() { using enum acme::E; return static_cast<int>(a); }";
    let source = format!("{e}{}", outside.replace("acme", "legacy"));
    moves("block-out", &source, "g()", "", &[outside]);
}

/// One enumerator introduced by a `using enum` and by a using-declaration, in
/// either order, and a using-declaration of the name in the same root.
#[test]
fn wp580_a_name_with_a_using_enum_and_a_using_declaration() {
    for (tag, declarations) in [
        ("both", "using enum E; using E::a;"),
        ("both-reversed", "using E::a; using enum E;"),
        ("chain", "namespace p { using enum E; } using p::a;"),
    ] {
        let line = format!("namespace acme {{ enum class E {{ a = 4 }}; {declarations} }}");
        moves(tag, &line.replace("acme", "legacy"), "legacy::a", "", &[&line, NAMED]);
    }
}

#[test]
fn wp580_the_enumerator_in_other_contexts() {
    for (tag, declaration, result) in [
        ("template", "template <class T> int f(T) { return static_cast<int>(acme::a); }", "f(1)"),
        (
            "case",
            "int f(acme::E e) { switch (e) { case acme::a: return 4; } return 1; }",
            "f(legacy::a)",
        ),
        ("default-argument", "int f(acme::E e = acme::a) { return static_cast<int>(e); }", "f()"),
        ("macro-argument", "int f() { return static_cast<int>(ID(acme::a)); }", "f()"),
        ("macro-body", "#define A ::acme::a", "A"),
    ] {
        let used = declaration.replace("::acme", "legacy").replace("acme", "legacy");
        let source = format!(
            "namespace legacy {{ enum class E {{ a = 4 }}; using enum E; }}\n\
             #define ID(x) x\n{used}"
        );
        moves(tag, &source, result, "", &[declaration]);
    }
}

/// A macro body that is the whole declaration: Kiln certifies the placement of
/// the enumeration's name, as of a using-declarator's.
#[test]
fn wp580_a_using_enum_written_in_a_macro_body_is_respelled() {
    let e = "namespace legacy { namespace in { enum class E { a = 4 }; } }\n";
    let body = "#define D() using enum ::acme::in::E;";
    let written = body.replace("acme", "legacy");
    let source = format!("{e}{written}\nnamespace legacy {{ D() }}");
    moves("body-in", &source, "legacy::a", "", &[body, "namespace acme { D() }", NAMED]);
    let source = format!("{e}{written}\nnamespace other {{ D() }}");
    moves("body-out", &source, "other::a", "", &[body]);
}

/// The declaration names one entity, however many enumerators it introduces: the
/// written name carries that entity's key, which verify checks.
#[test]
fn wp580_the_enumeration_a_using_enum_names_keeps_its_key() {
    let source = "namespace legacy { enum class E { a = 4, b = 5 }; }\n\
                  namespace other { using enum legacy::E; }";
    let run = ran("key", &[], source, "other::a", "");
    wp343_verified("key", &run.report, &run.patch);
    let spellings = get_field(&run.report, "spellings").unwrap();
    assert_eq!(get_u64(spellings, "obligations"), Some(1), "{spellings:?}");
    assert_eq!(get_u64(spellings, "passed"), Some(1), "{spellings:?}");
}

/// The declaration's own name cannot be written (a macro argument), so a name
/// found through it is declined with it. The pins are the declaration's: the
/// enumeration stays, the names through it follow the declaration, and the rest
/// moves. A pin of the shadow `legacy::a` stopped the run (`unit_unknown`).
#[test]
fn wp580_a_name_is_declined_with_its_using_enum() {
    let id = "#define ID(x) x\n";
    let inside = format!(
        "{id}namespace legacy {{ namespace in {{ enum class E {{ a = 4 }}; }} }}\n{APART}\
         namespace legacy {{ using enum ID(legacy::in::E); }}\n{APART}\
         namespace legacy {{ int k() {{ return 0; }} }}"
    );
    let outside = format!(
        "{id}namespace legacy {{ enum class E {{ a = 4 }}; }}\n{APART}\
         namespace other {{ using enum ID(legacy::E); }}\n{APART}\
         namespace legacy {{ int k() {{ return 0; }} }}"
    );
    for (tag, source, through, after) in
        [("inside", &inside, "legacy::a", "acme::a"), ("outside", &outside, "other::a", "other::a")]
    {
        let tag = format!("declined-{tag}");
        let run = ran(&tag, &[], source, &format!("{through}) + legacy::k("), "");
        assert_eq!(run.stop(), "refusal_free", "{tag}: {}", run.patch);
        assert_eq!(run.refused("crossing"), Some(1), "{tag}: {:?}", run.summary);
        assert_eq!(run.refused("shadow_declined"), Some(1), "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), 1, "{tag}: {:?}", run.summary);
        wp343_verified(&tag, &run.report, &run.patch);
        for line in [
            "namespace acme { int k() { return 0; } }",
            &format!("int main() {{ return static_cast<int>({after}) + acme::k(); }}"),
        ] {
            assert!(run.added().contains(&line), "{tag}: no `{line}`:\n{}", run.patch);
        }
    }
}

/// Known limit, the same for both declarations that can introduce the name: a
/// using-declaration of a scoped enumeration's enumerator found through a
/// shadow is read as a name of a local scope and not respelled. The enumeration
/// is pinned, never the shadow of a `using enum`, so the run ends; it edits
/// nothing.
#[test]
fn wp580_limit_a_using_declaration_of_the_introduced_enumerator() {
    for (tag, declaration) in [("enum", "using enum E;"), ("declaration", "using E::a;")] {
        let source = format!(
            "namespace legacy {{ enum class E {{ a = 4 }}; {declaration} }}\n\
             namespace other {{ using legacy::a; }}"
        );
        for (mode, options) in MODES {
            let run = ran(&format!("limit-{tag}-{mode}"), options, &source, "other::a", "");
            assert_eq!(run.patch, "", "{tag}-{mode}");
            // The ladders judge the site instead of refusing it in the first round.
            let (stop, refused) =
                if mode == "ladders" { ("base_verified", None) } else { ("refusal_free", Some(1)) };
            assert_eq!(run.stop(), stop, "{tag}-{mode}: {:?}", run.summary);
            assert_eq!(run.refused("route_unseen"), refused, "{tag}-{mode}: {:?}", run.summary);
        }
    }
}

/// The same limit with the enumeration outside the root: the shadow is all the
/// refused name could pin, so the site has no pin (`no_unit_holder`) and the run
/// ends with no edit, where a pin of the shadow stopped it (`unit_unknown`).
#[test]
fn wp580_limit_a_shadow_that_is_the_only_mover_is_no_pin() {
    let source = "namespace ext { enum class E { a = 4 }; }\n\
                  namespace legacy { using enum ext::E; int k() { return 0; } }\n\
                  namespace other { using legacy::a; }";
    let run = ran("only-mover", &[], source, "other::a) + legacy::k(", "");
    assert_eq!(run.patch, "");
    assert_eq!(run.refused("route_unseen"), Some(1), "{:?}", run.summary);
    assert_eq!(run.pins_added(), 0, "{:?}", run.summary);
}

/// Known limit (`using_enum_unkept`, `spec/migrate.md` §5.2): the text of a
/// `using enum` that stays in the root is in no kept list. The image is right,
/// and verify reports the declaration and its shadow.
#[test]
fn wp580_limit_a_using_enum_that_stays_in_the_root_is_reported() {
    let source = format!(
        "namespace legacy {{ enum class E {{ a = 4 }}; }}\n{APART}\
         namespace legacy {{ using enum E; int f() {{ return 0; }} }}"
    );
    let run = ran("kept", &[], &source, "legacy::a) + legacy::f(", "stay legacy::f\n");
    let kept = "namespace legacy { using enum ::acme::E; int f() { return 0; } }";
    assert!(run.added().contains(&kept), "{}", run.patch);
    assert_eq!(get_str(&run.report, "verdict"), Some("not_verified"), "{:?}", run.report);
    assert_eq!(run.stale(), ["legacy::E", "legacy::a"], "{:?}", run.report);
}
