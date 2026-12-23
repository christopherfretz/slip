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

    /// The cause of the frozen observer and the round that froze it, or `None`
    /// when the run froze nothing. `verify_rejected`: verify refused the round's
    /// edits. A refusal's reason: the refused site had no pin.
    fn frozen(&self) -> Option<(&str, u64)> {
        let frozen = get_field(&self.summary, "frozen_observers").and_then(Value::as_array);
        frozen
            .and_then(|f| f.first())
            .map(|f| (get_str(f, "cause").unwrap(), get_u64(f, "first_failed_round").unwrap()))
    }

    /// Per round, the refused sites whose only movers are no units.
    fn no_unit_holder(&self) -> Vec<Option<u64>> {
        let rounds = get_field(&self.summary, "rounds").and_then(Value::as_array).unwrap();
        rounds
            .iter()
            .map(|r| get_field(r, "requalify_refusals"))
            .map(|r| r.and_then(|r| get_u64(r, "m4.rq.pin_none.no_unit_holder")))
            .collect()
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
    let on_image = |src: &Path, vfs: &Path| {
        let (main, program) = (src.join("a.cpp"), src.join("program"));
        assert_eq!(clang_runs_fixture(&main, &program, None), 4, "{tag}: before");
        let image = vfs.exists().then_some(vfs);
        assert_eq!(clang_runs_fixture(&main, &program, image), 4, "{tag}: after");
    };
    let root = test_root(&format!("wp580-{tag}"));
    let files = [("a.cpp", source.as_str())];
    let (patch, report, summary) =
        wp343_run_in(&root, tag, &files, &["a.cpp"], false, None, &options, &on_image);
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

/// A using-declaration of one enumerator, where the enumerator is no member of a
/// namespace: the enumeration is scoped, in a class, or scoped and outside the
/// root. The name found through it is respelled and the declaration moves. Kiln
/// gives such a name the namespace of the using-declaration as its owner; the
/// requalifier writes no name that has none (WP-567).
#[test]
fn wp580_a_name_found_through_a_using_declaration_of_an_enumerator_is_respelled() {
    let ext = "namespace ext { enum class E { a = 4 }; }\n";
    for (tag, before, line) in [
        ("using-scoped", "", "namespace acme { enum class E { a = 4 }; using E::a; }"),
        ("using-in-class", "", "namespace acme { struct S { enum K { a = 4 }; }; using S::a; }"),
        ("using-outside", ext, "namespace acme { using ext::E::a; }"),
    ] {
        let source = format!("{before}{}", line.replace("acme", "legacy"));
        moves(tag, &source, "legacy::a", "", &[line, NAMED]);
    }
}

/// The control: an enumerator of an unscoped enumeration is a member of the
/// namespace too.
#[test]
fn wp580_a_using_declaration_of_an_unscoped_enumerator_moves() {
    let line = "namespace acme { enum E { a = 4 }; using acme::a; }";
    moves("using-unscoped", &line.replace("acme", "legacy"), "legacy::a", "", &[line, NAMED]);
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

/// The shadow of a using-declaration is a unit and a pin, as before: only the
/// shadow of a `using enum` is none. The macro body names `legacy::a` and
/// `legacy::k`, whose units stay, and the enumeration moves: with the
/// declaration unpinned, it is the enumeration that stays and nothing moves.
#[test]
fn wp580_the_shadow_of_a_using_declaration_is_a_pin() {
    let ns = "#define NS legacy\n";
    let k = "namespace legacy { int k() { return 0; } }";
    let (e, f) = ("enum class E { a = 4 };", "namespace d { inline int a() { return 4; } }");
    let run = |tag: &str, source: &str, result: &str, pins: u64, added: &[&str]| {
        let run = ran(tag, &[], source, result, "");
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), pins, "{tag}: {:?}", run.summary);
        assert_eq!(run.added(), added, "{tag}: {}", run.patch);
        wp343_verified(tag, &run.report, &run.patch);
    };
    run(
        "shadow-enumerator",
        &format!(
            "{ns}namespace legacy {{ {e} }}\n{APART}namespace legacy {{ using E::a; }}\n{APART}{k}"
        ),
        "NS::a) + NS::k(",
        2,
        &["namespace acme { enum class E { a = 4 }; }", "namespace legacy { using ::acme::E::a; }"],
    );
    run(
        "shadow-function",
        &format!(
            "{ns}namespace legacy {{ {f} }}\n{APART}namespace legacy {{ using d::a; }}\n{APART}{k}"
        ),
        "NS::a() + legacy::k()",
        1,
        &[
            "namespace acme { namespace d { inline int a() { return 4; } } }",
            "namespace legacy { using ::acme::d::a; }",
            "namespace acme { int k() { return 0; } }",
            "int main() { return static_cast<int>(NS::a() + acme::k()); }",
        ],
    );
    // The twin of `wp580_limit_a_shadow_that_is_the_only_mover_is_no_pin`.
    run(
        "shadow-only-mover",
        "namespace ext { enum class E { a = 4 }; }\n\
         namespace legacy { using ext::E::a; int k() { return 0; } }\n\
         namespace other { using legacy::a; }",
        "other::a) + legacy::k(",
        2,
        &[
            "namespace acme { } namespace legacy { using ext::E::a; } \
             namespace acme { int k() { return 0; } }",
            "int main() { return static_cast<int>(other::a) + acme::k(); }",
        ],
    );
}

