//! WP-285 shape axes and offline evidence export. The pins replay these
//! sources through the same `Shape` used by the WP-268 regression suite.

use super::super::wp291_expect_unaccounted_attr;
use super::{EVERYWHERE, MEMBER_POINTERS, Shape, TARGETS, cross};
use std::collections::BTreeMap;

#[path = "wp285_review_followups.rs"]
mod review_followups;
#[path = "wp285_review_neighbours.rs"]
mod review_neighbours;

const FAMILIES: &[&str] =
    &["unav", "sfut", "fut", "bare", "err", "warn", "reinit", "tacq", "tacqs", "ptt", "att", "obs"];
const DIRECT: &[&str] = &["gnu", "cxxgnu", "cxxclang", "pragma"];
const MACROS: &[&str] = &["obj", "call", "pmacro"];
const TEMPLATE_POSITIONS: &[&str] = &[
    "ctmem-first",
    "ctmem-def",
    "ctmem-redb",
    "ctmem-uncalled",
    "fntmpl-first",
    "fntmpl-def",
    "ctspec-def",
    "ctsm-first",
    "ctsm-def",
    "ctsm-redb",
    "ctsm-uncalled",
];
const SPECIALIZATIONS: &[&str] = &["fnspec-first", "fnspec-uncalled"];
const REINIT_MEMBERS: &[&str] = &["mstatic-def", "mconst-def", "mplain-def"];
const PRAGMA_RULES: &[(&[&str], &[&str])] = &[
    (&["rmember", "mmember"], &["mstatic-def", "mplain-def", "memctl-def", "ctmem-def"]),
    (&["renum", "menum"], &["enum-def", "enr-def"]),
    (&["rvar", "mvar"], &["var-first", "var-def", "param-def"]),
    (&["rrecord", "mrecord"], &["rec-first", "rec-def", "union-def", "ctspec-def"]),
];

pub(super) fn pragma_rule(spelling: &str) -> Option<&'static str> {
    match spelling {
        "rmember" | "mmember" => Some("function(is_member)"),
        "renum" | "menum" => Some("enum"),
        "rvar" | "mvar" => Some("variable(unless(is_parameter))"),
        "rrecord" | "mrecord" => Some("record(unless(is_union))"),
        _ => None,
    }
}

pub(super) fn is_pragma_macro(spelling: &str) -> bool {
    spelling == "pmacro" || spelling.starts_with('m') && pragma_rule(spelling).is_some()
}

type ScopedBlock<'a> = dyn Fn(&str, &dyn Fn(&str) -> String) -> String + 'a;

