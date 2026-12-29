//! WP-630 (`docs/wp/WP-630.md`): programs whose end changes with the move of the
//! Kiln pin to `69eb598d4`. The names that move again since Kiln's WP-5578 are in
//! `wp580_using_enum.rs`.
use super::wp463_ladders::{report, rows};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp636_stays::stays;
use super::*;

/// One run over `a.cpp`: its patch, verify's report and the summary. Clang and GCC
/// build the program before and after the edit at `standard`, and each returns 4.
pub(super) fn run(
    tag: &str,
    standard: &str,
    options: &[&str],
    source: &str,
    dependency: &str,
) -> (String, Value, Value) {
    let four = |source: &Path, program: &Path, vfs: Option<&Path>, when: &str| {
        assert_eq!(clang_runs_standard(standard, source, program, vfs), 4, "{tag}: {when}");
    };
    wp343_run_standard(
        &test_root(&format!("wp630-{tag}")),
        tag,
        standard,
        &[("a.cpp", source), ("dep/dep.h", dependency)],
        &["a.cpp"],
        false,
        None,
        options,
        &|src, vfs| {
            let (main, program) = (src.join("a.cpp"), src.join("program"));
            four(&main, &program, None, "before");
            gcc_returns_four(tag, standard, &main, &program);
            if !vfs.exists() {
                return;
            }
            four(&main, &program, Some(vfs), "after");
            let overlay = fs::read_to_string(vfs).unwrap();
            for image in overlay.split("\"external-contents\": \"").skip(1) {
                let image = fs::read(image.split('"').next().unwrap()).unwrap();
                // Beside the source, so that it finds the same headers.
                let after = src.join("after.cpp");
                fs::write(&after, image).unwrap();
                gcc_returns_four(tag, standard, &after, &program);
            }
        },
    )
}

fn gcc_returns_four(tag: &str, standard: &str, main: &Path, program: &Path) {
    let mut gcc = proc::program("g++");
    let output =
        gcc.arg(format!("-std={standard}")).arg("-w").arg(main).arg("-o").arg(program).output();
    let output = output.unwrap();
    assert!(output.status.success(), "{tag}: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(
        proc::program(program).status().unwrap().code(),
        Some(4),
        "{tag}: {}",
        main.display()
    );
}

pub(super) const LADDERS: &[&str] = &["--site-ladders"];
pub(super) const LADDERS_20: &[&str] = &["--site-ladders", "--judge-rounds", "20"];
pub(super) const ENGINE: &[&str] = &["--judged-control", "--judge-rounds", "40"];

/// The judged engine publishes nothing: it rejects its first image, and after the
/// stays with which it answers that (WP-636) no mover is left. The rows of the
/// first rejection: reason and message.
pub(super) fn rejected<'a>(tag: &str, summary: &'a Value, patch: &str) -> Vec<(&'a str, &'a str)> {
    assert_eq!(patch, "", "{tag}: published");
    assert_eq!(rows(summary, "changed_files").len(), 0, "{tag}: {summary:?}");
    assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"), "{tag}: {summary:?}");
    first_rejected(tag, summary)
}

/// The rows for which the judged engine rejects its first image, whatever it
/// publishes after the stays.
pub(super) fn first_rejected<'a>(tag: &str, summary: &'a Value) -> Vec<(&'a str, &'a str)> {
    let control = report(summary).get("judged_control").unwrap();
    let stays = rows(control, "stays");
    assert!(!stays.is_empty(), "{tag}: {control:?}");
    let [reader] = rows(stays[0].get("unpublished").unwrap(), "readers") else {
        panic!("{tag}: {control:?}")
    };
    let mut rows: Vec<_> = rows(reader, "rows")
        .iter()
        .map(|row| {
            let evidence = get_field(row, "evidence").unwrap();
            (get_str(row, "reason").unwrap(), get_str(evidence, "message").unwrap_or(""))
        })
        .collect();
    rows.sort_unstable();
    rows
}

pub(super) fn refused(summary: &Value, reason: &str) -> Option<u64> {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    get_field(&rounds[0], "sites_by_reason").and_then(|sites| get_u64(sites, reason))
}