/// The two declarations that can introduce `legacy::a`, in the root with the
/// scoped enumeration.
const INTRODUCED: [(&str, &str); 2] = [("enum", "using enum E;"), ("declaration", "using E::a;")];

/// Known limit, older than the `using enum` rule: a using-declaration of a scoped
/// enumeration's enumerator found through a shadow is read as a name of a local
/// scope and not respelled. Refused (`route_unseen`), it pins the enumeration, and
/// with `using E::a;` the declaration too, so nothing here moves. After another
/// declaration of the name (`both`) the ladders propose the edit, and verify
/// rejects it.
#[test]
fn wp580_limit_a_using_declaration_of_the_introduced_enumerator() {
    let used = "using legacy::a;";
    let both = "using enum legacy::E; using legacy::a;";
    let rejected = Some(("verify_rejected", 1));
    for (tag, declaration, other, pins, judged) in [
        ("enum", INTRODUCED[0].1, used, 1, (1, None)),
        ("declaration", INTRODUCED[1].1, used, 3, (2, None)),
        ("both", INTRODUCED[0].1, both, 1, (0, rejected)),
    ] {
        let source = format!(
            "namespace legacy {{ enum class E {{ a = 4 }}; {declaration} }}\n\
             namespace other {{ {other} }}"
        );
        for (mode, options) in MODES {
            let run = ran(&format!("limit-{tag}-{mode}"), options, &source, "other::a", "");
            assert_eq!(run.patch, "", "{tag}-{mode}");
            // The ladders judge the site instead of refusing it in the first round.
            let (stop, refused, (pins, frozen)) = if mode == "ladders" {
                ("base_verified", None, judged)
            } else {
                ("refusal_free", Some(1), (pins, None))
            };
            assert_eq!(run.stop(), stop, "{tag}-{mode}: {:?}", run.summary);
            assert_eq!(run.refused("route_unseen"), refused, "{tag}-{mode}: {:?}", run.summary);
            assert_eq!(run.pins_added(), pins, "{tag}-{mode}: {:?}", run.summary);
            assert_eq!(run.frozen(), frozen, "{tag}-{mode}: {:?}", run.summary);
        }
    }
}

/// The same limit where no site is refused: before a `using enum` of the same
/// name, and in a block. Nothing is pinned, the first round's edits are wrong, and
/// verify alone rejects them, so nothing is published.
#[test]
fn wp580_limit_only_verify_stops_a_using_declaration_that_is_not_refused() {
    let first = "namespace other { using legacy::a; using enum legacy::E; }";
    let block = "int f() { using legacy::a; return static_cast<int>(a); }";
    for (tag, declaration, used, result, stop) in [
        ("first", INTRODUCED[0].1, first, "other::a", "verify_rejected"),
        ("block-enum", INTRODUCED[0].1, block, "f()", "verify_rejected"),
        ("block-declaration", INTRODUCED[1].1, block, "f()", "base_verified"),
    ] {
        let source =
            format!("namespace legacy {{ enum class E {{ a = 4 }}; {declaration} }}\n{used}");
        for (mode, options) in MODES {
            let run = ran(&format!("unrefused-{tag}-{mode}"), options, &source, result, "");
            let stop = if mode == "ladders" { "base_verified" } else { stop };
            assert_eq!(run.patch, "", "{tag}-{mode}");
            assert_eq!(run.stop(), stop, "{tag}-{mode}: {:?}", run.summary);
            assert_eq!(run.refused("route_unseen"), None, "{tag}-{mode}: {:?}", run.summary);
            assert_eq!(run.pins_added(), 0, "{tag}-{mode}: {:?}", run.summary);
            let frozen = Some(("verify_rejected", 1));
            assert_eq!(run.frozen(), frozen, "{tag}-{mode}: {:?}", run.summary);
        }
    }
}

