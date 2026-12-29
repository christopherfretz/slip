//! WP-630 (`docs/wp/WP-630.md`): a member access whose qualifier starts with, or ends
//! in, an alias of a class or a class template. Every end is that of Kiln `93c1f65b6`.
use super::wp630_kiln_pin::{ENGINE, LADDERS, first_rejected, run};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp636_stays::stays;
use super::*;

const DECLARED: &str = "namespace legacy {\nstruct Base { int m() { return 4; } };\n\
    using AL = Base;\ntemplate <class T> struct TB { int k() { return 4; } };\n\
    template <class T> using AT = TB<T>;\n}\n";
/// The destination is already open and has another `AL` and another `AT`.
const OTHER: &str = "namespace acme {\nstruct Oth { int m() { return 9; } };\nusing AL = Oth;\n\
    template <class T> struct OTB { int k() { return 9; } };\n\
    template <class T> using AT = OTB<T>;\n}\n";

/// The class `C` with base `T`, the class `ND` with two known bases, an object of a
/// local class, or an object of dependent type, which calls a member through
/// `qualifier` and `name`. With it the call that returns the member's value.
fn carrier(form: &str, qualifier: &str, name: &str) -> (String, &'static str) {
    let member =
        if name.starts_with('A') && !name.contains('<') || name == "Base" { "m" } else { "k" };
    let named = format!("{qualifier}{name}::{member}()");
    match form {
        "base" => (
            format!("template <class T> struct C : T {{ int g() {{ return this->{named}; }} }};"),
            if member == "m" { "C<legacy::Base>{}.g()" } else { "C<legacy::TB<int>>{}.g()" },
        ),
        "known" => (
            format!(
                "template <class T> struct ND : legacy::Base, legacy::TB<T> {{\n\
                 int g() {{ return this->{named}; }}\n}};"
            ),
            "ND<int>{}.g()",
        ),
        "local" => (
            format!(
                "template <class T> int g(T) {{\n\
                 struct L : legacy::Base {{}} l;\nreturn l.{named};\n}}"
            ),
            "g(1)",
        ),
        "object" => {
            (format!("template <class T> int g(T t) {{ return t.{named}; }}"), "g(legacy::Base{})")
        }
        _ => unreachable!("{form}"),
    }
}

fn moved(tag: &str, standard: &str, source: &str, dependency: &str) -> String {
    let (patch, report, summary) = run(tag, standard, ENGINE, source, dependency);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    wp343_verified(tag, &report, &patch);
    patch
}

/// The name is written without its namespace, in a class that moves along with what it
/// names. It needs no edit, and the class moves around it.
#[test]
fn wp630_a_bare_alias_of_a_class_moves_with_its_class() {
    for (form, name) in [
        ("base", "AL"),
        ("base", "AT<int>"),
        ("known", "AL"),
        ("known", "TB<T>"),
        ("base", "Base"),
        ("known", "Base"),
        ("object", "AL"),
        ("local", "AL"),
    ] {
        let (class, result) = carrier(form, "", name);
        let source = format!(
            "{DECLARED}namespace legacy {{\n{class}\n}}\n\
             int main() {{ return legacy::{result}; }}\n"
        );
        for standard in ["c++20", "c++23"] {
            let tag = format!("bare-{form}-{name}-{standard}").replace(['<', '>'], "-");
            let patch = moved(&tag, standard, &source, "");
            assert!(
                patch.contains(&format!("+int main() {{ return acme::{}", &result[..1])),
                "{tag}: {patch}"
            );
        }
    }
}

/// The alias stays in a read-only header, and the destination has another one of the
/// name. The moved class has to name the one that stays.
#[test]
fn wp630_a_bare_alias_that_stays_is_respelled() {
    let dependency = format!("{DECLARED}{OTHER}");
    for (form, written) in [("known", "this->::legacy::AL::m()"), ("local", "l.::legacy::AL::m()")]
    {
        let (class, result) = carrier(form, "", "AL");
        let source = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{\n{class}\n}}\n\
             int main() {{ return legacy::{result}; }}\n"
        );
        for standard in ["c++20", "c++23"] {
            let tag = format!("stays-{form}-{standard}");
            let patch = moved(&tag, standard, &source, &dependency);
            assert!(patch.contains(written), "{tag}: {patch}");
        }
    }
}

/// `legacy::AL` on an object whose class has the known base `Base`: the proposal comes
/// from what the template's definition finds, and the judged image is right.
#[test]
fn wp630_a_qualified_alias_of_a_known_base_moves() {
    for (form, object) in [("known", "this->"), ("local", "l.")] {
        let (class, result) = carrier(form, "legacy::", "AL");
        let source = format!("{DECLARED}{class}\nint main() {{ return {result}; }}\n");
        for standard in ["c++20", "c++23"] {
            let tag = format!("alias-{form}-{standard}");
            let patch = moved(&tag, standard, &source, "");
            assert!(patch.contains(&format!("{object}acme::AL::m()")), "{tag}: {patch}");
        }
    }
}

