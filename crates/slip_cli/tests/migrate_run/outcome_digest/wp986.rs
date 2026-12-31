//! WP-986, `spec/landed/migrate/WP-986.md`: a using-declaration that both namespaces have
//! is no collision, and a refused move is told in the front end's words. Clang compiles
//! where a compiler runs.
use super::super::emitted_images::gccs;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
/// `~` and the six others of a library for bit masks.
const SEVEN: [&str; 7] = ["~", "|", "&", "^", "|=", "&=", "^="];

/// A namespace with operator templates for each enumeration that has the enumerator
/// `trait_name`, as a library for bit masks has them. An `enum class` has no other `~`.
/// Its value depends on the enumeration.
fn library(namespace: &str, trait_name: &str, operators: &[&str]) -> String {
    let mut out = format!(
        "namespace {namespace} {{
template <bool B, class T> struct only {{}};
template <class T> struct only<true, T> {{ using type = T; }};
template <class E, class = void> struct is_mask {{ static constexpr bool value = false; }};
template <class E> struct is_mask<E, decltype(void(E::{trait_name}))> {{
  static constexpr bool value = true;
}};
template <class E> using mask = typename only<is_mask<E>::value, E>::type;\n"
    );
    let templates = operators.iter().map(|operator| {
        let rest = match operator.strip_suffix('=') {
            Some(op) => format!(
                "&operator{operator}(E &a, E b) {{ return a = E(unsigned(a) {op} unsigned(b)); }}"
            ),
            None if *operator == "~" => {
                format!("operator~(E a) {{ return E(~unsigned(a) & unsigned(E::{trait_name})); }}")
            }
            None => format!(
                "operator{operator}(E a, E b) {{ return E(unsigned(a) {operator} unsigned(b)); }}"
            ),
        };
        format!("template <class E, class = mask<E>> constexpr E {rest}\n")
    });
    out.extend(templates);
    out + "}\n"
}

/// The macro `OPS`: a using-declaration of each operator of `namespace`.
fn macro_of(namespace: &str, operators: &[&str]) -> String {
    let using = operators.iter().map(|op| format!(" using ::{namespace}::operator{op};"));
    format!("#define OPS{}\n", using.collect::<String>())
}

/// What is in the destination, and what is in the namespace that moves: an enumeration
/// and a function with `~` on it.
fn sides(there: &str, here: &str, traits: [&str; 2]) -> [String; 2] {
    [
        format!(
            "namespace acme {{
{there}
enum class A {{ x = 1, y = 2, {} = 3 }};
inline int a(A v) {{ return int(~v); }}
}}\n",
            traits[0]
        ),
        format!(
            "namespace legacy {{
{here}
enum class B {{ x = 1, y = 2, z = 4, {} = 7 }};
inline int b(B v) {{ return int(~v); }}
}}
int main() {{ return acme::a(acme::A::x) + legacy::b(legacy::B::x) - 8; }}\n",
            traits[1]
        ),
    ]
}

/// `m.cpp` reads what the destination has from `there.h`.
fn in_two_files(tag: &str, there: &str, main: &str) -> Case {
    let there = format!("#pragma once\n{there}");
    let main = format!("#include \"there.h\"\n{main}");
    Case::new(&format!("wp986-{tag}"), &[("there.h", &there), ("m.cpp", &main)])
}

/// The merge check takes the two using-declarations as one that is repeated. The digest is
/// equal and publishes the patch without a compiler. The compiled comparison agrees, and
/// the image gives the value of the source: each function has the operator of its own
/// enumeration.
fn repeated(tag: &str, there: &str, main: &str) {
    let case = in_two_files(tag, there, main);
    for standard in STANDARDS {
        for cross in [false, true] {
            let options = [&FIRST[..], if cross { &[CROSS] } else { &[] }].concat();
            let by = |tools: &Path| {
                let compiler = if cross { clang().path } else { failing(tools) };
                compiler.display().to_string()
            };
            let ended = run_at(tag, &case, by, &options, (standard, "\"-c\""));
            assert_eq!(ended.code, 0, "{}: {}", ended.ran.at, ended.out);
            moved(&ended.ran, &clang(), standard, [0, 0]);
            assert!(ended.conflicts.is_none(), "{}", ended.ran.at);
            assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
            assert_eq!(ended.table("accepted", "equal"), 1, "{}", ended.out);
            assert_eq!((ended.reasons(), refusals(&ended)), (vec![], vec![]));
            // The compiler was asked if it was to be.
            let by_digest_alone = Some(u64::from(!cross));
            assert_eq!(ended.count("front_end_reading_only"), by_digest_alone, "{}", ended.out);
            assert!(ended.ran.patch.contains("\n+namespace acme {\n"), "{}", ended.ran.patch);
            assert!(ended.ran.patch.contains("acme::b(acme::B::x)"), "{}", ended.ran.patch);
        }
    }
}