/// The names of the stale rows of verify's report.
pub(super) fn stale(report: &Value) -> Vec<&str> {
    let rows = get_field(report, "agreement").and_then(|a| get_field(a, "stale"));
    rows.and_then(Value::as_array)
        .unwrap()
        .iter()
        .flat_map(|row| get_field(row, "entities").and_then(Value::as_array).unwrap())
        .map(|entity| get_str(entity, "name").unwrap())
        .collect()
}

/// Known loss (Kiln WP-5523), in ordinary mode the file and with ladders the verdict. The namespace qualifier in
/// `x.In::Base::m()` is looked up in the class of `x` too, which is not known
/// before the template is instantiated. Kiln now records no lookup route for it
/// (`NotInScope`), as for every other name of that kind. Slip does not write or
/// keep a name without a route: it refuses it with `route_unseen`. It refuses it
/// again when what the name finds stays, so no pin helps, and the whole file stays,
/// also `k`, which has nothing to do with the name.
///
/// The judged engine moves the first program. In the three others it cannot respell
/// the name (WP-671): what the name finds stays, and `k` moves (WP-884).
///
/// At the pin before, the first program moved and returned 4. Of the three others
/// only what the name finds stayed (`dependent_member_qualifier`), and `k` moved.
///
/// With `--site-ladders`, which judges the image, all of them are published, and the
/// value stays. The first moves as a whole and is verified. In the others the name is
/// not written, and `Base` stays reachable by it through a using-declaration that the
/// ladders add. `slip verify` of that image reports the using-declaration as stale,
/// twice (it and its shadow), and answers `not_verified`: its evidence of a use is
/// the lookup route that Kiln no longer records. A stale row alone holds no image
/// back (`spec/landed/migrate/WP-477.md`), so the run publishes. Kiln's WP-5661 is to
/// give the rows at instantiation. With the pin that has them the three are
/// `verified` again, as they were at the pin before this one.
#[test]
fn wp630_known_loss_a_namespace_qualifier_on_a_dependent_object_keeps_the_file() {
    let _back_out = back_out::back_out();
    let outside = "namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\n\
                   struct D : legacy::In::Base {};\n";
    let programs = [
        (
            "inside",
            "namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\n\
             namespace legacy { template <class T> int g(T x) { return x.In::Base::m(); } }\n\
             namespace legacy { struct D : In::Base {}; }"
                .to_owned(),
            "legacy::g(legacy::D{})",
            &["c++17", "c++20", "c++23"][..],
        ),
        (
            "object",
            format!("{outside}template <class T> int g(T x) {{ return x.legacy::In::Base::m(); }}"),
            "g(D{})",
            &["c++20", "c++23"],
        ),
        (
            "pointer",
            format!(
                "{outside}template <class T> int g(T *p) {{ return p->legacy::In::Base::m(); }}\n\
                 D d;"
            ),
            "g(&d)",
            &["c++20", "c++23"],
        ),
        (
            "this",
            format!(
                "{outside}template <class T> struct C : T {{\n\
                 int g() {{ return this->legacy::In::Base::m(); }}\n}};"
            ),
            "C<D>{}.g()",
            &["c++20", "c++23"],
        ),
    ];
    for (name, declarations, result, standards) in programs {
        let source = format!(
            "{declarations}\n// apart\n// apart\nnamespace legacy {{ int k() {{ return 0; }} }}\n\
             int main() {{ return {result} + legacy::k(); }}\n"
        );
        for standard in standards {
            let tag = format!("dependent-{name}-{standard}");
            let (patch, _, summary) = run(&tag, standard, &[], &source, "");
            assert_eq!(patch, "", "{tag}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{tag}");
            assert_eq!(refused(&summary, "route_unseen"), Some(1), "{tag}: {summary:?}");
            let frozen = get_field(&summary, "frozen_observers").and_then(Value::as_array);
            let cause = frozen.and_then(|f| f.first()).and_then(|f| get_str(f, "cause"));
            assert_eq!(cause, Some("route_unseen"), "{tag}: {summary:?}");

            let tag = format!("{tag}-ladders");
            let (patch, report, summary) = run(&tag, standard, LADDERS, &source, "");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {patch}");
            if name == "inside" {
                wp343_verified(&tag, &report, &patch);
            } else {
                assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{tag}");
                assert_eq!(stale(&report), ["legacy::In::Base"; 2], "{tag}: {report:?}");
                let groups = get_field(&report, "findings").and_then(|f| get_field(f, "groups"));
                let groups = groups.and_then(Value::as_array).unwrap();
                assert_eq!(groups.len(), 0, "{tag}: nothing else is found: {report:?}");
            }
            let edited = source.replace("legacy", "acme");
            let alias = "namespace legacy::In { using ::acme::In::Base; }";
            assert_eq!(patch.contains(alias), name != "inside", "{tag}: {patch}");
            for line in edited.lines().filter(|l| l.contains("acme")) {
                let written = !line.contains(".acme") && !line.contains(">acme");
                let found = patch.contains(&format!("+{line}"));
                assert_eq!(found, written, "{tag}: `{line}`:\n{patch}");
            }
        }
        let tag = format!("dependent-{name}-engine");
        let (patch, report, summary) = run(&tag, "c++23", ENGINE, &source, "");
        if name == "inside" {
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
        } else {
            let row = ("diagnostic", "use of undeclared identifier 'legacy'");
            assert_eq!(first_rejected(&tag, &summary), [row], "{tag}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            let found = (vec!["legacy::In::Base"], "refuted_name", vec!["a.cpp"]);
            assert_eq!(stays(&summary), [found], "{tag}");
            assert!(patch.contains("+namespace acme { int k()"), "{tag}: {patch}");
            let edits = patch.lines().filter(|l| l.starts_with(['+', '-']));
            assert!(!edits.into_iter().any(|l| l.contains("Base")), "{tag}: {patch}");
        }
    }
}

/// Known loss of the ordinary mode (Kiln WP-5580). `E(detail::f(S{}))` also makes a
/// string of its argument, so the ordinary mode respells the argument only where
/// Kiln proves that the call uses the literal as a plain `const char *`. Kiln no
/// longer proves it for a static member function, a call operator or a constructor
/// when a friend declaration names the callee, or names a member of the callee's
/// name (for a constructor call any constructor) of a class template without fixing
/// its arguments, whatever that class is: `other-template`. Kiln does not record what
/// such a declaration adds. The argument stays, and with it what it names.
///
/// Slip asks for that proof only where the ordinary check of the new path has no
/// answer and it checks the edited file itself (WP-450). Here a `__LINE__` causes
/// that, or a directive inside the namespace that moves. Neither has to do with
/// the call.
///
/// At the pin before, the argument was respelled in all six programs that `kept`
/// marks. The controls have no such friend declaration, or neither of the two causes,
/// and the ordinary mode still respells them.
///
/// The right twin is the same program with `--site-ladders` or in the judged engine:
/// the argument is respelled, everything moves, and the image returns the same 4.
#[test]
fn wp630_known_loss_a_friend_of_the_callee_keeps_a_stringized_argument() {
    let member = "struct R { static int F(int v, const char *) { return v; } };";
    let operator = "struct R { int operator()(int v, const char *) const { return v; } };";
    let constructor = "struct R { int v; R(int a, const char *) : v(a) {} };";
    let programs = [
        ("member", member, "", "R::F((e), #e)", false),
        (
            "other-member",
            member,
            "struct Q { static int F(int, const char *); };\n\
             struct Fr { friend int Q::F(int, const char *); };",
            "R::F((e), #e)",
            false,
        ),
        (
            "other-template",
            member,
            "template <class T> struct Q { static int F(int); };\n\
             struct Fr { template <class T> friend int Q<T>::F(int); };",
            "R::F((e), #e)",
            true,
        ),
        (
            "other-template-fixed",
            member,
            "template <class T> struct Q { static int F(int); };\n\
             struct Fr { friend int Q<int>::F(int); };",
            "R::F((e), #e)",
            false,
        ),
        (
            "member-friend",
            member,
            "struct Fr { friend int R::F(int, const char *); };",
            "R::F((e), #e)",
            true,
        ),
        (
            "member-friend-plain",
            member,
            "struct Fr { friend int R::F(int, const char *); };",
            "R::F((e), #e)",
            false,
        ),
        (
            "member-friend-directive",
            member,
            "struct Fr { friend int R::F(int, const char *); };",
            "R::F((e), #e)",
            true,
        ),
        (
            "dependent-friend",
            member,
            "template <class T> struct Fr { friend int T::F(int, const char *); };",
            "R::F((e), #e)",
            true,
        ),
        ("operator", operator, "", "R()((e), #e)", false),
        (
            "operator-friend",
            operator,
            "struct Fr { friend int R::operator()(int, const char *) const; };",
            "R()((e), #e)",
            true,
        ),
        ("constructor", constructor, "", "R((e), #e)", false),
        (
            "constructor-friend",
            constructor,
            "struct Fr { friend R::R(int, const char *); };",
            "R((e), #e)",
            true,
        ),
    ];
    let dependency = "namespace legacy::detail { inline int fixed() { return 0; } }\n\
                      using namespace legacy;\nusing namespace detail;\n";
    for (name, callee, friend, call, kept) in programs {
        let source = stringizing(name, callee, friend, call);
        // The controls once, in the mode that loses the others.
        let ordinary = ("ordinary", &[][..]);
        let mut runs = vec![("c++23", ordinary)];
        if kept {
            runs.push(("c++17", ordinary));
            runs.push(("c++23", ("ladders", LADDERS)));
        }
        if ["member-friend", "other-template", "operator-friend", "constructor-friend"]
            .contains(&name)
        {
            runs.push(("c++23", ("engine", ENGINE)));
        }
        for (standard, (mode, options)) in runs {
            let tag = format!("friend-{name}-{standard}-{mode}");
            let (patch, report, summary) = run(&tag, standard, options, &source, dependency);
            wp343_verified(&tag, &report, &patch);
            argument_is_kept(&tag, kept && mode == "ordinary", &patch, &summary);
        }
    }
}

/// The program: `g` gives `E` an argument that `call` also stringizes.
fn stringizing(name: &str, callee: &str, friend: &str, call: &str) -> String {
    let value = if name.starts_with("constructor") { ".v" } else { "" };
    let (line, directive) = match name {
        "member-friend-plain" => ("", ""),
        "member-friend-directive" => ("", "\n#ifdef X\nint x;\n#endif\n"),
        _ => ("int line = __LINE__;", ""),
    };
    format!(
        "#include \"dep/dep.h\"\n{callee}\n{friend}\n{line}\n#define E(e) {call}\n\
         namespace legacy::detail {{ struct S {{}}; int f(S) {{ return 4; }} {directive}}}\n// apart\n\
         int g() {{ return E(detail::f(S{{}})){value}; }}\n// apart\n\
         namespace legacy {{ int apart() {{ return 0; }} }}\nint main() {{ return g(); }}\n"
    )
}

/// The run ends well, and `g` keeps its argument as written or gets a respelled one.
fn argument_is_kept(tag: &str, kept: bool, patch: &str, summary: &Value) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{tag}");
    assert!(patch.contains("+namespace acme { int apart()"), "{tag}: {patch}");
    assert_eq!(patch.contains("+namespace acme::detail {"), !kept, "{tag}: {patch}");
    let respelled = "+int g() { return E(::acme::detail::f(::acme::detail::S{}))";
    assert_eq!(patch.contains(respelled), !kept, "{tag}: {patch}");
    // The patch can show the kept line as context, but never as a changed one.
    let changed = patch.contains("\n+int g()") || patch.contains("\n-int g()");
    assert_eq!(changed, !kept, "{tag}: {patch}");
    let held = refused(summary, "spell_rejected:admit_image_lookup_failed");
    assert_eq!(held.unwrap_or(0), if kept { 2 } else { 0 }, "{tag}: {summary:?}");
}