/// Limits, one program for each reason, and each of the four forms with `legacy::`. The
/// name depends on the template's argument, no spelling is proposed for it, and the
/// judged image without one does not build. What the name says stays, and the rest moves
/// (WP-884, or WP-938 if the error is at the name and not at its qualifier). If the class that has the name stays, it is all that the control keeps back.
#[test]
fn wp630_a_dependent_alias_of_a_class_is_not_respelled() {
    let gcc = both_gcc();
    let undeclared = "use of undeclared identifier 'legacy'";
    // Before the pin of WP-802 these two were `undeclared` too. clang++ 19 gives both.
    let template = "use 'template' keyword to treat 'AT' as a dependent template name";
    let known_template = "use 'template' keyword to treat 'TB' as a dependent template name";
    let both = format!("{DECLARED}{OTHER}");
    let include = "#include \"dep/dep.h\"\n";
    for (tag, form, qualifier, name, space, dependency, message) in [
        ("base-alias", "base", "legacy::", "AL", "", "", undeclared),
        ("base-template", "base", "legacy::", "AT<int>", "", "", template),
        ("known-template", "known", "legacy::", "TB<T>", "", "", known_template),
        ("object-alias", "object", "legacy::", "AL", "", "", undeclared),
        ("stays", "base", "", "AL", "legacy", DECLARED, "use of undeclared identifier 'AL'"),
        ("stays-template", "known", "", "TB<T>", "legacy", DECLARED, known_template),
        (
            "stays-other",
            "base",
            "",
            "AL",
            "legacy",
            &both,
            "'acme::Oth::m' is not a member of class 'C<Base>'",
        ),
    ] {
        let (class, result) = carrier(form, qualifier, name);
        let declared = if dependency.contains("legacy") { "" } else { DECLARED };
        let class = if space.is_empty() {
            format!("{class}\nint main() {{ return {result}; }}\n")
        } else {
            format!(
                "namespace {space} {{\n{class}\n}}\nint main() {{ return {space}::{result}; }}\n"
            )
        };
        let source = format!("{include}{declared}{class}");
        let tag = format!("limit-{tag}");
        let (patch, report, summary, values) =
            migrated_with(&gcc, &tag, "c++23", ENGINE, &source, dependency);
        assert_eq!(first_rejected(&tag, &summary), [("diagnostic", message)], "{tag}");
        let stop = get_str(&summary, "stop_reason");
        assert!(values.iter().flatten().all(|value| *value == 4), "{tag}: {values:?}");
        if !space.is_empty() {
            let kept = if form == "known" { "legacy::ND" } else { "legacy::C" };
            assert_eq!(stays(&summary), [(vec![kept], "diagnostic", vec!["a.cpp"])], "{tag}");
            assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
            continue;
        }
        let kept = format!("legacy::{}", name.split('<').next().unwrap());
        let why = if message == undeclared { "refuted_name" } else { "diagnosed_name" };
        assert_eq!(stays(&summary), [(vec![&*kept], why, vec!["a.cpp"])], "{tag}");
        assert_eq!((stop, values.len()), (Some("refusal_free"), 2), "{tag}: {patch}");
        wp343_verified(&tag, &report, &patch);
    }
}

/// The name is written without a qualifier, and the namespace that its template moves to
/// has another alias `AL`. The engine rejects that image and lets the template stay
/// (WP-636). From there the name can be written with the alias that moved, and the rest is
/// published. The same end in each standard, and the ladders publish nothing.
///
/// KNOWN LOSS (WP-938): the error is at `m`, which the source found in `Base`. So `Base`
/// stays first. That cures nothing, and the template alone would be enough.
#[test]
fn wp630_an_alias_that_the_destination_hides_moves_when_its_template_stays() {
    let gcc = both_gcc();
    let hidden = OTHER.replace("namespace acme {", "namespace acme::sub {");
    let (class, result) = carrier("known", "", "AL");
    let source = format!(
        "#include \"dep/dep.h\"\n{DECLARED}namespace legacy::sub {{\n{class}\n}}\n\
         int main() {{ return legacy::sub::{result}; }}\n"
    );
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            let tag = format!("hidden-alias-{mode}-{standard}");
            let (patch, report, summary, values) =
                migrated_with(&gcc, &tag, standard, options, &source, &hidden);
            let (stop, row) = (get_str(&summary, "stop_reason"), vec![4; gcc.len() + 1]);
            if mode == "ladders" {
                assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
                assert!(values.iter().all(|value| *value == row), "{tag}: {values:?}");
                continue;
            }
            let message = "'acme::sub::Oth::m' is not a member of class 'ND<int>'";
            assert_eq!(first_rejected(&tag, &summary), [("diagnostic", message)], "{tag}");
            let kept = stays(&summary);
            let [(first, "diagnosed_name", _), (units, "diagnostic", _)] = &kept[..] else {
                panic!("{tag}: {kept:?}")
            };
            assert_eq!((&first[..], &units[..]), (&["legacy::Base"][..], &["legacy::sub::ND"][..]));
            assert_eq!(stop, Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            assert!(patch.contains("this->::acme::AL::m()"), "{tag}: {patch}");
            assert_eq!(values, [row.clone(), row], "{tag}");
        }
    }
}