/// The class and the label of a collision in the list.
const CONFLICT: [&str; 2] = ["collision/declaration", "conflict"];

/// `map_refusals`: each kind with its readers.
fn refusals(ended: &Ended) -> Vec<(&str, u64)> {
    let rows = rows(&ended.ran.summary, "map_refusals").iter();
    rows.map(|of| (get_str(of, "kind").unwrap(), get_u64(of, "count").unwrap())).collect()
}

/// The front end refuses the move of the one reader with `text`, which names what is at
/// `places`, and the summary counts it as `kind`. Nothing is published without a compiler.
/// With `listed` an item of the list has the text too, with this class and label: verify's
/// records do not refuse the reader.
fn refused(
    tag: &str,
    (there, main): (&str, &str),
    kind: &str,
    (text, places): (&str, [&str; 2]),
    listed: Option<[&str; 2]>,
) {
    let case = in_two_files(tag, there, main);
    for standard in STANDARDS {
        let by = |tools: &Path| failing(tools).display().to_string();
        let ended = run_at(tag, &case, by, &FIRST, (standard, "\"-c\""));
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}: {}", ended.ran.at, ended.out);
        assert_eq!(ended.count("decided_by_digest"), Some(0), "{}", ended.out);
        let refused = placed(&ended, text, &places);
        assert_eq!(ended.reasons(), [refused.as_str()], "{}", ended.ran.at);
        assert_eq!(refusals(&ended), [(kind, 1)], "{}", ended.ran.at);
        let items = rows(ended.conflicts.as_ref().unwrap(), "items").iter();
        let unknown: Vec<_> = items.filter(|item| what(item)[1] == "digest_unknown").collect();
        assert_eq!(unknown.len(), usize::from(listed.is_some()), "{}: {unknown:?}", ended.ran.at);
        for item in unknown {
            assert_eq!(Some([what(item)[0], get_str(item, "label").unwrap()]), listed);
            let refused = placed_in("", text, &places);
            let message = format!("the outcome digest is unknown: {refused}");
            assert_eq!(get_str(item, "message"), Some(&*message), "{}", ended.ran.at);
        }
    }
}

/// §3. A macro of a library writes the same using-declaration into both namespaces.
#[test]
fn wp986_a_using_declaration_of_both_namespaces_is_equal() {
    let [there, main] = sides("OPS", "OPS", ["MASK"; 2]);
    let there = library("o", "MASK", &["~"]) + &macro_of("o", &["~"]) + &there;
    repeated("base", &there, &main);
}

/// The same with seven operators, each of which both functions use.
#[test]
fn wp986_seven_using_declarations_of_both_namespaces_are_equal() {
    let uses = |of: &str| {
        format!(
            "{{ v |= {of}::y; v &= ~{of}::x; v ^= {of}::x; \
             return int((v | {of}::x) & (v ^ {of}::y)) + int(~v); }}"
        )
    };
    let [there, main] = sides("OPS", "OPS", ["MASK"; 2]);
    let there = there.replace("{ return int(~v); }", &uses("A"));
    let main = main.replace("{ return int(~v); }", &uses("B")).replace("- 8", "- 6");
    let there = library("o", "MASK", &SEVEN) + &macro_of("o", &SEVEN) + &there;
    repeated("seven", &there, &main);
}

/// The operator is in a namespace of the destination itself.
#[test]
fn wp986_a_using_declaration_of_what_the_destination_has_is_equal() {
    let [there, main] = sides("OPS", "OPS", ["MASK"; 2]);
    let library = format!("namespace acme {{ {} }}\n", library("detail", "MASK", &["~"]));
    let there = library + &macro_of("acme::detail", &["~"]) + &there;
    repeated("nested", &there, &main);
}

/// The destination has the using-declaration twice before the move.
#[test]
fn wp986_a_using_declaration_that_the_destination_has_twice_is_equal() {
    let [there, main] = sides("OPS\nOPS", "OPS", ["MASK"; 2]);
    let there = library("o", "MASK", &["~"]) + &macro_of("o", &["~"]) + &there;
    repeated("twice", &there, &main);
}

