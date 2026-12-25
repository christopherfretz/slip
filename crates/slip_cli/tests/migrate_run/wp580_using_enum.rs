//! WP-580 (`spec/landed/migrate/WP-580.md`): `using enum E;` is the
//! declaration that holds the enumerators it introduces, as a using-declaration
//! holds its names. A name found through it is respelled, and no pin names one
//! of its shadows, which no members fact records as a unit.
use super::wp630_kiln_pin::ENGINE;
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp636_stays::stays;
use super::*;

/// The ordinary run, and the run whose sites are judged by ladders.
const MODES: [(&str, &[&str]); 2] =
    [("ordinary", &[]), ("ladders", &["--site-ladders", "--judge-rounds", "10"])];
const APART: &str = "// apart\n// apart\n";

/// What two groups of these tests wait for. WP-567 holds a name to which Kiln
/// gives no owner (`requal_not_namespace_member`), and a name that finds an
/// enumerator of a scoped enumeration, or of one in a class, through a
/// declaration in a namespace has none yet. Each program states what the run does
/// today, and [`moves_once`] what it does when the constant is `true`. The pin
/// move that brings the record sets it and deletes the [`Today`] rows.
///
/// Kiln's WP-5578 gives the owner of a name with a lookup route.
const KILN_WP_5578: bool = false;
/// An unqualified name that finds the enumerator directly through a `using enum`,
/// in the declaration's scope or one inside it, has no lookup route at all, and so
/// no owner with WP-5578 alone. Kiln's WP-5587 gives it the route it has through
/// `using E::a;`.
const KILN_WP_5587: bool = false;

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

    /// The kinds of the repairs that the first round's ladders tried.
    fn repairs(&self) -> Vec<&str> {
        let rounds = get_field(&self.summary, "rounds").and_then(Value::as_array).unwrap();
        let ladders = get_field(&rounds[0], "site_ladders").unwrap();
        let repairs = get_field(ladders, "repairs").and_then(Value::as_array).unwrap();
        repairs.iter().map(|r| get_str(r, "kind").unwrap()).collect()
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

/// The end of a run that holds a name for want of a Kiln record.
#[derive(Clone, Copy)]
struct Today<'a> {
    stop: &'a str,
    pins: u64,
    frozen: Option<(&'a str, u64)>,
    /// All lines of the patch. The image is right: Clang links it, with the value.
    added: &'a [&'a str],
    /// What verify finds in the old root in no kept list; `verified` when empty.
    stale: &'a [&'a str],
}

/// The ordinary run pins the enumeration of the held name, and nothing is left to
/// move or to publish.
const PINNED: Today<'_> =
    Today { stop: "refusal_free", pins: 1, frozen: None, added: &[], stale: &[] };
/// The ordinary run holds the name again in the second round, with nothing to pin.
const HELD_TWICE: Today<'_> =
    Today { stop: "verify_rejected", frozen: Some(("spell_rejected", 2)), ..PINNED };
/// With ladders the first image does not build. The repair makes the enumeration
/// stay, and nothing is left to move or to publish.
const REPAIRED: Today<'_> = Today { stop: "base_verified", ..PINNED };
/// With ladders the image of the repair does not build either.
const REPAIR_FAILS: Today<'_> = Today { frozen: Some(("verify_rejected", 2)), ..REPAIRED };

/// `declarations`, then a `main` that returns the value of `result`, which is 4.
/// The run ends with exit 0, Clang links the program before and after the edit,
/// and both programs return 4.
fn ran(tag: &str, mode: &[&str], declarations: &str, result: &str, policy: &str) -> Ran {
    ran_with(tag, "c++20", mode, "", declarations, result, policy)
}