/// The same limit beside a function in its own part of the root: the function
/// moves. With `using E::a;` every pinned unit is kept and the image verifies; a
/// `using enum` that stays is in no kept list, so verify reports it.
#[test]
fn wp580_limit_a_function_moves_beside_the_unmoved_using_declaration() {
    for ((tag, declaration), pins, stale) in
        [(INTRODUCED[0], 1, &["legacy::E", "legacy::a"][..]), (INTRODUCED[1], 3, &[])]
    {
        let source = format!(
            "namespace legacy {{ enum class E {{ a = 4 }}; {declaration} }}\n\
             namespace other {{ using legacy::a; }}\n{APART}\
             namespace legacy {{ int k() {{ return 0; }} }}"
        );
        let run = ran(&format!("beside-{tag}"), &[], &source, "other::a) + legacy::k(", "");
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), pins, "{tag}: {:?}", run.summary);
        let moved = [
            "namespace acme { int k() { return 0; } }",
            "int main() { return static_cast<int>(other::a) + acme::k(); }",
        ];
        assert_eq!(run.added(), moved, "{tag}: {}", run.patch);
        let verdict = if stale.is_empty() { "verified" } else { "not_verified" };
        assert_eq!(get_str(&run.report, "verdict"), Some(verdict), "{tag}: {:?}", run.report);
        assert_eq!(run.stale(), stale, "{tag}: {:?}", run.report);
    }
}

/// The same limit with the enumeration outside the root: the shadow is all the
/// refused name could pin, so the site has no pin (`no_unit_holder`), which
/// freezes the observer before any edit, and `legacy::k` does not move either. A
/// pin of the shadow stopped the run (`unit_unknown`).
#[test]
fn wp580_limit_a_shadow_that_is_the_only_mover_is_no_pin() {
    let source = "namespace ext { enum class E { a = 4 }; }\n\
                  namespace legacy { using enum ext::E; int k() { return 0; } }\n\
                  namespace other { using legacy::a; }";
    let run = ran("only-mover", &[], source, "other::a) + legacy::k(", "");
    assert_eq!(run.patch, "");
    assert_eq!(run.stop(), "verify_rejected", "{:?}", run.summary);
    assert_eq!(run.refused("route_unseen"), Some(1), "{:?}", run.summary);
    assert_eq!(run.pins_added(), 0, "{:?}", run.summary);
    assert_eq!(run.no_unit_holder(), [Some(1), None], "{:?}", run.summary);
    assert_eq!(run.frozen(), Some(("route_unseen", 1)), "{:?}", run.summary);
}

