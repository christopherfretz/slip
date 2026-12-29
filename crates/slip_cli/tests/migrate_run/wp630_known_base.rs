//! WP-630 (`docs/wp/WP-630.md`): a qualifier after `.` or `->` that a specialization can
//! look up again, on an object whose class the definition knows.
use super::built::{gcc, with_linker};
use super::wp584_compilers::code_at;
use super::wp630_kiln_pin::{ENGINE, LADDERS, LADDERS_20, refused, run, stale};
use super::wp636_stays::{lost, refused_an_image};
use super::*;
use std::io::Write as _;

/// The judged engine and the site ladders move a name `legacy::In::Base` after `.` or `->`
/// when the class is a known base of the object, although the object's type is
/// dependent. `this` in a class template with a dependent base beside it, and an object
/// of a local class of a template, are the two carriers.
///
/// Each program moves as a whole, `slip verify` says `verified`, and the image returns
/// 4 as before, with Clang and GCC. That is the answer of Kiln `93c1f65b6`.
///
/// `301d44dbb` gave such a name no lookup route (Kiln's WP-5523) and nothing in its
/// place. It kept `legacy::`, and the engine rejected each image (`use of undeclared
/// identifier 'legacy'`). Kiln's WP-5764 records what the definition finds, and the
/// judge may try it. The ladders published some with the old name and an alias, and
/// nothing where `legacy` also has a namespace alias or a using-directive for `In`, or
/// `In` is inline.
///
/// The ordinary mode has no judge. It publishes nothing for any of them.
#[test]
fn wp630_a_known_base_behind_a_dependent_object_moves_in_the_engine() {
    let nested = "namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\n";
    let inline = nested.replace("namespace In", "inline namespace In");
    let direct = "namespace legacy { struct Base { int m() { return 4; } }; }\n";
    let every = &["c++17", "c++20", "c++23"][..];
    let mut ends = Vec::new();
    for (name, declared, base, standards) in [
        ("direct", direct.to_owned(), "legacy::Base", every),
        ("nested", nested.to_owned(), "legacy::In::Base", &["c++23"]),
        (
            "alias",
            format!("{nested}namespace legacy {{ namespace NA = In; }}\n"),
            "legacy::In::Base",
            &["c++23"],
        ),
        (
            "directive",
            format!("{nested}namespace legacy {{ using namespace In; }}\n"),
            "legacy::In::Base",
            &["c++23"],
        ),
        ("inline", inline, "legacy::In::Base", &["c++23"]),
    ] {
        for (carrier, class, result) in [
            (
                "this",
                format!(
                    "template <class T> struct A {{}};\n\
                     template <class T> struct C : A<T>, {base} {{\n\
                     int g() {{ return this->{base}::m(); }}\n}};"
                ),
                "C<int>{}.g()",
            ),
            (
                "local",
                format!(
                    "template <class T> int g(T) {{\n\
                     struct L : {base} {{}} l;\nreturn l.{base}::m();\n}}"
                ),
                "g(1)",
            ),
        ] {
            let source = format!("{declared}{class}\nint main() {{ return {result}; }}\n");
            for standard in standards {
                for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", &[])]
                {
                    let tag = format!("known-base-{carrier}-{name}-{mode}-{standard}");
                    let (patch, report, summary) = run(&tag, standard, options, &source, "");
                    let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
                    if mode == "ordinary" {
                        // Verify withdraws the file where the directive is.
                        let end =
                            if name == "directive" { "verify_rejected" } else { "base_verified" };
                        assert_eq!((stop.as_str(), patch.as_str()), (end, ""), "{tag}");
                        assert_eq!(refused(&summary, "route_unseen"), Some(1), "{tag}");
                        continue;
                    }
                    if stop == "refusal_free" {
                        wp343_verified(&tag, &report, &patch);
                        for line in source.lines().filter(|line| line.contains("legacy")) {
                            let moved = format!("+{}", line.replace("legacy", "acme"));
                            assert!(patch.contains(&moved), "{tag}: `{moved}`:\n{patch}");
                        }
                    }
                    ends.push((tag, stop));
                }
            }
        }
    }
    assert_eq!(ends.len(), 28);
    ends.retain(|(_, stop)| stop != "refusal_free");
    assert!(ends.is_empty(), "nothing is published for {ends:#?}");
}