/// Known loss of the ordinary mode (Kiln WP-5578). `legacy::a` finds an enumerator
/// through a using-declaration, and the destination already has a variable or a
/// function `a`. Kiln now gives such a name its owner, so it is respelled and the
/// using-declaration moves. There it collides with `acme::a`. Verify rejects the
/// image and the whole file stays, also `k`. A variable `legacy::a` with the same
/// collision ends this way at both pins.
///
/// At the pin before, the name was held. The using-declaration stayed in `legacy` as
/// `using ::acme::E::a;`, the enumeration and `k` moved, and the image was right and
/// `verified`. With `--site-ladders` nothing was published then either.
///
/// The judged engine rejects the image for the same collision and then lets the
/// enumeration and the using-declaration stay (WP-636). So `k` moves, and the value
/// stays with g++ 13, g++ 14 and clang++ 19. The same units named in the policy give
/// the same patch, byte for byte: the stay adds no image that a user could not ask for.
#[test]
fn wp630_known_loss_an_enumerator_whose_name_the_destination_has_keeps_the_file() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    let conflict = "target of using declaration conflicts with declaration already in scope";
    for (kind, declared, unit) in [
        ("scoped", "enum class E { a = 4 }; using E::a;", "legacy::E"),
        ("class", "struct S { enum K { a = 4 }; }; using S::a;", "legacy::S"),
    ] {
        for (other, dependency) in
            [("variable", "inline constexpr int a = 5;"), ("function", "int a();")]
        {
            let dependency = format!("namespace acme {{ {dependency} }}\n");
            let source = format!(
                "#include \"dep/dep.h\"\nnamespace legacy {{ {declared} }}\n// apart\n// apart\n\
                 namespace legacy {{ int k() {{ return 0; }} }}\n\
                 int main() {{ return static_cast<int>(legacy::a) + legacy::k(); }}\n"
            );
            // GCC takes a using-declaration of such an enumerator from C++20 on.
            for (standard, mode, options) in [
                ("c++20", "ordinary", &[][..]),
                ("c++23", "ordinary", &[]),
                ("c++23", "ladders", LADDERS),
                ("c++20", "engine", ENGINE),
                ("c++23", "engine", ENGINE),
            ] {
                let tag = format!("collision-{kind}-{other}-{standard}-{mode}");
                let (patch, report, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, &source, &dependency);
                if mode == "engine" {
                    let rows = first_rejected(&tag, &summary);
                    assert!(rows.contains(&("diagnostic", conflict)), "{tag}: {rows:?}");
                    // At the pin before, the engine did not write the name.
                    let old = rows.iter().any(|(_, m)| m.contains("identifier 'legacy'"));
                    assert!(!old, "{tag}: {rows:?}");
                    let kept = [unit, "legacy::a"];
                    let stays = stays(&summary);
                    let all: Vec<_> =
                        stays.iter().map(|(units, why, _)| (&units[..], *why)).collect();
                    let each =
                        kept.each_ref().map(|unit| (std::slice::from_ref(unit), "diagnostic"));
                    assert_eq!(all, each, "{tag}");
                    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                    wp343_verified(&tag, &report, &patch);
                    assert!(patch.contains("+namespace acme { int k()"), "{tag}: {patch}");
                    assert!(!patch.contains("-namespace legacy { enum"), "{tag}: {patch}");
                    assert_eq!(values, vec![vec![4; gcc.len() + 1]; 2], "{tag}");

                    let policies = test_root(&format!("wp630-policy-{tag}"));
                    let policy = policies.join("policy");
                    fs::write(&policy, kept.map(|unit| format!("stay {unit}\n")).concat()).unwrap();
                    let options = [&["--policy", policy.to_str().unwrap()], options].concat();
                    let tag = format!("{tag}-by-policy");
                    let (by_policy, _, summary) =
                        run(&tag, standard, &options, &source, &dependency);
                    assert_eq!(wp636_stays::stays(&summary), [], "{tag}");
                    assert_eq!(by_policy, patch, "{tag}");
                    continue;
                }
                assert_eq!(patch, "", "{tag}");
                assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{tag}");
                assert_eq!(refused(&summary, "spell_rejected"), None, "{tag}: {summary:?}");
                let [frozen] = rows(&summary, "frozen_observers") else {
                    panic!("{tag}: {summary:?}")
                };
                assert_eq!(get_str(frozen, "cause"), Some("verify_rejected"), "{tag}");
            }
        }
    }
}