/// Known limit: a name found through a `using enum` that cannot be edited cannot
/// keep the declaration, which has no unit. The pin of its other movers does not
/// help when the enumeration is elsewhere: the site is left with no pin, which
/// freezes the observer, and `legacy::k` does not move either.
#[test]
fn wp580_limit_a_name_that_cannot_be_edited_does_not_keep_its_using_enum() {
    let k = "namespace legacy { int k() { return 0; } }";
    for (tag, enumeration, declaration, pins, causes, round) in [
        ("outside", "ext", "using enum ext::E;", 0, &[Some(1), Some(1)][..], 1),
        ("apart", "legacy", "using enum E;", 1, &[None, Some(1), Some(1)], 2),
    ] {
        let source = format!(
            "namespace {enumeration} {{ enum class E {{ a = 4 }}; }}\n{APART}\
             namespace legacy {{ {declaration} }}\n{APART}{k}"
        );
        let run =
            ran(&format!("uneditable-{tag}"), &[], &source, "legacy::/*c*/a) + legacy::k(", "");
        assert_eq!(run.patch, "", "{tag}");
        assert_eq!(run.stop(), "verify_rejected", "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), pins, "{tag}: {:?}", run.summary);
        assert_eq!(run.no_unit_holder(), causes, "{tag}: {:?}", run.summary);
        assert_eq!(run.frozen(), Some(("comment_in_name", round)), "{tag}: {:?}", run.summary);
    }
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

/// Known limit, the two before it where the refused name pins the enumeration and
/// `using enum E;` moves all the same: its text goes with the units of its own
/// opening of the root, and one of them moves. The enumeration is in that opening,
/// or in another. The name then has no pin in the second round (`no_unit_holder`),
/// which freezes the observer, and nothing is published. Two controls publish
/// `legacy::k`: `using E::a;`, which is pinned itself, and the opening whose one
/// unit is the enumeration.
#[test]
fn wp580_limit_a_using_enum_that_leaves_the_block_of_its_enumeration() {
    let (e, k) = ("enum class E { a = 4 };", "int k() { return 0; }");
    let other = "namespace other { using legacy::a; }\n";
    let k_alone = format!("{APART}namespace legacy {{ {k} }}");
    let moved_k = "namespace acme { int k() { return 0; } }";
    let block = |using: &str| format!("namespace legacy {{ {e} {using} {k} }}\n");
    let apart = |using: &str| {
        format!(
            "namespace legacy {{ {e} }}\n{APART}namespace legacy {{ {using} }}\n{other}{k_alone}"
        )
    };
    let [(_, using_enum), (_, using)] = INTRODUCED;

    // After the freeze the counter still has the site of `apart`.
    for (tag, source, name, cause, third) in [
        ("block", block(using_enum) + other, "other::a", "route_unseen", None),
        ("apart", apart(using_enum), "other::a", "route_unseen", Some(1)),
        ("comment", block(using_enum), "legacy::/*c*/a", "comment_in_name", None),
    ] {
        let run = ran(&format!("leaves-{tag}"), &[], &source, &format!("{name}) + legacy::k("), "");
        assert_eq!(run.patch, "", "{tag}");
        assert_eq!(run.stop(), "verify_rejected", "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), 1, "{tag}: {:?}", run.summary);
        assert_eq!(run.no_unit_holder(), [None, Some(1), third], "{tag}: {:?}", run.summary);
        assert_eq!(run.frozen(), Some((cause, 2)), "{tag}: {:?}", run.summary);
    }

    let stays_cut =
        format!("namespace acme {{ }} namespace legacy {{ {e} {using} }} namespace acme {{ {k} }}");
    let declaration_stays = format!(
        "namespace acme {{ {e} }} namespace legacy {{ using ::acme::E::a; }} \
         namespace acme {{ {k} }}"
    );
    let own_opening = format!("namespace legacy {{ {e} {using_enum} }}\n{k_alone}");
    let reported = &["legacy::E", "legacy::a"][..];
    for (tag, source, name, pins, moved, stale) in [
        ("block", block(using) + other, "other::a", 3, stays_cut.as_str(), &[][..]),
        ("apart", apart(using), "other::a", 3, moved_k, &[]),
        ("comment", block(using), "legacy::/*c*/a", 1, &declaration_stays, &[]),
        ("own-opening", own_opening, "legacy::/*c*/a", 1, moved_k, reported),
    ] {
        let tag = format!("leaves-{tag}-control");
        let run = ran(&tag, &[], &source, &format!("{name}) + legacy::k("), "");
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), pins, "{tag}: {:?}", run.summary);
        assert_eq!(run.frozen(), None, "{tag}: {:?}", run.summary);
        let user = format!("int main() {{ return static_cast<int>({name}) + acme::k(); }}");
        assert_eq!(run.added(), [moved, &user], "{tag}: {}", run.patch);
        let verdict = if stale.is_empty() { "verified" } else { "not_verified" };
        assert_eq!(get_str(&run.report, "verdict"), Some(verdict), "{tag}: {:?}", run.report);
        assert_eq!(run.stale(), stale, "{tag}: {:?}", run.report);
    }
}

/// Known limit: when the refused name has no pin, an ordinary run publishes nothing
/// at all, though the edits of `b.cpp` are right. Control: where verify rejects the
/// edits instead (a using-declaration in a block), `b.cpp` is published.
#[test]
fn wp580_limit_a_name_with_no_pin_stops_the_other_translation_units() {
    let block = "namespace legacy { enum class E { a = 4 }; using enum E; int k() { return 0; } }";
    let b = "namespace legacy { int k2() { return 0; } }\nint g() { return legacy::k2(); }\n";
    let moved = ["namespace acme { int k2() { return 0; } }", "int g() { return acme::k2(); }"];
    for (tag, user, frozen, stop, published) in [
        (
            "no-pin",
            "namespace other { using legacy::a; }\nint f() { return static_cast<int>(other::a); }",
            ("route_unseen", 2),
            "verify_rejected",
            &[][..],
        ),
        (
            "rejected",
            "int f() { using legacy::a; return static_cast<int>(a); }",
            ("verify_rejected", 1),
            "refusal_free",
            &moved,
        ),
    ] {
        let a = format!(
            "{block}\n{user}\nint g();\nint main() {{ return f() + legacy::k() + g(); }}\n"
        );
        let root = test_root(&format!("wp580-units-{tag}"));
        let files = [("a.cpp", a.as_str()), ("b.cpp", b)];
        let (patch, report, summary) =
            wp343_run_at(&root, tag, &files, &["a.cpp", "b.cpp"], false, None);
        let run = Ran { patch, report, summary };
        assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
        assert_eq!(run.frozen(), Some(frozen), "{tag}: {:?}", run.summary);
        assert_eq!(run.added(), published, "{tag}: {}", run.patch);
    }
}