/// What the front end records for such a name is what the template's definition finds
/// (`spec/ast.md` §18.16.9 of Kiln). A specialization can find something else, so it is
/// good for a proposal whose image is judged and proves no edit. Without a judge the
/// name stays refused (`route_unseen`) and nothing is written.
#[test]
fn wp630_the_definition_context_proves_no_edit() {
    let base = "namespace legacy { struct Base { int m() { return 4; } }; }\n";
    for (carrier, class, result) in [
        (
            "this",
            "template <class T> struct A {};\n\
             template <class T> struct C : A<T>, legacy::Base {\n\
             int g() { return this->legacy::Base::m(); }\n};",
            "C<int>{}.g()",
        ),
        (
            "local",
            "template <class T> int g(T) {\n\
             struct L : legacy::Base {} l;\nreturn l.legacy::Base::m();\n}",
            "g(1)",
        ),
        (
            "object",
            "struct D : legacy::Base {};\n\
             template <class T> int g(T t) { return t.legacy::Base::m(); }",
            "g(D{})",
        ),
    ] {
        let source = format!("{base}{class}\nint main() {{ return {result}; }}\n");
        for standard in ["c++20", "c++23"] {
            let tag = format!("definition-only-{carrier}-{standard}");
            let (patch, _, summary) = run(&tag, standard, &[], &source, "");
            assert_eq!(patch, "", "{tag}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{tag}");
            assert_eq!(refused(&summary, "route_unseen"), Some(1), "{tag}: {summary:?}");
        }
    }
}

/// One migration. The values are Clang's, of the program and of its published image.
fn migrated(
    tag: &str,
    standard: &str,
    options: &[&str],
    source: &str,
    dependency: &str,
) -> (String, Value, Value, Vec<i32>) {
    let (patch, report, summary, values) =
        migrated_with(&[], tag, standard, options, source, dependency);
    (patch, report, summary, values.concat())
}

/// [`migrated`] with GCC as well. For the program and for its image one row each, the
/// values of `others` in their order and Clang's last.
pub(super) fn migrated_with(
    others: &[oracle::Subject],
    tag: &str,
    standard: &str,
    options: &[&str],
    source: &str,
    dependency: &str,
) -> (String, Value, Value, Vec<Vec<i32>>) {
    let values = std::cell::RefCell::new(Vec::new());
    let (patch, report, summary) = wp343_run_standard(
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
            let mut image = vec![None];
            image.extend(vfs.exists().then_some(Some(vfs)));
            for vfs in image {
                // Beside the source, so that it finds the same headers.
                let text = src.join("text.cpp");
                fs::copy(vfs.and_then(only_image).unwrap_or(main.clone()), &text).unwrap();
                let mut row: Vec<_> = others
                    .iter()
                    .map(|gcc| code_at(standard, src, with_linker(gcc), &text).unwrap())
                    .collect();
                row.push(clang_runs_standard(standard, &main, &program, vfs));
                values.borrow_mut().push(row);
            }
        },
    );
    (patch, report, summary, values.into_inner())
}

/// The file that the overlay `vfs` puts in place of `a.cpp`, if the run changed it.
fn only_image(vfs: &Path) -> Option<PathBuf> {
    let overlay = fs::read_to_string(vfs).unwrap();
    let mut images = overlay.split("\"external-contents\": \"").skip(1);
    let image = images.next()?.split('"').next()?;
    assert!(images.next().is_none(), "one image: {overlay}");
    Some(image.into())
}

const HIDDEN: &str = "namespace legacy {\nstruct B { int m() { return 4; } };\n\
                      struct OB { int m() { return 50; } };\nnamespace In { typedef B IB; }\n}\n";
const HIDES_IN: &str = "struct Hides : OB { struct In { typedef OB IB; }; };\nstruct Plain {};\n";
const HIDES_LEGACY: &str = "struct Hides : legacy::OB {\n\
                            struct legacy { typedef ::legacy::OB B; };\n};\nstruct Plain {};\n";