pub(super) fn extra_body(
    shape: &Shape<'_>,
    ns: &str,
    plain: &dyn Fn(&str) -> String,
    block: &ScopedBlock<'_>,
) -> Option<String> {
    let pos = shape.position;
    let call = |expr: &str| format!("int u() {{ return {ns}::{expr}; }}\n");
    let unused = "int u() { return 1; }\n";
    let image = match shape.entity {
        "ctmem" | "ctsm" => {
            let (storage, access) = if shape.entity == "ctsm" {
                ("static ", "X<int>::a()")
            } else {
                ("", "X<int>().a()")
            };
            let member = if pos == "def" { "int a() { return 1; }" } else { "int a();" };
            let class =
                |attr: &str| format!("template<class T> struct X {{ {attr}{storage}{member} }};");
            if matches!(pos, "redb" | "uncalled") {
                plain(&class(""))
                    + &block("template<class T> int X<T>::a() { return 1; }", &|w| {
                        plain(&format!("template<class T> {w} int X<T>::a() {{ return 1; }}"))
                    })
                    + &if pos == "uncalled" { unused.to_owned() } else { call(access) }
            } else {
                block(&class(""), &|w| plain(&class(&format!("{w} ")))) + &call(access)
            }
        }
        "fntmpl" => {
            let rest = if pos == "def" { "int a() { return 1; }" } else { "int a();" };
            block(&format!("template<class T> {rest}"), &|w| {
                plain(&format!("template<class T> {w} {rest}"))
            }) + &call("a<int>()")
        }
        "fnspec" => {
            plain("template<class T> int a();")
                + &block("template<> int a<int>();", &|w| {
                    plain(&format!("template<> {w} int a<int>();"))
                })
                + &if pos == "uncalled" { unused.to_owned() } else { call("a<int>()") }
        }
        "ctspec" => {
            plain("template<class T> struct X { int x = 1; };")
                + &block("template<> struct X<int> { int x = 1; };", &|w| {
                    plain(&format!("template<> struct {w} X<int> {{ int x = 1; }};"))
                })
                + &call("X<int>().x")
        }
        "mstatic" | "mconst" | "mplain" => {
            let (head, qualifier, access) = match shape.entity {
                "mstatic" => ("static ", "", "X::a()"),
                "mconst" => ("", " const", "X().a()"),
                _ => ("", "", "X().a()"),
            };
            let class = |attr: &str| {
                format!("struct X {{ {attr}{head}int a(){qualifier} {{ return 1; }} }};")
            };
            block(&class(""), &|w| plain(&class(&format!("{w} ")))) + &call(access)
        }
        "enum" => {
            block("enum E { e };", &|w| plain(&format!("enum {w} E {{ e }};")))
                + &format!("int u() {{ {ns}::E x = {ns}::e; return x; }}\n")
        }
        "union" => {
            block("union S { int x; };", &|w| plain(&format!("union {w} S {{ int x; }};")))
                + &call("S{1}.x")
        }
        "param" => {
            block("int a(int x) { return x; }", &|w| {
                plain(&format!("int a({w} int x) {{ return x; }}"))
            }) + &call("a(1)")
        }
        "memctl" => {
            block("int a() { return 1; }", &|w| plain(&format!("{w} int a() {{ return 1; }}")))
                + &call("a()")
        }
        _ => return None,
    };
    Some(image)
}

pub(super) fn new_keys() -> Vec<String> {
    let spellings = [DIRECT, MACROS].concat();
    let mut keys = cross(FAMILIES, &spellings, TEMPLATE_POSITIONS, TARGETS);
    keys.extend(cross(&["err", "warn"], &spellings, SPECIALIZATIONS, TARGETS));
    keys.extend(cross(&["reinit"], &spellings, REINIT_MEMBERS, TARGETS));
    keys.extend(cross(FAMILIES, MACROS, EVERYWHERE, TARGETS));
    keys.extend(cross(&["obs"], DIRECT, EVERYWHERE, TARGETS));
    keys.extend(cross(&["ptt", "att"], &["obj", "call"], MEMBER_POINTERS, TARGETS));
    for (spellings, places) in PRAGMA_RULES {
        keys.extend(cross(FAMILIES, spellings, places, TARGETS));
    }
    keys.sort_unstable();
    keys
}

#[test]
#[ignore = "offline regeneration for the three independent compiler lanes"]
fn wp285_export_sources() {
    use std::{env, fs, path::PathBuf};

    let root = PathBuf::from(env::var_os("SLIP_ATTR_EVIDENCE_DIR").expect("evidence directory"));
    fs::create_dir_all(&root).unwrap();
    let keys = new_keys();
    fs::write(root.join("new-keys.txt"), keys.join("\n") + "\n").unwrap();
    for key in legacy_keys().chain(keys) {
        let shape = Shape::parse(&key);
        let case = root.join(&key);
        fs::create_dir_all(case.join("pre")).unwrap();
        fs::create_dir_all(case.join("post")).unwrap();
        fs::write(case.join("pre/m.cpp"), shape.source("legacy", false)).unwrap();
        fs::write(case.join("post/m.cpp"), shape.source("acme", true)).unwrap();
        fs::write(case.join("flags"), format!("--target={}\n", shape.triple())).unwrap();
    }
}

const EVIDENCE: &str = include_str!("../../../../docs/requests/evidence/wp285-attr-shapes.tsv");

struct Evidence<'a> {
    key: &'a str,
    clang: &'a str,
    kiln22: &'a str,
    kiln19: &'a str,
    slip: &'a str,
    clang_error: &'a str,
    kiln22_error: &'a str,
    kiln19_error: &'a str,
    owner: &'a str,
}

