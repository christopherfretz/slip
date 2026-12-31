//! WP-580 (`spec/landed/migrate/WP-580.md`): `using enum E;` is the
//! declaration that holds the enumerators it introduces, as a using-declaration
//! holds its names. A name found through it is respelled, and no pin names one
//! of its shadows, which no members fact records as a unit.
use super::wp567_member_qualifier::refused_whole;
use super::wp630_kiln_pin::ENGINE;
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp636_stays::stays;
use super::*;

/// The run whose sites are judged by ladders.
const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "10"];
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

    /// The kinds of the repairs that the first round's ladders tried.
    fn repairs(&self) -> Vec<&str> {
        let rounds = get_field(&self.summary, "rounds").and_then(Value::as_array).unwrap();
        let ladders = get_field(&rounds[0], "site_ladders").unwrap();
        let repairs = get_field(ladders, "repairs").and_then(Value::as_array).unwrap();
        repairs.iter().map(|r| get_str(r, "kind").unwrap()).collect()
    }
}

/// `declarations`, then a `main` that returns the value of `result`, which is 4.
/// The run ends with exit 0, Clang links the program before and after the edit,
/// and both programs return 4.
fn ran(tag: &str, mode: &[&str], declarations: &str, result: &str, policy: &str) -> Ran {
    ran_with(tag, "c++20", mode, "", declarations, result, policy)
}

/// The causes for which the one pass refuses the program of [`ran`] and writes nothing.
fn refused(tag: &str, declarations: &str, result: &str, policy: &str) -> Vec<String> {
    refused_at(tag, "c++20", declarations, result, policy)
}

/// [`refused`] at `standard`.
fn refused_at(
    tag: &str,
    standard: &str,
    declarations: &str,
    result: &str,
    policy: &str,
) -> Vec<String> {
    let source = format!("{declarations}\nint main() {{ return static_cast<int>({result}); }}\n");
    let policies = test_root(&format!("wp580-policy-{tag}"));
    let kept = policies.join("policy");
    fs::write(&kept, policy).unwrap();
    let options = ["--policy", kept.to_str().unwrap()];
    refused_whole(&format!("wp580-{tag}"), standard, &[("a.cpp", &source)], &options, Some(4))
}

/// The cause of a program with a namespace-scope `using enum` that moves: the outcome
/// digest of its unit is unknown ("no key says whether `legacy::E` moves"). It has no
/// place. The image with everything moved is right, so this is a known limit.
const DIGEST: &str = "digest_unknown";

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