/// The class of the object has a dependent base itself. Clang looks the qualifier up in
/// it at instantiation and finds the member of `Hides`, which leads to 50. What the
/// definition finds is `legacy::B`, and an image that names it returns 4, without a
/// complaint from `slip verify`. So such a name gets no proposal, and the engine rejects
/// the image that has it moved. In `local` and `nested` it then lets the template of the
/// name stay (WP-636), with the name as written, and publishes the rest. In `written`
/// nothing is left to move. With `Plain`, which hides nothing, the same, and there the
/// template could move too. A record of what each specialization finds would tell the
/// two apart (Kiln WP-5770).
///
/// These programs turned round with the pin move: Kiln `93c1f65b6` gave the name a
/// proven route, and the engine published the wrong image.
///
/// `this` keeps its proposal, and here it is right: Clang does not look the qualifier up in
/// the base again. It does so behind some other objects that the front end calls the
/// current instantiation too (`wp630_definition_proposals.rs`, the known wrong ones).
#[test]
fn wp630_a_qualifier_that_a_dependent_base_can_hide_stays_as_written() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    for (form, bases, class) in [
        (
            "local",
            HIDES_IN,
            "template <class T> int f(T) {\n\
             struct L : T, In::IB {} l;\nreturn l.In::IB::m();\n}",
        ),
        (
            "nested",
            HIDES_IN,
            "template <class T> struct O {\nstruct L : T, In::IB {};\n\
             static int g() { L l; return l.In::IB::m(); }\n};\n\
             template <class T> int f(T) { return O<T>::g(); }",
        ),
        (
            "written",
            HIDES_LEGACY,
            "template <class T> int f(T) {\n\
             struct L : T, ::legacy::B {} l;\nreturn l.legacy::B::m();\n}",
        ),
        (
            "this",
            HIDES_IN,
            "template <class T> struct C : T, In::IB {\n\
             int g() { return this->In::IB::m(); }\n};\n\
             template <class T> int f(T) { return C<T>{}.g(); }",
        ),
    ] {
        for base in ["Hides", "Plain"] {
            // `legacy::In` stays, in a header that is only read, or everything moves.
            let (source, dependency) = if form == "written" {
                (format!("{HIDDEN}{bases}{class}\nint main() {{ return f({base}{{}}); }}\n"), "")
            } else {
                let source = format!(
                    "#include \"dep/dep.h\"\nnamespace legacy {{\n{bases}{class}\n}}\n\
                     int main() {{ return legacy::f(legacy::{base}{{}}); }}\n"
                );
                (source, HIDDEN)
            };
            let tag = format!("hides-{form}-{base}");
            for standard in ["c++17", "c++20", "c++23"] {
                let tag = format!("{tag}-{standard}");
                let (patch, report, summary, values) =
                    migrated_with(&gcc, &tag, standard, ENGINE, &source, dependency);
                let stop = get_str(&summary, "stop_reason");
                // GCC looks the qualifier up in the definition alone.
                let clang = if form != "this" && base == "Hides" { 50 } else { 4 };
                let value = [vec![4; gcc.len()], vec![clang]].concat();
                if form == "written" && base == "Hides" {
                    assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
                    refused_an_image(&tag, &summary);
                    assert!(values.iter().all(|row| *row == value), "{tag}: {values:?}");
                    continue;
                }
                assert_eq!(stop, Some("refusal_free"), "{tag}");
                if form == "written" {
                    // The class that the qualifier names stays with it (WP-884).
                    refused_an_image(&tag, &summary);
                    let named = (vec!["legacy::B"], "refuted_name", vec!["a.cpp"]);
                    assert_eq!(wp636_stays::stays(&summary), [named], "{tag}");
                    assert!(!patch.contains("return l."), "{tag}: {patch}");
                    assert_eq!(values, [value.clone(), value], "{tag}");
                    continue;
                }
                wp343_verified(&tag, &report, &patch);
                assert_eq!(values, [value.clone(), value], "{tag}");
                let kept = wp636_stays::stays(&summary);
                if form == "this" {
                    assert!(patch.contains("this->legacy::In::IB::m()"), "{tag}: {patch}");
                    assert_eq!(kept, [], "{tag}");
                    continue;
                }
                let unit = if form == "local" { "legacy::f" } else { "legacy::O" };
                // `Hides` changes what the name finds, and with `Plain` it finds nothing.
                let why = if base == "Hides" { "finding" } else { "diagnostic" };
                let [(units, reason, _)] = &kept[..] else { panic!("{tag}: {kept:?}") };
                assert_eq!((&units[..], *reason), (&[unit][..], why), "{tag}");
                assert!(patch.contains("+namespace acme {"), "{tag}: {patch}");
                assert!(
                    !patch.contains("+return l.") && !patch.contains("-return l."),
                    "{tag}: {patch}"
                );
            }
        }
    }
}

/// GCC 13, if the host has it, and GCC 14.
pub(super) fn both_gcc() -> Vec<oracle::Subject> {
    let gcc13 = oracle::find_subject(&["g++-13"]);
    if gcc13.is_none() {
        // The test harness does not capture a direct write.
        let said = "\nskipped: g++-13: not on PATH\n";
        std::io::stderr().write_all(said.as_bytes()).unwrap();
    }
    gcc13.into_iter().chain(gcc("a qualifier after a member access")).collect()
}