/// The same loss by two more routes, for a user `u` that stays and names the enumerator
/// without a qualifier. The unrelated `k` of its file stays too, and it moved at the pin
/// before, where the name was held.
/// - `using enum E;`, and the destination has an `a` (Kiln WP-5587). Without one
///   everything moves (`wp580_a_user_that_stays_names_the_moved_declaration`).
/// - A using-directive beside `u` for the namespace that has the declaration (Kiln
///   WP-5578). Nothing collides here. A variable in place of the enumerator ends this way
///   at both pins, and with the directive in a block of its own everything moves.
///
/// The engine rejects the first image of the first at both pins and then lets `E` stay
/// too (WP-636), so `k` moves. It publishes the second at both. With `--site-ladders`
/// `k` moves in all of them, as before. Each published image returns 4 as the source
/// does, with g++ 13, g++ 14 and clang++ 19.
#[test]
fn wp630_known_loss_a_staying_user_of_an_enumerator_keeps_the_file() {
    let _back_out = back_out::back_out();
    let using = "enum class E { a = 4 }; using enum E;";
    let inner = "enum class E { a = 4 }; namespace x { using enum E; }";
    let written = "enum class E { a = 4 }; namespace x { using E::a; }";
    let variable = "namespace x { inline constexpr int a = 4; }";
    let user = "int u() { return static_cast<int>(a); }";
    let beside = format!("using namespace x; {user}");
    let apart = format!("using namespace x; }}\n// apart\n// apart\nnamespace legacy {{ {user}");
    let has_variable = "namespace acme { inline constexpr int a = 5; }\n";
    let has_function = "namespace acme { int a(); }\n";
    let k = "namespace acme { int k() { return 0; } }";
    let conflict = "target of using declaration conflicts with declaration already in scope";
    let gcc = both_gcc();
    let right = vec![vec![4; gcc.len() + 1]; 2];
    for (name, declared, user, dependency, ordinary, engine) in [
        ("variable", using, user, has_variable, false, false),
        ("function", using, user, has_function, false, false),
        ("directive", inner, &beside, "", false, true),
        ("directive-written", written, &beside, "", false, true),
        ("directive-plain", variable, &beside, "", false, true),
        ("directive-apart", inner, &apart, "", true, true),
    ] {
        let source = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{ {declared} }}\n// apart\n// apart\n\
             namespace legacy {{ {user} }}\n// apart\n// apart\n\
             namespace legacy {{ int k() {{ return 0; }} }}\n\
             int main() {{ return legacy::u() + legacy::k(); }}\n"
        );
        for standard in ["c++20", "c++23"] {
            for (mode, options, moves) in [
                ("ordinary", &[][..], ordinary),
                ("ladders", LADDERS, true),
                ("engine", ENGINE, engine),
            ] {
                let tag = format!("staying-{name}-{standard}-{mode}");
                let policies = test_root(&format!("wp630-policy-{tag}"));
                let policy = policies.join("policy");
                fs::write(&policy, "stay legacy::u\n").unwrap();
                let options = [&["--policy", policy.to_str().unwrap()], options].concat();
                let (patch, report, summary, values) =
                    migrated_with(&gcc, &tag, standard, &options, &source, dependency);
                assert_eq!(values, right[..values.len()], "{tag}");
                if moves {
                    assert_eq!(values.len(), 2, "{tag}: {summary:?}");
                    assert!(patch.contains(k), "{tag}: {patch}");
                    if mode != "ladders" {
                        assert!(patch.contains("(::acme::x::a)"), "{tag}: {patch}");
                        wp343_verified(&tag, &report, &patch);
                    }
                } else if mode == "engine" {
                    let rows = first_rejected(&tag, &summary);
                    assert!(rows.contains(&("diagnostic", conflict)), "{tag}: {rows:?}");
                    let stays = stays(&summary);
                    let [(units, "diagnostic", _)] = &stays[..] else { panic!("{tag}: {stays:?}") };
                    assert_eq!(units, &["legacy::E"], "{tag}");
                    assert_eq!(values.len(), 2, "{tag}: {summary:?}");
                    assert!(patch.contains(k), "{tag}: {patch}");
                    // Verify finds nothing. `using enum E;` is no unit, so what it
                    // declares counts as left in the old namespace although `E` stays.
                    // It says the same if the policy keeps `E`.
                    assert_eq!(stale(&report), ["legacy::E", "legacy::a"], "{tag}: {report:?}");
                    let found = get_field(&report, "findings").unwrap();
                    assert_eq!(get_u64(found, "total"), Some(0), "{tag}: {report:?}");
                } else {
                    assert_eq!(patch, "", "{tag}");
                    let [frozen] = rows(&summary, "frozen_observers") else {
                        panic!("{tag}: {summary:?}")
                    };
                    assert_eq!(get_str(frozen, "cause"), Some("verify_rejected"), "{tag}");
                }
            }
        }
    }
}
