//! WP-574. Images written by hand. One that moves some declarations of an entity
//! and leaves its others is refused through the list of what the rule left out,
//! and only through it: no finding compares the two sides. An unnamed declaration
//! of the same content on two sides reads the same there, so the report cannot
//! tell the two apart, and neither may be waived (`spec/verify.md` §2.3;
//! `spec/migrate.md` §2.2).
use super::*;

/// Clang compiles and links `files` of `side`.
fn links(f: &Fixture, side: &str, files: &[(&str, &str, &str)]) -> bool {
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++17").args(files.iter().map(|(name, ..)| f.path(side).join(name)));
    clang.arg("-o").arg(f.path(side).join("program")).output().unwrap().status.success()
}

/// The program links before and not after, yet every reader of the image
/// parses and has no finding; the image is refused by `name`,
/// reached both through the rule and as kept, alone.
fn refused_only_as_kept_and_moved(tag: &str, files: &[(&str, &str, &str)], name: &str) {
    let before: Vec<(&str, &str)> = files.iter().map(|(file, text, _)| (*file, *text)).collect();
    let after: Vec<(&str, String)> =
        files.iter().map(|(file, _, text)| (*file, (*text).to_owned())).collect();
    let text = format!("relocate legacy => :: acme\nkept {name}\n");
    let (f, plan) = declared_run(tag, &before, &after, &text);
    assert!(links(&f, "s", files) && !links(&f, "post", files));
    let (out, report) = verify_declared(&f, &plan);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(u64_at(&report, "findings.total"), 0, "{out:?}");
    let [row] = get(&report, "agreement.stale").as_array().unwrap() else { panic!("{out:?}") };
    assert_eq!((u64_at(row, "direct"), u64_at(row, "kept_via")), (0, 1), "{out:?}");
    let [entity] = get(row, "entities").as_array().unwrap() else { panic!("{out:?}") };
    assert_eq!(str_at(entity, "how"), "kept_via");
    assert_eq!(str_at(entity, "name"), name.replace("legacy", "acme"));
}

/// The program does not link: `a.cpp` keeps `legacy::e` and `b.cpp` calls `acme::e`.
#[test]
fn wp574_a_definition_that_stays_without_its_declaration_is_refused() {
    refused_only_as_kept_and_moved(
        "wp574-definition",
        &[
            (
                "a.cpp",
                "namespace legacy { int e() { return 4; } }\nint g();\nint main() { return g(); }\n",
                "namespace legacy { int e() { return 4; } }\nint g();\nint main() { return g(); }\n",
            ),
            (
                "b.cpp",
                "namespace legacy { int e(); int h() { return 0; } }\nint g() { return legacy::e(); }\n",
                "namespace acme { int e(); int h() { return 0; } }\nint g() { return acme::e(); }\n",
            ),
        ],
        "legacy::e()",
    );
}

/// The program does not link: `a.cpp` calls `legacy::e`, which `b.cpp` no longer defines.
#[test]
fn wp574_a_declaration_that_stays_without_its_definition_is_refused() {
    refused_only_as_kept_and_moved(
        "wp574-declaration",
        &[
            (
                "a.cpp",
                "namespace legacy { int e(); }\nint main() { return legacy::e(); }\n",
                "namespace legacy { int e(); }\nint main() { return legacy::e(); }\n",
            ),
            (
                "b.cpp",
                "namespace legacy { int e() { return 4; } }\n",
                "namespace acme { int e() { return 4; } }\n",
            ),
        ],
        "legacy::e()",
    );
}

/// A using-directive that stays while its user moves unqualified: the image builds, but
/// `E` is now the global one. The user's own binding changes, so verify finds it. This
/// is why the copies of a directive are tied and their users requalified.
#[test]
fn wp574_a_directive_left_behind_by_its_user_is_found() {
    let head = "struct E { char c[2]; };\n\
                namespace legacy { namespace n1 { struct E { char c[1]; }; } }\n\
                namespace legacy { using namespace n1; }\n\
                namespace acme { int other(); }\n";
    let image = |ns: &str, name: &str| {
        format!(
            "{head}namespace {ns} {{ int user() {{ return sizeof({name}); }} }}\n\
             int main() {{ return {ns}::user(); }}\n"
        )
    };
    let before = image("legacy", "E");
    for (tag, name, verdict) in
        [("left", "E", "not_verified"), ("requalified", "::legacy::n1::E", "verified")]
    {
        let (f, plan) = declared_run(
            &format!("wp574-directive-{tag}"),
            &[("m.cpp", &before)],
            &[("m.cpp", image("acme", name))],
            "relocate legacy::user() => acme :: user\n",
        );
        assert!(links(&f, "post", &[("m.cpp", "", "")]), "{tag}");
        let (out, report) = verify_declared(&f, &plan);
        assert_verdict(&out, &report, verdict);
        assert_eq!(u64_at(&report, "findings.total") > 0, tag == "left", "{out:?}");
    }
}