/// The class behind the dependent base has a member class with the name of a namespace,
/// and Clang looks the qualifier up in it at instantiation. GCC 13 and 14 stay with the
/// namespace and return 1 for every spelling. Clang returns:
///
/// | the member is named | `l.legacy::Base` | `l.acme::Base` | `l.::acme::Base` |
/// |---|---|---|---|
/// | `acme`, the new name | 1 | 2 | 1 |
/// | `legacy`, the old name | 2 | 1 | 1 |
///
/// So neither spelling is right for every type, and a global qualifier proves nothing
/// either. `slip verify` says `verified` for both. The name gets no proposal, whether the
/// dependent base stands first or last. With `acme` the engine (WP-884) and the site ladders
/// move the rest and keep `l.legacy::Base::m()`, which a declaration in `legacy` makes
/// valid. With `legacy` both publish nothing.
///
/// These programs turned round with the pin move. At Kiln `93c1f65b6` both modes
/// published `l.acme::Base::m()` and `p->acme::Base::m()`, so Clang's value changed in
/// both rows of the table. That was a known wrong of WP-698's family.
///
/// The refusal is Slip's own today. The front end still reads 1 for `l.acme::Base::m()`
/// (Kiln WP-5792) and does not record what a specialization finds (Kiln WP-5770). Its
/// respelling query is to refuse such a qualifier itself, `DependentMemberQualifier`,
/// with and without the global qualifier. These programs must stay refused then.
#[test]
fn wp630_a_qualifier_that_a_dependent_base_can_hide_is_not_respelled() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    let row = |clang| [vec![1; gcc.len()], vec![clang]].concat();
    for (carrier, bases, object) in [
        ("object", "T, legacy::B, legacy::OB", "return l."),
        ("pointer", "legacy::B, legacy::OB, T", "L *p = &l;\nreturn p->"),
    ] {
        for (member, before) in [("acme", 1), ("legacy", 2)] {
            let source = format!(
                "namespace legacy {{\nstruct B {{ int m() {{ return 1; }} }};\n\
                 struct OB {{ int m() {{ return 2; }} }};\ntypedef B Base;\n}}\n\
                 struct Has {{ struct {member} {{ typedef ::legacy::OB Base; }}; }};\n\
                 template <class T> int f(T) {{\n\
                 struct L : {bases} {{}} l;\n{object}legacy::Base::m();\n}}\n\
                 int main() {{ return f(Has{{}}); }}\n"
            );
            for standard in ["c++17", "c++20", "c++23"] {
                for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
                    let tag = format!("hidden-{member}-{carrier}-{mode}-{standard}");
                    let (patch, report, summary, values) =
                        migrated_with(&gcc, &tag, standard, options, &source, "");
                    let stop = get_str(&summary, "stop_reason");
                    assert_eq!(values[0], row(before), "{tag}");
                    if member == "legacy" {
                        assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
                        if mode == "engine" {
                            refused_an_image(&tag, &summary);
                        }
                        continue;
                    }
                    assert_eq!(stop, Some("refusal_free"), "{tag}");
                    if mode == "engine" {
                        refused_an_image(&tag, &summary);
                        assert!(!patch.contains("acme::Base::m()"), "{tag}: {patch}");
                        assert_eq!(values[1], row(before), "{tag}");
                        continue;
                    }
                    // Verify finds nothing. It calls the using-declaration stale, twice,
                    // as in `wp630_kiln_pin.rs`: the kept name has no lookup route.
                    assert_eq!(stale(&report), ["legacy::Base"; 2], "{tag}: {report:?}");
                    let found = get_field(&report, "findings").unwrap();
                    assert_eq!(get_u64(found, "total"), Some(0), "{tag}: {report:?}");
                    let moved = format!("+struct L : {}", bases.replace("legacy", "acme"));
                    assert!(patch.contains(&moved), "{tag}: {patch}");
                    assert!(!patch.contains("acme::Base::m()"), "{tag}: {patch}");
                    assert_eq!(values[1], row(1), "{tag}");
                }
            }
        }
    }
}