impl<'a> Evidence<'a> {
    fn parse(line: &'a str) -> Self {
        let fields: Vec<&str> = line.split('\t').collect();
        let [
            key,
            clang,
            kiln22,
            kiln19,
            slip,
            clang_error,
            kiln22_error,
            kiln19_error,
            _,
            owner,
            _,
        ] = fields[..]
        else {
            panic!("bad WP-285 evidence row: {line}");
        };
        Self { key, clang, kiln22, kiln19, slip, clang_error, kiln22_error, kiln19_error, owner }
    }

    fn wrong_answer(&self) -> bool {
        matches!(self.clang, "SR" | "SC" | "SD") && self.slip == "V"
    }

    fn expected_diagnostic(&self, shape: &Shape<'_>) -> String {
        if self.owner == "WP-284" && self.kiln19 == "SR" {
            self.kiln19_error.to_owned()
        } else if self.kiln22 == "SR" {
            self.kiln22_error.to_owned()
        } else {
            let attribute = shape.attribute().split('(').next().unwrap();
            let shown = super::shown(shape, attribute);
            self.clang_error.replacen(&format!("'{attribute}'"), &format!("'{shown}'"), 1)
        }
    }
}

fn records() -> impl Iterator<Item = &'static str> {
    EVIDENCE.lines().filter(|line| !line.starts_with('#') && !line.starts_with("shape\t"))
}

fn legacy_owners() -> BTreeMap<String, &'static str> {
    let mut pins = BTreeMap::new();
    for pin in super::PINS {
        for key in (pin.keys)() {
            assert!(pins.insert(key, pin.test).is_none());
        }
    }
    pins
}

fn legacy_keys() -> impl Iterator<Item = String> {
    super::EVIDENCE
        .lines()
        .filter(|line| !line.starts_with('#') && !line.starts_with("shape\t"))
        .flat_map(|line| {
            let shape = line.split_once('\t').unwrap().0;
            TARGETS.iter().map(move |target| format!("{shape}-{target}"))
        })
}