/// [`ran`] at `standard`, with `dependency` as the text of the read-only
/// `dep/dep.h`, which `declarations` can include.
fn ran_with(
    tag: &str,
    standard: &str,
    mode: &[&str],
    dependency: &str,
    declarations: &str,
    result: &str,
    policy: &str,
) -> Ran {
    let source = format!("{declarations}\nint main() {{ return static_cast<int>({result}); }}\n");
    let policies = test_root(&format!("wp580-policy-{tag}"));
    let policy_file = policies.join("policy");
    fs::write(&policy_file, policy).unwrap();
    let mut options = vec!["--policy", policy_file.to_str().unwrap()];
    options.extend(mode);
    let on_image = |src: &Path, vfs: &Path| {
        let (main, program) = (src.join("a.cpp"), src.join("program"));
        assert_eq!(clang_runs_standard(standard, &main, &program, None), 4, "{tag}: before");
        let image = vfs.exists().then_some(vfs);
        assert_eq!(clang_runs_standard(standard, &main, &program, image), 4, "{tag}: after");
    };
    let root = test_root(&format!("wp580-{tag}"));
    let files = [("a.cpp", source.as_str()), ("dep/dep.h", dependency)];
    let (patch, report, summary) = wp343_run_standard(
        &root,
        tag,
        standard,
        &files,
        &["a.cpp"],
        false,
        None,
        &options,
        &on_image,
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

/// [`moves`] once Kiln has the record that the caller names. Until then the runs end
/// as `today`, ordinary and with ladders, and the ordinary run holds `held` names in
/// its first round because Kiln gives them no owner.
#[allow(clippy::too_many_arguments, reason = "the inputs of `moves` and today's answer")]
fn moves_once(
    kiln_has_it: bool,
    held: u64,
    today: [Today<'_>; 2],
    tag: &str,
    declarations: &str,
    result: &str,
    policy: &str,
    added: &[&str],
) {
    if kiln_has_it {
        moves(tag, declarations, result, policy, added);
        return;
    }
    for ((mode, options), today) in MODES.into_iter().zip(today) {
        let tag = format!("{tag}-{mode}");
        let run = ran(&tag, options, declarations, result, policy);
        if mode == "ordinary" {
            let reason = "spell_rejected:requal_not_namespace_member";
            assert_eq!(run.refused(reason), Some(held), "{tag}: {:?}", run.summary);
        }
        assert_eq!(run.stop(), today.stop, "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), today.pins, "{tag}: {:?}", run.summary);
        assert_eq!(run.frozen(), today.frozen, "{tag}: {:?}", run.summary);
        assert_eq!(run.added(), today.added, "{tag}: {}", run.patch);
        if !today.added.is_empty() {
            let verdict = if today.stale.is_empty() { "verified" } else { "not_verified" };
            assert_eq!(get_str(&run.report, "verdict"), Some(verdict), "{tag}: {:?}", run.report);
            assert_eq!(run.stale(), today.stale, "{tag}: {:?}", run.report);
        }
    }
}

const NAMED: &str = "int main() { return static_cast<int>(acme::a); }";

#[test]
fn wp580_a_name_found_through_a_using_enum_is_respelled() {
    let both = "namespace acme { enum class E { a = 4 }; using enum E; }";
    let wait = |today, tag: &str, line: &str| {
        let source = line.replace("acme", "legacy");
        moves_once(KILN_WP_5578, 1, today, tag, &source, "legacy::a", "", &[line, NAMED]);
    };
    wait([PINNED, REPAIRED], "named", both);
    // An unscoped enumeration of another namespace, named relatively.
    let nested = "namespace acme { namespace in { enum E { a = 4 }; } using enum in::E; }";
    moves("unscoped", &nested.replace("acme", "legacy"), "legacy::a", "", &[nested, NAMED]);
    // The enumeration through an alias, and an enumeration of a class.
    let alias = "namespace acme { enum class E { a = 4 }; using A = E; using enum A; }";
    wait([HELD_TWICE, REPAIR_FAILS], "alias", alias);
    let member = "namespace acme { struct S { enum class E { a = 4 }; }; using enum S::E; }";
    wait([PINNED, REPAIRED], "member", member);
}

/// A using-declaration of one enumerator, where the enumerator is no member of a
/// namespace: the enumeration is scoped, in a class, or scoped and outside the
/// root. The name found through it is respelled and the declaration moves.
#[test]
fn wp580_a_name_found_through_a_using_declaration_of_an_enumerator_is_respelled() {
    let ext = "namespace ext { enum class E { a = 4 }; }\n";
    let nothing = Today { pins: 0, frozen: Some(("verify_rejected", 1)), ..REPAIRED };
    for (tag, before, line, left, ladders) in [
        (
            "using-scoped",
            "",
            "namespace acme { enum class E { a = 4 }; using E::a; }",
            &["namespace acme { enum class E { a = 4 }; } \
               namespace legacy { using ::acme::E::a; } namespace acme { }"][..],
            REPAIR_FAILS,
        ),
        (
            "using-in-class",
            "",
            "namespace acme { struct S { enum K { a = 4 }; }; using S::a; }",
            &["namespace acme { struct S { enum K { a = 4 }; }; } \
               namespace legacy { using ::acme::S::a; } namespace acme { }"],
            REPAIR_FAILS,
        ),
        ("using-outside", ext, "namespace acme { using ext::E::a; }", &[], nothing),
    ] {
        let source = format!("{before}{}", line.replace("acme", "legacy"));
        let today = [Today { added: left, ..PINNED }, ladders];
        moves_once(KILN_WP_5578, 1, today, tag, &source, "legacy::a", "", &[line, NAMED]);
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
    let held = Today { pins: 0, frozen: Some(("spell_rejected", 1)), ..HELD_TWICE };
    let nothing = Today { pins: 0, frozen: Some(("verify_rejected", 1)), ..REPAIRED };
    moves_once(
        KILN_WP_5578,
        1,
        [held, nothing],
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

/// A user that stays while the declaration moves names it in the new root. Its
/// unqualified name has no lookup route when a `using enum` gives it, whether the
/// user is in the declaration's namespace or in one inside it.
#[test]
fn wp580_a_user_that_stays_names_the_moved_declaration() {
    let user = "int u() { return static_cast<int>(a); }";
    for (tag, user, name) in [
        ("user-stays", user.to_owned(), "legacy::u"),
        ("user-stays-nested", format!("namespace in {{ {user} }}"), "legacy::in::u"),
    ] {
        let source = format!(
            "namespace legacy {{ enum class E {{ a = 4 }}; using enum E; }}\n{APART}\
             namespace legacy {{ {user} }}"
        );
        let after = format!("namespace legacy {{ {} }}", user.replace("(a)", "(::acme::a)"));
        moves_once(
            KILN_WP_5587,
            1,
            [PINNED, REPAIRED],
            tag,
            &source,
            &format!("{name}()"),
            &format!("stay {name}\n"),
            &[&after],
        );
    }
}

/// The same with the declaration in no namespace. The name has no route here either,
/// nor in a block (`wp580_a_using_enum_in_a_class_or_a_block`), but it needs no new
/// spelling, so Slip does not ask for its owner and the programs move today.
#[test]
fn wp580_a_user_of_a_declaration_in_no_namespace_keeps_its_name() {
    let source = format!(
        "namespace legacy {{ enum class E {{ a = 4 }}; }}\nusing enum legacy::E;\n{APART}\
         namespace legacy {{ int u() {{ return static_cast<int>(a); }} }}"
    );
    let declaration = "using enum acme::E;";
    let moved = "namespace acme { int u() { return static_cast<int>(a); } }";
    moves("global-user", &source, "legacy::u()", "", &[declaration, moved]);
    moves("global-user-stays", &source, "legacy::u()", "stay legacy::u\n", &[declaration]);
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
    // Today the first one publishes a right image, in which verify finds a name.
    let both = Today {
        added: &["namespace acme { enum class E { a = 4 }; using enum E; } \
                  namespace legacy { using ::acme::E::a; } namespace acme { }"],
        stale: &["acme::a"],
        ..PINNED
    };
    for (tag, declarations, today) in [
        ("both", "using enum E; using E::a;", [both, REPAIR_FAILS]),
        (
            "both-reversed",
            "using E::a; using enum E;",
            [Today { pins: 3, ..PINNED }, Today { pins: 2, ..REPAIRED }],
        ),
        (
            "chain",
            "namespace p { using enum E; } using p::a;",
            [Today { pins: 2, ..PINNED }, REPAIR_FAILS],
        ),
    ] {
        let line = format!("namespace acme {{ enum class E {{ a = 4 }}; {declarations} }}");
        let source = line.replace("acme", "legacy");
        moves_once(KILN_WP_5578, 1, today, tag, &source, "legacy::a", "", &[&line, NAMED]);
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
        // The `case` names it twice, in the label and in `main`.
        let held = if tag == "case" { 2 } else { 1 };
        let today = [PINNED, REPAIRED];
        moves_once(KILN_WP_5578, held, today, tag, &source, result, "", &[declaration]);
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
    let today = [HELD_TWICE, REPAIR_FAILS];
    let added = [body, "namespace acme { D() }", NAMED];
    moves_once(KILN_WP_5578, 1, today, "body-in", &source, "legacy::a", "", &added);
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
        if !KILN_WP_5578 && through == "legacy::a" {
            // Held for its owner before the declaration's refusal reaches it, so it
            // pins the enumeration only, and has no pin in the second round.
            assert_eq!(run.stop(), HELD_TWICE.stop, "{tag}: {:?}", run.summary);
            assert_eq!(run.refused("crossing"), Some(1), "{tag}: {:?}", run.summary);
            assert_eq!(run.refused("shadow_declined"), None, "{tag}: {:?}", run.summary);
            assert_eq!(run.pins_added(), HELD_TWICE.pins, "{tag}: {:?}", run.summary);
            assert_eq!(run.frozen(), HELD_TWICE.frozen, "{tag}: {:?}", run.summary);
            assert_eq!(run.patch, "", "{tag}");
            continue;
        }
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

/// Seven places of a `using enum`, at C++20 and C++23. In the first three the
/// unqualified name found through the declaration was refused, and the pin of its
/// shadow stopped the whole ordinary run (`unit_unknown`). The other four, where the
/// name is not used, or the declaration is in a class or a function, or is a
/// using-declaration, moved before this rule.
#[test]
fn wp580_a_using_enum_does_not_stop_the_run() {
    let scoped = "namespace legacy { enum class E { a = 4 }; }\n";
    let use_a = "int f() { return int(a); }";
    for (tag, before, declarations, result) in [
        ("two-blocks", scoped, format!("using enum E; {use_a}"), "legacy::f()"),
        (
            "one-block",
            "",
            format!("enum class E {{ a = 4 }}; using enum E; {use_a}"),
            "legacy::f()",
        ),
        (
            "plain-enum",
            "namespace legacy { enum E { a = 4 }; }\n",
            format!("using enum E; {use_a}"),
            "legacy::f()",
        ),
        ("unused", scoped, "using enum E; int f() { return 4; }".to_owned(), "legacy::f()"),
        ("in-class", scoped, format!("struct S {{ using enum E; {use_a} }};"), "legacy::S().f()"),
        ("in-body", scoped, "int f() { using enum E; return int(a); }".to_owned(), "legacy::f()"),
        ("declaration", scoped, format!("using E::a; {use_a}"), "legacy::f()"),
    ] {
        let source = format!("{before}namespace legacy {{ {declarations} }}");
        for standard in ["c++20", "c++23"] {
            let tag = format!("place-{tag}-{standard}");
            let run = ran_with(&tag, standard, &[], "", &source, result, "");
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert_eq!(run.pins_added(), 0, "{tag}: {:?}", run.summary);
            wp343_verified(&tag, &run.report, &run.patch);
            let moved = source.replace("legacy", "acme");
            let used = result.replace("legacy", "acme");
            let main = format!("int main() {{ return static_cast<int>({used}); }}");
            let lines: Vec<_> = moved.lines().chain([main.as_str()]).collect();
            assert_eq!(run.added(), lines, "{tag}");
        }
    }
}

/// Known limit, in both modes: a dependency opens `acme::ext`, so `ext::a` in the
/// moved `u` no longer finds the `ext` it found. The name is kept as written. Verify
/// rejects the image, and a kept name has no subject from which a repair could make
/// `u` stay (`no_subject`), so nothing is published. This holds for each of the four
/// forms. Before this rule the ladders published the `using enum` form with `u`
/// staying: the name was refused there, and a refusal names its user. The judged
/// control does let `u` stay (WP-636). Control: a dependency that does not open
/// `acme::ext`.
#[test]
fn wp580_limit_a_kept_name_does_not_make_its_user_stay() {
    let opened = "namespace acme { namespace ext { inline int z() { return 9; } } }\n";
    let elsewhere = "namespace acme { namespace other { inline int z() { return 9; } } }\n";
    let [ordinary, ladders] = MODES;
    for (form, declared, name) in [
        ("using-enum", "enum class E { a = 4 }; using enum E;", "ext::a"),
        ("using-declaration", "enum class E { a = 4 }; using E::a;", "ext::a"),
        ("unscoped", "enum E { a = 4 };", "ext::a"),
        ("function", "inline int a() { return 4; }", "ext::a()"),
    ] {
        let u = format!("int u() {{ return static_cast<int>({name}); }}");
        let source = format!(
            "#include \"dep/dep.h\"\nnamespace ext {{ {declared} }}\nnamespace legacy {{ {u} }}"
        );
        for ((mode, options), standard) in
            [(ordinary, "c++20"), (ladders, "c++20"), (ladders, "c++23")]
        {
            let tag = format!("captured-{form}-{mode}-{standard}");
            let run = ran_with(&tag, standard, options, opened, &source, "legacy::u()", "");
            assert_eq!(run.patch, "", "{tag}");
            assert_eq!(run.stop(), "base_verified", "{tag}: {:?}", run.summary);
            assert_eq!(run.pins_added(), 0, "{tag}: {:?}", run.summary);
            assert_eq!(run.frozen(), Some(("verify_rejected", 1)), "{tag}: {:?}", run.summary);
            if mode == "ladders" {
                assert_eq!(run.repairs(), ["no_subject"], "{tag}: {:?}", run.summary);
            }
        }
        for standard in ["c++20", "c++23"] {
            let tag = format!("captured-{form}-judged-{standard}");
            let judged = &["--judged-control"];
            let run = ran_with(&tag, standard, judged, opened, &source, "legacy::u()", "");
            assert_eq!(
                (run.stop(), &*run.patch),
                ("base_verified", ""),
                "{tag}: {:?}",
                run.summary
            );
            assert_eq!(stays(&run.summary), [(vec!["legacy::u()"], "diagnostic", vec!["a.cpp"])]);
        }
        let tag = format!("captured-{form}-control");
        let run = ran_with(&tag, "c++20", ladders.1, elsewhere, &source, "legacy::u()", "");
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        wp343_verified(&tag, &run.report, &run.patch);
        let moved = format!("namespace acme {{ {u} }}");
        assert!(run.added().contains(&moved.as_str()), "{tag}: {}", run.patch);
    }
}