/// A collision with the new name, without a template. The definition's lookup sees the member class
/// `acme` of the base `HasAcme`, and both modes write `x.::acme::In::IB::m()`.
#[test]
fn wp630_a_known_base_that_hides_the_new_name_gets_a_global_qualifier() {
    let gcc = both_gcc();
    let source = "namespace legacy {\nstruct B { int m() { return 1; } };\n\
                  struct OB { int m() { return 2; } };\nnamespace In { typedef B IB; }\n}\n\
                  struct HasAcme { struct acme { struct In { typedef legacy::OB IB; }; }; };\n\
                  struct X : legacy::In::IB, legacy::OB, HasAcme {};\n\
                  int main() {\nX x;\nreturn x.legacy::In::IB::m();\n}\n";
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            let tag = format!("global-destination-{mode}-{standard}");
            let (patch, report, summary, values) =
                migrated_with(&gcc, &tag, standard, options, source, "");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            assert!(patch.contains("+return x.::acme::In::IB::m();"), "{tag}: {patch}");
            let row = vec![1; gcc.len() + 1];
            assert_eq!(values, [row.clone(), row], "{tag}");
        }
    }
}

/// The loss that goes with it. The dependent base hides nothing in any specialization,
/// but its class is not known where the template is defined, itself or one level up. A
/// member class of the template counts as such a base too, whatever its own bases are.
/// Such a name gets no proposal either, and the engine publishes nothing. Kiln
/// `93c1f65b6` moved all three (`refusal_free`, 4 before and after).
///
/// With an ordinary class for the base the engine moved it until Kiln WP-5792, and does
/// not now, for the same message. The front end records what the lookup finds at
/// instantiation since then, and Slip takes no proposal from that. With and without
/// `--judge-rounds` it ends alike. The ladders publish the move of `B` in all four, with
/// the call as written.
#[test]
fn wp630_known_loss_a_harmless_dependent_base_keeps_the_file() {
    let _back_out = back_out::back_out();
    for (level, base) in [("direct", "A<T>"), ("above", "M<T>"), ("member", "P"), ("ordinary", "Z")]
    {
        for standard in ["c++20", "c++23"] {
            let source = format!(
                "namespace legacy {{ struct B {{ int m() {{ return 4; }} }}; }}\n\
                 struct Z {{}};\n\
                 template <class T> struct A {{}};\n\
                 template <class T> struct M : A<T> {{}};\n\
                 template <class T> struct O {{\nstruct P {{}};\n\
                 struct L : {base}, legacy::B {{}};\n\
                 static int g() {{ L l; return l.legacy::B::m(); }}\n}};\n\
                 int main() {{ return O<int>::g(); }}\n"
            );
            for (mode, options) in LOSING_ENGINE {
                let tag = format!("harmless-{level}-{mode}-{standard}");
                let (patch, _, summary) = run(&tag, standard, options, &source, "");
                assert_eq!(lost(&tag, &summary, &patch), [UNKNOWN_LEGACY], "{tag}");
            }
            for (mode, options) in PUBLISHING_LADDERS {
                let tag = format!("harmless-{level}-{mode}-{standard}");
                let (patch, _, summary) = run(&tag, standard, options, &source, "");
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert!(patch.contains(&format!("+struct L : {base}, acme::B {{}};")), "{patch}");
                assert!(patch.contains("\n static int g() { L l; return l.legacy::B::m(); }"));
            }
        }
    }
}

const LOSING_ENGINE: [(&str, &[&str]); 2] =
    [("engine", &["--judged-control"]), ("engine-40", ENGINE)];
/// A closed world too, in which the compiled code decides about a reader (WP-799).
const LOSING_ENGINE_AND_CLOSED: [(&str, &[&str]); 3] =
    [LOSING_ENGINE[0], LOSING_ENGINE[1], ("closed", &["--judged-control", "--closed-world"])];
const PUBLISHING_LADDERS: [(&str, &[&str]); 2] = [("ladders", LADDERS), ("ladders-20", LADDERS_20)];
const UNKNOWN_LEGACY: &str = "diagnostic: use of undeclared identifier 'legacy'";

/// The class of the object has no dependent base as the template writes it, and an
/// explicit specialization of the member class adds one that hides the qualifier.
const SPECIALIZED: &str = "template <class T> struct A {\nstruct P : legacy::B {};\n\
                           static int g() { P p; return p.legacy::B::m(); }\n};\n\
                           template <> struct A<int>::P : BASE, ::legacy::B {};\n\
                           int main() { return A<int>::g(); }\n";