/// [`ran`] with [`LADDERS`]: no site is refused, verify accepts the image, and the
/// patch adds each line of `added`.
fn moves(tag: &str, declarations: &str, result: &str, policy: &str, added: &[&str]) {
    let run = ran(tag, LADDERS, declarations, result, policy);
    assert_eq!(run.stop(), "refusal_free", "{tag}: {}", run.patch);
    assert_eq!(run.pins_added(), 0, "{tag}: {:?}", run.summary);
    wp343_verified(tag, &run.report, &run.patch);
    for line in added {
        assert!(run.added().contains(line), "{tag}: no `{line}`:\n{}", run.patch);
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
/// root. The name found through it is respelled and the declaration moves.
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

/// A user that stays while the declaration moves names it in the new root, whether the
/// user is in the declaration's namespace or in one inside it. Its unqualified name has
/// a lookup route, and so an owner, since Kiln's WP-5587. Before, the enumeration stayed
/// too and nothing was published. The judged engine publishes the same image, and
/// g++ 13, g++ 14 and clang++ 19 return 4 before and after.
#[test]
fn wp580_a_user_that_stays_names_the_moved_declaration() {
    let user = "int u() { return static_cast<int>(a); }";
    let gcc = both_gcc();
    for (tag, user, name) in [
        ("user-stays", user.to_owned(), "legacy::u"),
        ("user-stays-nested", format!("namespace in {{ {user} }}"), "legacy::in::u"),
    ] {
        let source = format!(
            "namespace legacy {{ enum class E {{ a = 4 }}; using enum E; }}\n{APART}\
             namespace legacy {{ {user} }}"
        );
        let after = format!("namespace legacy {{ {} }}", user.replace("(a)", "(::acme::a)"));
        let declaration = "namespace acme { enum class E { a = 4 }; using enum E; }";
        let (result, policy) = (format!("{name}()"), format!("stay {name}\n"));
        moves(tag, &source, &result, &policy, &[declaration, &after]);

        let policies = test_root(&format!("wp580-policy-{tag}-engine"));
        let policy_file = policies.join("policy");
        fs::write(&policy_file, policy).unwrap();
        let options = [&["--policy", policy_file.to_str().unwrap()], ENGINE].concat();
        let source = format!("{source}\nint main() {{ return {result}; }}\n");
        for standard in ["c++20", "c++23"] {
            let tag = format!("{tag}-engine-{standard}");
            let (patch, report, _, values) =
                migrated_with(&gcc, &tag, standard, &options, &source, "");
            wp343_verified(&tag, &report, &patch);
            for line in [declaration, &after] {
                assert!(patch.contains(&format!("+{line}\n")), "{tag}: no `{line}`:\n{patch}");
            }
            let row = vec![4; gcc.len() + 1];
            assert_eq!(values, [row.clone(), row], "{tag}");
        }
    }
}

/// The same with the declaration in no namespace. The name needs no new spelling, so
/// Slip does not ask for its owner. These programs moved before Kiln's WP-5587 too.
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
    for (tag, declarations) in [
        ("both", "using enum E; using E::a;"),
        ("both-reversed", "using E::a; using enum E;"),
        ("chain", "namespace p { using enum E; } using p::a;"),
    ] {
        let line = format!("namespace acme {{ enum class E {{ a = 4 }}; {declarations} }}");
        let source = line.replace("acme", "legacy");
        moves(tag, &source, "legacy::a", "", &[&line, NAMED]);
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
    let added = [body, "namespace acme { D() }", NAMED];
    moves("body-in", &source, "legacy::a", "", &added);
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
    assert_eq!(get_u64(spellings, "obligations"), Some(2), "{spellings:?}");
    assert_eq!(get_u64(spellings, "passed"), Some(2), "{spellings:?}");
}

/// The declaration's own name cannot be written (a macro argument), so the one pass ends
/// `conflicts` at it and at the name found through it.
#[test]
fn wp580_a_name_is_refused_with_its_using_enum() {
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
    let enumeration = "sema_undeclared_var_use a.cpp:5";
    for (tag, source, through, causes) in [
        ("inside", &inside, "legacy::a", [enumeration, "sema_undeclared_var_use a.cpp:9"]),
        ("outside", &outside, "other::a", ["sema_no_member a.cpp:9", enumeration]),
    ] {
        let tag = format!("declined-{tag}");
        let causes_found = refused(&tag, source, &format!("{through}) + legacy::k("), "");
        assert_eq!(causes_found, causes, "{tag}");
    }
}

/// A name that no edit can write (in a macro body), found through a using-declaration that
/// moves, and a using-declaration of such a name. The one pass ends `conflicts` at the name.
#[test]
fn wp580_a_name_found_through_a_moved_using_declaration_is_refused() {
    let ns = "#define NS legacy\n";
    let k = "namespace legacy { int k() { return 0; } }";
    let (e, f) = ("enum class E { a = 4 };", "namespace d { inline int a() { return 4; } }");
    let apart = |declared: &str, using: &str| {
        format!(
            "{ns}namespace legacy {{ {declared} }}\n{APART}\
             namespace legacy {{ using {using}; }}\n{APART}{k}"
        )
    };
    let body = "sema_undeclared_var_use a.cpp:1";
    let found = refused("shadow-enumerator", &apart(e, "E::a"), "NS::a) + NS::k(", "");
    assert_eq!(found, [body]);
    let found = refused("shadow-function", &apart(f, "d::a"), "NS::a() + legacy::k()", "");
    assert_eq!(found, [body]);
    // The twin of `wp580_limit_a_name_whose_only_mover_is_a_using_enum_is_refused`.
    let only_mover = "namespace ext { enum class E { a = 4 }; }\n\
                      namespace legacy { using ext::E::a; int k() { return 0; } }\n\
                      namespace other { using legacy::a; }";
    let found = refused("shadow-only-mover", only_mover, "other::a) + legacy::k(", "");
    assert_eq!(found, ["sema_no_member a.cpp:4", "sema_undeclared_var_use a.cpp:3"]);
}

/// The two declarations that can introduce `legacy::a`, in the root with the
/// scoped enumeration.
const INTRODUCED: [(&str, &str); 2] = [("enum", "using enum E;"), ("declaration", "using E::a;")];

/// Known limit, older than the `using enum` rule: a using-declaration of a scoped
/// enumeration's enumerator found through a shadow is read as a name of a local
/// scope and not respelled. The ladders judge the site and pin the enumeration, and
/// with `using E::a;` the declaration too, so nothing here moves. After another
/// declaration of the name (`both`) they propose the edit, and verify rejects it.
#[test]
fn wp580_limit_a_using_declaration_of_the_introduced_enumerator() {
    let used = "using legacy::a;";
    let both = "using enum legacy::E; using legacy::a;";
    let rejected = Some(("verify_rejected", 1));
    for (tag, declaration, other, pins, frozen) in [
        ("enum", INTRODUCED[0].1, used, 1, None),
        ("declaration", INTRODUCED[1].1, used, 2, None),
        ("both", INTRODUCED[0].1, both, 0, rejected),
    ] {
        let source = format!(
            "namespace legacy {{ enum class E {{ a = 4 }}; {declaration} }}\n\
             namespace other {{ {other} }}"
        );
        let run = ran(&format!("limit-{tag}"), LADDERS, &source, "other::a", "");
        assert_eq!(run.patch, "", "{tag}");
        assert_eq!(run.stop(), "base_verified", "{tag}: {:?}", run.summary);
        // The ladders judge the site instead of refusing it in the first round.
        assert_eq!(run.refused("route_unseen"), None, "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), pins, "{tag}: {:?}", run.summary);
        assert_eq!(run.frozen(), frozen, "{tag}: {:?}", run.summary);
    }
}

/// The same limit where no site is refused: before a `using enum` of the same
/// name, and in a block. Nothing is pinned, the first round's edits are wrong, and
/// verify alone rejects them, so nothing is published.
#[test]
fn wp580_limit_only_verify_stops_a_using_declaration_that_is_not_refused() {
    let first = "namespace other { using legacy::a; using enum legacy::E; }";
    let block = "int f() { using legacy::a; return static_cast<int>(a); }";
    for (tag, declaration, used, result) in [
        ("first", INTRODUCED[0].1, first, "other::a"),
        ("block-enum", INTRODUCED[0].1, block, "f()"),
        ("block-declaration", INTRODUCED[1].1, block, "f()"),
    ] {
        let source =
            format!("namespace legacy {{ enum class E {{ a = 4 }}; {declaration} }}\n{used}");
        let run = ran(&format!("unrefused-{tag}"), LADDERS, &source, result, "");
        assert_eq!(run.patch, "", "{tag}");
        assert_eq!(run.stop(), "base_verified", "{tag}: {:?}", run.summary);
        assert_eq!(run.refused("route_unseen"), None, "{tag}: {:?}", run.summary);
        assert_eq!(run.pins_added(), 0, "{tag}: {:?}", run.summary);
        assert_eq!(run.frozen(), Some(("verify_rejected", 1)), "{tag}: {:?}", run.summary);
    }
}

/// The same limit beside a function in its own part of the root: the one pass ends
/// `conflicts` at the using-declaration and at the name through it, and the function does
/// not move either.
#[test]
fn wp580_limit_the_using_declaration_of_an_introduced_enumerator_is_refused() {
    for (tag, declaration) in INTRODUCED {
        let source = format!(
            "namespace legacy {{ enum class E {{ a = 4 }}; {declaration} }}\n\
             namespace other {{ using legacy::a; }}\n{APART}\
             namespace legacy {{ int k() {{ return 0; }} }}"
        );
        let causes = refused(&format!("beside-{tag}"), &source, "other::a) + legacy::k(", "");
        let expected = ["sema_no_member a.cpp:6", "sema_undeclared_var_use a.cpp:2"];
        assert_eq!(causes, expected, "{tag}");
    }
}

/// The same limit with the enumeration outside the root: of what the name finds only the
/// `using enum` moves.
#[test]
fn wp580_limit_a_name_whose_only_mover_is_a_using_enum_is_refused() {
    let source = "namespace ext { enum class E { a = 4 }; }\n\
                  namespace legacy { using enum ext::E; int k() { return 0; } }\n\
                  namespace other { using legacy::a; }";
    let causes = refused("only-mover", source, "other::a) + legacy::k(", "");
    assert_eq!(causes, ["sema_no_member a.cpp:4", "sema_undeclared_var_use a.cpp:3"]);
}

/// Known limit: a name found through a `using enum` that moves cannot be edited (a comment
/// in it). The one pass ends `conflicts` at the name, and `legacy::k` does not move
/// either. The enumeration is elsewhere or in another part of the root.
#[test]
fn wp580_limit_a_name_that_cannot_be_edited_is_refused() {
    let k = "namespace legacy { int k() { return 0; } }";
    for (tag, enumeration, declaration) in
        [("outside", "ext", "using enum ext::E;"), ("apart", "legacy", "using enum E;")]
    {
        let source = format!(
            "namespace {enumeration} {{ enum class E {{ a = 4 }}; }}\n{APART}\
             namespace legacy {{ {declaration} }}\n{APART}{k}"
        );
        let tag = format!("uneditable-{tag}");
        let causes = refused(&tag, &source, "legacy::/*c*/a) + legacy::k(", "");
        assert_eq!(causes, ["sema_undeclared_var_use a.cpp:8"], "{tag}");
    }
}

/// Known limit (`using_enum_unkept`, `spec/migrate.md` §5.2): the text of a
/// `using enum` that stays in the root, here with the `f` that the policy keeps, is in no
/// kept list. The image with the enumeration moved is right, and the one pass ends
/// `conflicts` ([`DIGEST`]).
#[test]
fn wp580_limit_a_using_enum_that_stays_in_the_root_is_refused() {
    let source = format!(
        "namespace legacy {{ enum class E {{ a = 4 }}; }}\n{APART}\
         namespace legacy {{ using enum E; int f() {{ return 0; }} }}"
    );
    let causes = refused("kept", &source, "legacy::a) + legacy::f(", "stay legacy::f\n");
    assert_eq!(causes, [DIGEST]);
}

/// Known limit, the two before it with a second function in the root. The enumeration is in
/// the part of the root that has the declaration, or in another. The one pass ends
/// `conflicts` at the name that finds the enumerator through the declaration, and at the
/// using-declaration of it. It is the same with `using E::a;` for `using enum E;`, and
/// where the function `k` is in a part of its own.
#[test]
fn wp580_limit_a_name_beside_a_function_that_moves_is_refused() {
    let (e, k) = ("enum class E { a = 4 };", "int k() { return 0; }");
    let other = "namespace other { using legacy::a; }\n";
    let k_alone = format!("{APART}namespace legacy {{ {k} }}");
    let block = |using: &str| format!("namespace legacy {{ {e} {using} {k} }}\n");
    let apart = |using: &str| {
        format!(
            "namespace legacy {{ {e} }}\n{APART}namespace legacy {{ {using} }}\n{other}{k_alone}"
        )
    };
    let [(_, using_enum), (_, using)] = INTRODUCED;

    let own_opening = format!("namespace legacy {{ {e} {using_enum} }}\n{k_alone}");
    let comment = "legacy::/*c*/a";
    let through = |line: u32| vec![format!("sema_undeclared_var_use a.cpp:{line}")];
    let declared = |name: u32, using: u32| {
        [vec![format!("sema_no_member a.cpp:{name}")], through(using)].concat()
    };
    for (tag, source, name, causes) in [
        ("block", block(using_enum) + other, "other::a", declared(4, 2)),
        ("block-control", block(using) + other, "other::a", declared(4, 2)),
        ("apart", apart(using_enum), "other::a", declared(9, 5)),
        ("apart-control", apart(using), "other::a", declared(9, 5)),
        ("comment", block(using_enum), comment, through(3)),
        ("comment-control", block(using), comment, through(3)),
        ("own-opening", own_opening, comment, through(5)),
    ] {
        let tag = format!("leaves-{tag}");
        let found = refused(&tag, &source, &format!("{name}) + legacy::k("), "");
        assert_eq!(found, causes, "{tag}");
    }
}

/// Known limit: a name refused in one translation unit holds the edits of the other, which
/// are right alone. The using-declaration is at namespace scope or in a block.
#[test]
fn wp580_limit_a_refused_name_stops_the_other_translation_units() {
    let block = "namespace legacy { enum class E { a = 4 }; using enum E; int k() { return 0; } }";
    let b = "namespace legacy { int k2() { return 0; } }\nint g() { return legacy::k2(); }\n";
    for (tag, user, causes) in [
        (
            "namespace",
            "namespace other { using legacy::a; }\nint f() { return static_cast<int>(other::a); }",
            &["sema_no_member a.cpp:3", "sema_undeclared_var_use a.cpp:2"][..],
        ),
        (
            "block",
            "int f() { using legacy::a; return static_cast<int>(a); }",
            &["sema_undeclared_var_use a.cpp:2"; 2],
        ),
    ] {
        let a = format!(
            "{block}\n{user}\nint g();\nint main() {{ return f() + legacy::k() + g(); }}\n"
        );
        let files = [("a.cpp", a.as_str()), ("b.cpp", b)];
        let found = refused_whole(&format!("wp580-units-{tag}"), "c++20", &files, &[], None);
        assert_eq!(found, causes, "{tag}");
    }
}

/// Seven places of a `using enum`, at C++20 and C++23, each with a right image in which
/// everything moves. The one pass publishes it for a declaration in a class or a function
/// and for a using-declaration. At namespace scope it ends `conflicts` ([`DIGEST`]), used
/// or not: a known limit.
#[test]
fn wp580_a_using_enum_moves_but_at_namespace_scope() {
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
            if declarations.starts_with("using enum") || declarations.starts_with("enum class") {
                let causes = refused_at(&tag, standard, &source, result, "");
                assert_eq!(causes, [DIGEST], "{tag}");
                continue;
            }
            let run = ran_with(&tag, standard, &[], "", &source, result, "");
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            wp343_verified(&tag, &run.report, &run.patch);
            let moved = source.replace("legacy", "acme");
            let used = result.replace("legacy", "acme");
            let main = format!("int main() {{ return static_cast<int>({used}); }}");
            let lines: Vec<_> = moved.lines().chain([main.as_str()]).collect();
            assert_eq!(run.added(), lines, "{tag}");
        }
    }
}

/// Known limit of the ladders: a dependency opens `acme::ext`, so `ext::a` in the
/// moved `u` no longer finds the `ext` it found. The name is kept as written. Verify
/// rejects the image, and a kept name has no subject from which a repair could make
/// `u` stay (`no_subject`), so nothing is published. This holds for each of the four
/// forms. Before this rule the ladders published the `using enum` form with `u`
/// staying: the name was refused there, and a refusal names its user. The judged
/// control writes `::ext::a`, and `u` moves (WP-896). Before, it let `u` stay
/// (WP-636). Control: a dependency that does not open
/// `acme::ext`.
#[test]
fn wp580_limit_a_kept_name_does_not_make_its_user_stay() {
    let opened = "namespace acme { namespace ext { inline int z() { return 9; } } }\n";
    let elsewhere = "namespace acme { namespace other { inline int z() { return 9; } } }\n";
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
        for standard in ["c++20", "c++23"] {
            let tag = format!("captured-{form}-ladders-{standard}");
            let run = ran_with(&tag, standard, LADDERS, opened, &source, "legacy::u()", "");
            assert_eq!(run.patch, "", "{tag}");
            assert_eq!(run.stop(), "base_verified", "{tag}: {:?}", run.summary);
            assert_eq!(run.pins_added(), 0, "{tag}: {:?}", run.summary);
            assert_eq!(run.frozen(), Some(("verify_rejected", 1)), "{tag}: {:?}", run.summary);
            assert_eq!(run.repairs(), ["no_subject"], "{tag}: {:?}", run.summary);
        }
        for standard in ["c++20", "c++23"] {
            let tag = format!("captured-{form}-judged-{standard}");
            let judged = &["--judged-control"];
            let run = ran_with(&tag, standard, judged, opened, &source, "legacy::u()", "");
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert!(stays(&run.summary).is_empty(), "{tag}: {:?}", run.summary);
            let moved = format!("namespace acme {{ {} }}", u.replace("ext::", "::ext::"));
            assert!(run.added().contains(&moved.as_str()), "{tag}: {}", run.patch);
        }
        let tag = format!("captured-{form}-control");
        let run = ran_with(&tag, "c++20", LADDERS, elsewhere, &source, "legacy::u()", "");
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        wp343_verified(&tag, &run.report, &run.patch);
        let moved = format!("namespace acme {{ {u} }}");
        assert!(run.added().contains(&moved.as_str()), "{tag}: {}", run.patch);
    }
}