fn hash_into(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

#[test]
fn wp285_pins_cover_the_regenerated_evidence() {
    use std::collections::BTreeSet;

    let generated = new_keys();
    let new: BTreeSet<_> = generated.iter().cloned().collect();
    assert_eq!(new.len(), generated.len(), "the new axes generate unique keys");
    let known_legacy = legacy_owners();
    let mut expected: Vec<_> = legacy_keys().chain(generated).collect();
    expected.sort_unstable();
    let observations: Vec<_> = records().map(|line| (line, Evidence::parse(line))).collect();
    let observed: Vec<_> = observations.iter().map(|(_, evidence)| evidence.key).collect();
    assert_eq!(observed, expected, "the regenerated evidence is the full axis cross");

    let mut source_hash = 0xcbf2_9ce4_8422_2325;
    let mut evidence_hash = 0xcbf2_9ce4_8422_2325;
    let mut owners = BTreeMap::new();
    let mut legacy_seen = 0;
    let mut scoped_diagnostics = BTreeMap::new();
    for (data, evidence) in observations {
        let shape = Shape::parse(evidence.key);
        for source in [evidence.key, &shape.source("legacy", false), &shape.source("acme", true)] {
            hash_into(&mut source_hash, source.as_bytes());
            hash_into(&mut source_hash, b"\0");
        }
        hash_into(&mut evidence_hash, data.as_bytes());
        hash_into(&mut evidence_hash, b"\n");
        for compiler in [evidence.clang, evidence.kiln22, evidence.kiln19] {
            assert!(compiler.len() == 2 && compiler.bytes().all(|ch| b"SRCD".contains(&ch)));
        }
        assert!(matches!(evidence.slip, "V" | "N" | "I" | "P"), "{}", evidence.key);
        match (new.contains(evidence.key), evidence.wrong_answer()) {
            (true, true) => {
                assert!(
                    OWNERS.contains(&evidence.owner),
                    "{} needs an ignored owner",
                    evidence.key
                );
                *owners.entry(evidence.owner).or_insert(0_u32) += 1;
                if evidence.clang == "SR" {
                    let diagnostic = evidence.expected_diagnostic(&shape);
                    assert_ne!(diagnostic, "-", "{} needs a diagnostic", evidence.key);
                    if matches!(evidence.owner, "WP-4370" | "WP-4415" | "WP-4450" | "WP-4467")
                        && matches!(shape.spelling, "cxxclang" | "cxxgnu")
                    {
                        let scope =
                            if shape.spelling == "cxxclang" { "'clang::" } else { "'gnu::" };
                        assert!(diagnostic.contains(scope), "{}: {diagnostic}", evidence.key);
                        *scoped_diagnostics.entry(evidence.owner).or_insert(0) += 1;
                    }
                }
            }
            (false, true) => {
                legacy_seen += 1;
                assert_eq!(
                    known_legacy.get(evidence.key).copied(),
                    Some(evidence.owner),
                    "current replay disagrees with the WP-268 pin for {}",
                    evidence.key
                );
            }
            (_, false) => assert_eq!(evidence.owner, "-", "{} is not a wrong answer", evidence.key),
        }
    }
    assert_eq!(legacy_seen, known_legacy.len(), "retain every WP-268 pin");
    assert_eq!(
        scoped_diagnostics,
        BTreeMap::from([("WP-4370", 28), ("WP-4415", 44), ("WP-4450", 16), ("WP-4467", 80)]),
        "expect scoped names for the compatibility-22 C++ attribute diagnostics"
    );
    for (field, computed) in [("sources-fnv1a64", source_hash), ("records-fnv1a64", evidence_hash)]
    {
        let expected = EVIDENCE.lines().find_map(|line| line.strip_prefix(&format!("# {field} ")));
        assert_eq!(expected, Some(format!("{computed:016x}").as_str()), "stale WP-285 {field}");
    }
    assert_eq!(owners.keys().copied().collect::<BTreeSet<_>>(), OWNERS.iter().copied().collect());
}

fn run_pin(owner: &str) {
    let pins: BTreeMap<_, _> = records()
        .map(Evidence::parse)
        .filter(|evidence| evidence.owner == owner)
        .map(|evidence| (evidence.key.to_owned(), evidence))
        .collect();
    assert!(!pins.is_empty(), "{owner}");
    let keys: Vec<_> = pins.keys().cloned().collect();
    super::run_all(&keys, &|shape| {
        let evidence = &pins[shape.key];
        let (out, report) = shape.verify();
        if evidence.clang == "SR" {
            return super::wp268_not_parsed(&out, &report, &evidence.expected_diagnostic(shape));
        }
        expect_changed(shape, &out, &report)
    });
}

/// Both the primary and its called specialisation are observed in the template
/// cases. A finding for a different overload or an extra finding fails the pin.
fn changed_groups(shape: &Shape<'_>) -> &'static [(&'static str, &'static str)] {
    match (shape.entity, shape.position) {
        ("ctmem" | "ctsm", "first" | "def") => {
            &[("changed", "legacy::X::a()"), ("derived_changed", "legacy::X<int>::a()")]
        }
        ("fntmpl", "first" | "def") => &[
            ("changed", "template <class> int legacy::a()"),
            ("derived_changed", "legacy::a<int>()"),
        ],
        ("fn", _) => &[("changed", "legacy::a()")],
        ("mplain" | "mstatic", "def") => &[("changed", "legacy::X::a()")],
        ("var", _) => &[("changed", "legacy::v")],
        _ => panic!("no changed group expected for {}", shape.key),
    }
}

fn expect_changed(
    shape: &Shape<'_>,
    out: &super::Out,
    report: &slip_model::json::Value,
) -> Result<(), String> {
    expect_changed_groups(out, report, changed_groups(shape))
}

fn expect_changed_groups(
    out: &super::Out,
    report: &slip_model::json::Value,
    expected: &[(&str, &str)],
) -> Result<(), String> {
    let findings = super::groups(report);
    if out.code() == Some(1)
        && super::str_at(report, "verdict") == "not_verified"
        && findings
            .iter()
            .map(|(kind, name)| (kind.as_str(), name.as_str()))
            .eq(expected.iter().copied())
    {
        Ok(())
    } else {
        Err(format!("expected groups {expected:?}, got {findings:?}, {out:?}"))
    }
}

const MEMBER_SURROGATE: &str = "err-gnu-ctmem-def-aa";

/// A real attribute change produces the primary and derived groups on this pin.
#[test]
fn wp285_changed_group_rejects_another_specialization_or_extra_finding() {
    let shape = Shape::parse(MEMBER_SURROGATE);
    for (label, argument, free_result, expected) in [
        ("exact", "int", 1, true),
        ("other-specialization", "char", 1, false),
        ("extra", "int", 2, false),
    ] {
        let source = |ns, attr, result| {
            format!(
                "namespace {ns} {{ template<class T> struct X {{ {attr}int a() {{ return 1; }} }}; \
                 int a() {{ return {result}; }} }}\nint u() {{ return {ns}::X<{argument}>().a(); }}\n"
            )
        };
        let pre = source("legacy", "", 1);
        let post = source("acme", "__attribute__((deprecated)) ", free_result);
        let (out, report) = super::wp261_run(
            &format!("wp285-changed-{label}"),
            &[("m.cpp", &pre, &post)],
            &[("m.cpp", &format!("--target={}", shape.triple()))],
            "relocate legacy => :: acme",
            None,
        );
        assert_eq!(out.code(), Some(1), "{label}: {out:?}");
        assert_eq!(super::str_at(&report, "verdict"), "not_verified", "{label}");
        assert_eq!(expect_changed(&shape, &out, &report).is_ok(), expected, "{label}: {report:?}");
    }
}

/// WP-293 N-2. The class-template member test above and these neighbours
/// cover every entity in the classification-dependent pins.
#[test]
fn wp293_each_classification_entity_reports_exact_groups() {
    use std::collections::BTreeSet;

    let keys = [
        "err-gnu-ctsm-def-aa",
        "err-gnu-fn-def-aa",
        "err-gnu-fntmpl-def-aa",
        "err-gnu-mplain-def-aa",
        "err-gnu-mstatic-def-aa",
        "fut-gnu-var-first-aa",
    ];
    let covered: BTreeSet<_> =
        keys.into_iter().chain([MEMBER_SURROGATE]).map(|key| Shape::parse(key).entity).collect();
    let required: BTreeSet<_> = records()
        .map(Evidence::parse)
        .filter(|e| matches!(e.owner, "WP-4306+AVAILABILITY" | "WP-4308+ERROR"))
        .map(|e| Shape::parse(e.key).entity)
        .collect();
    assert_eq!(covered, required, "each classified entity needs a running surrogate");
    assert_eq!(covered.len(), keys.len() + 1, "one surrogate per entity");

    for key in keys {
        let shape = Shape::parse(key);
        let pre = shape.source("legacy", false);
        let post = shape.source("acme", true).replace(shape.attribute(), "deprecated");
        let (out, report) = super::wp261_run(
            &format!("wp293-surrogate-{key}"),
            &[("m.cpp", &pre, &post)],
            &[("m.cpp", &format!("--target={}", shape.triple()))],
            "relocate legacy => :: acme",
            None,
        );
        expect_changed(&shape, &out, &report).unwrap_or_else(|err| panic!("{key}: {err}"));
    }
}

macro_rules! owner_pins {
    ($($test:ident: $owner:literal => $reason:literal),+ $(,)?) => {
        const OWNERS: &[&str] = &[$($owner),+];
        $(
            #[test]
            #[ignore = $reason]
            fn $test() {
                run_pin($owner);
            }
        )+
    };
}

owner_pins! {
    wp285_availability_syntax: "WP-4306" => "Kiln WP-4306",
    wp285_weak_imports: "WP-4306+AVAILABILITY" => "Kiln WP-4306, requires Slip classification of AVAILABILITY",
    wp285_error_syntax: "WP-4308" => "Kiln WP-4308",
    wp285_error_calls: "WP-4308+ERROR" => "Kiln WP-4308, requires Slip classification of ERROR",
    wp285_function_specializations: "WP-4450" => "Kiln WP-4450",
    wp285_reinitializes: "WP-4370" => "Kiln WP-4370",
    wp285_availability_arity: "WP-4415" => "Kiln WP-4415",
    wp285_attribute_subjects: "WP-4307" => "Kiln WP-4307",
    wp285_attribute_compatibility: "WP-284" => "design 257r limit 5 / WP-284",
    wp285_attribute_argument_indices: "WP-4467" => "Kiln WP-4467",
    wp285_out_of_line_member_availability: "WP-4468" => "Kiln WP-4468",
}

/// Neighbours of the rejected template subjects, macro spellings and pragma
/// rules. Clang and both Kiln lanes compile these pairs without a symbol change.
#[test]
fn wp285_accepting_neighbours() {
    let keys = [
        "unav-gnu-ctmem-def-al",
        "unav-pmacro-fn-def-xl",
        "unav-rmember-memctl-def-aa",
        "unav-renum-enr-def-xl",
        "unav-rvar-param-def-aa",
        "unav-rrecord-union-def-aa",
        "reinit-cxxclang-mplain-def-xl",
        "fut-gnu-fn-first-xl",
        "tacq-gnu-fn-def-xl",
    ]
    .map(str::to_owned);
    super::run_all(&keys, &|shape| {
        let (out, report) = shape.verify();
        // Kiln now preserves these availability attributes. Their units
        // refuse until Slip classifies AVAILABILITY.
        let expected: &[(&str, &str)] = match shape.key {
            "unav-gnu-ctmem-def-al" => &[
                ("indeterminate", "legacy::X::a()"),
                ("derived_indeterminate", "legacy::X<int>::a()"),
            ],
            "unav-pmacro-fn-def-xl" | "fut-gnu-fn-first-xl" => &[("indeterminate", "legacy::a()")],
            "unav-renum-enr-def-xl" => &[("indeterminate", "legacy::E")],
            _ => return expect_verified(&out, &report),
        };
        wp291_expect_unaccounted_attr(&out, &report, expected)
    });
}

fn expect_verified(out: &super::Out, report: &slip_model::json::Value) -> Result<(), String> {
    if out.code() == Some(0)
        && super::str_at(report, "verdict") == "verified"
        && super::groups(report).is_empty()
    {
        Ok(())
    } else {
        Err(format!("expected verified with no findings, got {report:?}, {out:?}"))
    }
}

/// A first declaration and a valid explicit parameter index are the accepting
/// neighbours of the WP-4450 and WP-4467 rejected forms.
#[test]
fn wp285_first_declaration_and_valid_index() {
    let bodies = [
        (
            "first-decl",
            r#"template<class T> __attribute__((error("boom"))) int a();"#,
            "return 1;",
            Some("template <class> int legacy::a()"),
        ),
        (
            "valid-index",
            "template<class T> struct X { __attribute__((pointer_with_type_tag(mpi,2,3))) int a(void*, int) { return 0; } };",
            "return NS::X<int>().a(nullptr, 0);",
            None,
        ),
    ];
    for (label, body, used, unaccounted) in bodies {
        let source = |namespace| {
            format!(
                "namespace {namespace} {{ {body} }}\nint u() {{ {} }}\n",
                used.replace("NS", namespace)
            )
        };
        let pre = source("legacy");
        let post = source("acme");
        let (out, report) = super::wp261_run(
            &format!("wp285-{label}"),
            &[("m.cpp", &pre, &post)],
            &[("m.cpp", "--target=x86_64-unknown-linux-gnu")],
            "relocate legacy => :: acme",
            None,
        );
        // The first declaration is accepted by Kiln and held until Slip
        // classifies ERROR. The valid type-tag index still verifies.
        let result = match unaccounted {
            Some(unit) => wp291_expect_unaccounted_attr(&out, &report, &[("indeterminate", unit)]),
            None => expect_verified(&out, &report),
        };
        result.unwrap_or_else(|err| panic!("{label}: {err}"));
    }
}