/// Clang finds the member of `Hides` at instantiation, which leads to 50, and an image
/// with `p.acme::B` would return 4. GCC finds the namespace, 4 before and after.
///
/// Known wrong until Kiln WP-5792, which records what each specialization finds: the
/// engine and the ladders published that image, and `slip verify` said `verified`.
#[test]
fn wp802_a_specialization_that_adds_a_hiding_base_is_not_published() {
    let _back_out = back_out::back_out();
    let source = format!("{HIDDEN}{HIDES_LEGACY}{}", SPECIALIZED.replace("BASE", "Hides"));
    for standard in ["c++20", "c++23"] {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            let tag = format!("specialized-Hides-{standard}-{mode}");
            let (patch, _, summary, values) =
                migrated_with(&both_gcc(), &tag, standard, options, &source, "");
            let stop = get_str(&summary, "stop_reason");
            assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
            unmoved(&tag, &values, 4, 50);
        }
    }
}

/// The right twin: the base of the specialization hides nothing, and every compiler
/// returns 4 before and after. The engine published it until Kiln WP-5792. Slip takes no
/// proposal from that record, so the image keeps `p.legacy::B::m()`, which does not
/// compile. The loss is `legacy::B`: with the engine it stays for that name and the rest
/// moves (WP-884). The ladders give the name a using-declaration and publish the rest.
/// A closed world changes nothing: there is no code to compare (WP-799).
#[test]
fn wp802_known_loss_a_specialization_whose_base_hides_nothing() {
    let _back_out = back_out::back_out();
    let source = format!("{HIDDEN}{HIDES_LEGACY}{}", SPECIALIZED.replace("BASE", "Plain"));
    for standard in ["c++20", "c++23"] {
        for (mode, options) in LOSING_ENGINE_AND_CLOSED {
            let tag = format!("specialized-Plain-{standard}-{mode}");
            let (patch, _, summary, values) =
                migrated_with(&both_gcc(), &tag, standard, options, &source, "");
            unmoved(&tag, &values, 4, 4);
            // The class that the name was found to name stays (WP-884).
            let first = format!("a.cpp: {UNKNOWN_LEGACY}");
            assert_eq!(wp636_stays::first_rejection(&summary), [first], "{tag}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            let named = (vec!["legacy::B"], "refuted_name", vec!["a.cpp"]);
            assert_eq!(wp636_stays::stays(&summary), [named], "{tag}");
            assert!(patch.contains("+struct Hides : acme::OB {"), "{tag}: {patch}");
            assert_eq!(values.len(), 2, "{tag}");
        }
        for (mode, options) in PUBLISHING_LADDERS {
            let tag = format!("specialized-Plain-{standard}-{mode}");
            let (patch, _, summary, values) =
                migrated_with(&both_gcc(), &tag, standard, options, &source, "");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert!(patch.contains("+struct P : acme::B {};"), "{tag}: {patch}");
            assert_eq!(values.len(), 2, "{tag}");
            unmoved(&tag, &values, 4, 4);
        }
    }
}

/// Every row of `values` has `gcc` for each GCC and `clang` for Clang, whose own is last.
fn unmoved(tag: &str, values: &[Vec<i32>], gcc: i32, clang: i32) {
    for row in values {
        let (last, others) = row.split_last().unwrap();
        assert_eq!(*last, clang, "{tag}: {values:?}");
        assert!(others.iter().all(|value| *value == gcc), "{tag}: {values:?}");
    }
    assert!(!values.is_empty(), "{tag}");
}

/// `k->AL::m()` names an alias of a class, and an explicit specialization of the member
/// class `K` has a base with an `AL` of its own.
const REBOUND: &str = "#include \"dep/dep.h\"\nnamespace legacy {\n\
                       template <class T> struct Q {\nstruct K : Base {};\n\
                       int g(K *k) { return k->AL::m(); }\n};\n\
                       template <> struct Q<int>::K : Base, OB, Rd {};\n}\n\
                       int main() {\nusing Q = legacy::Q<ARGUMENT>;\n\
                       Q::K k;\nreturn Q{}.g(&k);\n}\n";
const REBINDS: &str = "namespace legacy {\nstruct Base { int m() { return 1; } };\n\
                       using AL = Base;\nstruct OB { int m() { return 2; } };\n\
                       struct Rd { using AL = OB; };\n}\n";

/// Clang finds the `AL` of `Rd` at instantiation, which leads to 2. GCC returns 1. An
/// image with the name in full, `k->::legacy::AL::m()`, would return 1 with each.
///
/// Known wrong until Kiln WP-5792, which records the lookup at instantiation: every mode
/// published that image, and `slip verify` said `verified`.
#[test]
fn wp802_a_specialization_that_rebinds_an_alias_is_not_published() {
    let _back_out = back_out::back_out();
    let source = REBOUND.replace("ARGUMENT", "int");
    for standard in ["c++20", "c++23"] {
        for (mode, options, end) in [
            ("engine", ENGINE, "base_verified"),
            ("ladders", LADDERS, "base_verified"),
            ("ordinary", &[], "refusal_free"),
        ] {
            let tag = format!("rebound-int-{standard}-{mode}");
            let (patch, _, summary, values) =
                migrated_with(&both_gcc(), &tag, standard, options, &source, REBINDS);
            let stop = get_str(&summary, "stop_reason");
            assert_eq!((stop, patch.as_str()), (Some(end), ""), "{tag}");
            unmoved(&tag, &values, 1, 2);
        }
    }
}

/// The right twin: `Q<char>`, whose `K` is not specialized. Every compiler returns 1
/// before and after. The engine and the ordinary mode published it until Kiln WP-5792. In
/// the engine's image `AL` has no declaration, and the ordinary mode refuses to spell the
/// name (`dependent_member_qualifier`). The ladders keep `Q` in `legacy` and move nothing.
/// A closed world changes nothing: the engine's image does not compile, so there is no
/// code to compare (WP-799).
#[test]
fn wp802_known_loss_an_alias_that_no_specialization_rebinds() {
    let _back_out = back_out::back_out();
    let source = REBOUND.replace("ARGUMENT", "char");
    for standard in ["c++20", "c++23"] {
        let migrated = |mode, options| {
            let tag = format!("rebound-char-{standard}-{mode}");
            let (patch, _, summary, values) =
                migrated_with(&both_gcc(), &tag, standard, options, &source, REBINDS);
            unmoved(&tag, &values, 1, 1);
            (tag, patch, summary)
        };
        for (mode, options) in LOSING_ENGINE_AND_CLOSED {
            let (tag, patch, summary) = migrated(mode, options);
            let why = "diagnostic: use of undeclared identifier 'AL'";
            assert_eq!(lost(&tag, &summary, &patch), [why], "{tag}");
        }
        let (tag, patch, summary) = migrated("ordinary", &[]);
        let stop = get_str(&summary, "stop_reason");
        assert_eq!((stop, patch.as_str()), (Some("refusal_free"), ""), "{tag}");
        let refusal = "spell_rejected:dependent_member_qualifier";
        assert_eq!(refused(&summary, refusal), Some(1), "{tag}");
        for (mode, options) in PUBLISHING_LADDERS {
            let (tag, patch, summary) = migrated(mode, options);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert!(patch.contains("+} namespace legacy {  template <class T> struct Q {"));
        }
    }
}

/// A class template with a qualified or a `decltype` argument, as the first name after
/// `.` or `->`, on an object of dependent type and on a local class with a dependent
/// base. Kiln `301d44dbb` removed its route, and no definition-only record says so (to
/// change with Kiln WP-5770). The names in the argument keep theirs. Every mode moves the
/// file, whether the template or what the argument names is in the namespace that moves.
#[test]
fn wp630_a_template_with_a_qualified_argument_after_a_member_access_moves() {
    const X: &str = "template <class T> struct X { static int k() { return sizeof(T); } };";
    const IN: &str = "namespace In { struct Tg { char c[3]; }; inline Tg mk() { return {}; } }";
    for (moves, before, argument, after) in [
        ("template", format!("namespace legacy {{ {X} }}\n{IN}\nusing legacy::X;\n"), "In", "In"),
        ("argument", format!("namespace legacy {{ {IN} }}\n{X}\n"), "legacy::In", "acme::In"),
    ] {
        let source = format!(
            "{before}struct Tag {{ char c[5]; }};\n\
             template <class T> int g(T *d) {{ return d->X<{argument}::Tg>::k(); }}\n\
             template <class T> int e(T *d) {{ return d->X<decltype({argument}::mk())>::k(); }}\n\
             template <class T> int h(T *) {{\n\
             struct L : T, X<{argument}::Tg>, X<Tag> {{}} l;\n\
             return l.X<{argument}::Tg>::k() + l.X<Tag>::k();\n}}\n\
             struct None {{}};\nstruct D : X<{argument}::Tg> {{}};\n\
             int main() {{ D d; None n; return g(&d) + 4 * e(&d) + 16 * h(&n); }}\n"
        );
        for standard in ["c++17", "c++20", "c++23"] {
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", &[])] {
                let tag = format!("template-argument-{moves}-{mode}-{standard}");
                let (patch, report, summary, values) =
                    migrated(&tag, standard, options, &source, "");
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                wp343_verified(&tag, &report, &patch);
                if after != argument {
                    for name in ["d->X<", "d->X<decltype(", "l.X<"] {
                        let name = format!("{name}{after}::");
                        assert!(patch.contains(&name), "{tag}: {name}: {patch}");
                    }
                }
                assert_eq!(values, [143, 143], "{tag}");
            }
        }
    }
}