/// Known limit, not of the digest: where one file has both using-declarations, verify's
/// records miss one in the image and refuse the reader. The digest is equal and overrules
/// them (WP-979). Without a digest nothing is published.
#[test]
fn wp986_known_limit_two_using_declarations_of_one_file_are_refused_by_the_records() {
    let [there, main] = sides("OPS", "OPS", ["MASK"; 2]);
    let main = library("o", "MASK", &["~"]) + &macro_of("o", &["~"]) + &there + &main;
    let case = program("wp986-one-file", &main);
    let gccs = gccs("wp986_known_limit_two_using_declarations_of_one_file");
    for standard in STANDARDS {
        let by = |tools: &Path| failing(tools).display().to_string();
        let ended = run_at("one-file", &case, by, &FIRST, (standard, "\"-c\""));
        assert_eq!(ended.code, 0, "{}: {}", ended.ran.at, ended.out);
        for compiler in [clang()].iter().chain(&gccs) {
            moved(&ended.ran, compiler, standard, [0, 0]);
        }
        assert_eq!(ended.table("refused", "equal"), 1, "{}", ended.out);
        assert_eq!(ended.count("decided_by_digest_over_records"), Some(1), "{}", ended.out);
        assert!(ended.reasons().is_empty(), "{:?}", ended.reasons());

        let by = |_: &Path| clang().path.display().to_string();
        let ended = run_at("one-file", &case, by, &[], (standard, "\"-c\""));
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
        let items = rows(ended.conflicts.as_ref().unwrap(), "items");
        assert_eq!(items.len(), 2, "{items:?}");
        for item in items {
            assert_eq!(what(item), ["proof", "Removed"], "{item:?}");
        }
    }
}

/// The opposite: the two name other templates. Both can stand in one namespace if no
/// enumeration is for both, and the front end refuses the move.
#[test]
fn wp986_using_declarations_of_two_templates_are_a_clash() {
    let [there, main] = sides("using ::o::operator~;", "using ::p::operator~;", ["MASK", "OTHER"]);
    let there = library("o", "MASK", &["~"]) + &library("p", "OTHER", &["~"]) + &there;
    let text = "DestinationCollision Clash: `legacy::operator~` and `acme::operator~`";
    let said = (text, ["m.cpp:3", "there.h:23"]);
    refused("different", (&there, &main), "Clash", said, Some(CONFLICT));
}

/// Where both templates take the enumeration, the image is not even a program.
#[test]
fn wp986_using_declarations_of_two_templates_for_one_type_are_an_error() {
    let [there, main] = sides("using ::o::operator~;", "using ::p::operator~;", ["MASK"; 2]);
    let there = library("o", "MASK", &["~"]) + &library("p", "MASK", &["~"]) + &there;
    let case = in_two_files("ambiguous", &there, &main);
    for standard in STANDARDS {
        let by = |tools: &Path| failing(tools).display().to_string();
        let ended = run_at("ambiguous", &case, by, &FIRST, (standard, "\"-c\""));
        assert_eq!(what(ended.refused()), ["spelling", "sema_ovl_ambiguous_oper_unary"]);
        assert_eq!(ended.reasons(), ["image: UnitHasErrors"]);
    }
}

/// §1. Two declarations that do not agree. The image is a program, but its `g` does not
/// return: the caller has other code.
#[test]
fn wp986_a_declaration_that_does_not_agree_is_a_clash() {
    refused(
        "noreturn",
        (
            "namespace acme { __attribute__((noreturn)) void g(); }\n",
            "namespace legacy { void g() { throw 3; } }
int main() { try { legacy::g(); } catch (int v) { return v - 3; } return 1; }\n",
        ),
        "Clash",
        ("DestinationCollision Clash: `legacy::g()` and `acme::g()`", ["m.cpp:2", "there.h:2"]),
        None,
    );
}

/// §1. Two entities of the source are one in the image.
#[test]
fn wp986_two_entities_that_become_one_are_named() {
    refused(
        "one-function",
        (
            "namespace acme { int g(); }\n",
            "namespace legacy { int g() { return 3; } }\nint main() { return legacy::g() - 3; }\n",
        ),
        "OneEntity",
        (
            "DestinationCollision OneEntity(Function): `legacy::g()` and `acme::g()`",
            ["m.cpp:2", "there.h:2"],
        ),
        None,
    );
    refused(
        "one-alias",
        (
            "namespace third { inline int g() { return 3; } }
namespace acme { namespace t = third; }\n",
            "namespace legacy { namespace t = third; inline int g() { return t::g(); } }
int main() { return legacy::g() - 3; }\n",
        ),
        "OneEntity",
        (
            "DestinationCollision OneEntity(NamespaceAlias): `legacy::t` and `acme::t`",
            ["m.cpp:2", "there.h:3"],
        ),
        Some(CONFLICT),
    );
}

/// §1. A specialization that comes to stand beside another template of the name. The text
/// has the name of its own template as well.
#[test]
fn wp986_a_specialization_beside_another_template_names_its_own() {
    refused(
        "rebind",
        (
            "namespace acme { template <class T> int t(T *) { return 1; } }\n",
            "namespace legacy {
template <class T> int t(T) { return 2; }
template <> int t(char) { return 3; }
}
int main() { return legacy::t('a') - 3; }\n",
        ),
        "SpecializationMayRebind",
        (
            "DestinationCollision SpecializationMayRebind: `legacy::t<char>(char)` and \
             `acme::t`, primary `legacy::t`",
            ["m.cpp:4", "there.h:2"],
        ),
        Some(CONFLICT),
    );
}