/// `l.AL::m()` names an alias of a class, without a namespace in front, and the class of
/// `l` has a dependent base `H`: in a function template, and in a class template.
fn hidden_alias(own: &str) -> [(&'static str, String); 2] {
    let head = format!("#include \"dep/dep.h\"\nnamespace legacy {{\nstruct H : OB {{ {own}}};\n");
    let local = "template <class T> int f(T) {\nstruct L : T, legacy::B {} l;\n\
                 return l.AL::m();\n}\n}\nint main() { return legacy::f(legacy::H{}); }\n";
    let member = "template <class T> struct O {\nstruct L : T, legacy::B {};\n\
                  static int g() { L l; return l.AL::m(); }\n};\n}\n\
                  int main() { return legacy::O<legacy::H>::g(); }\n";
    [("local", format!("{head}{local}")), ("member", format!("{head}{member}"))]
}

const ALIAS_BEFORE_A_MEMBER: &str = "namespace legacy {\nstruct B { int m() { return 4; } };\n\
                                     struct OB { int m() { return 50; } };\ntypedef B AL;\n}\n";

/// The compilers differ on the source itself: Clang finds the `AL` of `H` at
/// instantiation, which leads to 50, and GCC 13 and 14 stay with the definition's, 4.
/// `H` moves, the name keeps its text, and the image has the value of the source with
/// each of them.
///
/// Known wrong until Kiln WP-5792, which records the lookup at instantiation. Slip wrote
/// the definition's class in full, `l.::legacy::AL::m()`, and the value changed from 50
/// to 4 with Clang.
#[test]
fn wp802_a_dependent_base_that_hides_an_alias_before_a_member_keeps_its_value() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", &[])] {
        for (class, source) in hidden_alias("typedef OB AL; ") {
            for standard in ["c++17", "c++20", "c++23"] {
                let tag = format!("hidden-alias-{mode}-{class}-{standard}");
                let (patch, report, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, &source, ALIAS_BEFORE_A_MEMBER);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                wp343_verified(&tag, &report, &patch);
                assert!(patch.contains("+struct H : ::legacy::OB"), "{tag}: {patch}");
                assert!(!patch.contains("::legacy::AL"), "{tag}: {patch}");
                assert_eq!(values.len(), 2, "{tag}");
                unmoved(&tag, &values, 4, 50);
            }
        }
    }
}

/// The right twin: `H` has no `AL`, so every compiler finds the definition's and returns
/// 4 before and after. It moves in every mode.
///
/// One loss since the pin of WP-802: `--site-ladders` without `--judge-rounds` publishes
/// nothing for the function template. The image it tries does not compile (`use of
/// undeclared identifier 'AL'`). With `--judge-rounds 20` it is published.
#[test]
fn wp802_a_dependent_base_without_the_alias_before_a_member_moves() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    for (mode, options) in [
        ("engine", ENGINE),
        ("ladders", LADDERS),
        ("ladders-20", &["--site-ladders", "--judge-rounds", "20"]),
        ("ordinary", &[]),
    ] {
        for (class, source) in hidden_alias("") {
            for standard in ["c++17", "c++20", "c++23"] {
                let tag = format!("unhidden-alias-{mode}-{class}-{standard}");
                let (patch, report, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, &source, ALIAS_BEFORE_A_MEMBER);
                unmoved(&tag, &values, 4, 4);
                let stop = get_str(&summary, "stop_reason");
                if (mode, class) == ("ladders", "local") {
                    assert_eq!((stop, patch.as_str()), (Some("base_verified"), ""), "{tag}");
                    continue;
                }
                assert_eq!(stop, Some("refusal_free"), "{tag}");
                wp343_verified(&tag, &report, &patch);
                assert!(patch.contains("+struct H : ::legacy::OB"), "{tag}: {patch}");
            }
        }
    }
}
