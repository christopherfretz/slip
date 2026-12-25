//! Design 231r fix round 1 (WP-231; `docs/design/notes/231r-head-coverage.md`
//! §10): what proves a template head's substituted entities are covered.
//!
//! - Item 1 (class C3): miss conservation. Every `SpecMiss` Kiln reports is
//!   owed; the unit it maps to pays it when decided, else `<order>` does
//!   (`kiln/spec-row-miss`). No filter.
//! - Item 3 (classes C1/C2): alias CTAD. Kiln WP-4189 (pin `d3d1d6964`)
//!   substitutes the alias's deducibility check and records its row, so
//!   each wrong image is a Mismatch by that row. WP-231's `<order>` guard
//!   G1 (ledger row 78) is deleted (merge round); the deductions it
//!   refused that are correct verify.
//! - Items 4-6: expected-wrong pins. Each asserts today's verdict and names
//!   its ledger row or limit, so the change that closes it fails here
//!   loudly and flips the expectation. Kiln `d3d1d6964` (WP-270's pin)
//!   closed item 4's K7 pins (Kiln WP-4191): they are rejected tests now.
//! - Class C1: one fixture per Kiln frame kind; class C4: every fixture's
//!   probed type written 2 and 3 times, with and without a macro.
//!
//! Every fixture is design 231r's (`common/head231r_cases.rs`): image A,
//! image B (`-DB`), the rule `rename n::S::X => h`, and the clang 19
//! proof the case names.

#![allow(clippy::too_many_lines, reason = "fixture tables")]

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "head_coverage/guide_constraint_rows.rs"]
mod guide_constraint_rows;
#[path = "common/head231r.rs"]
mod head231r;
#[path = "head_coverage/k7-partial/cross.rs"]
mod k7_partial_cross;
#[path = "head_coverage/k7-partial/fixtures.rs"]
mod k7_partial_fixtures;
#[path = "head_coverage/k7-partial/matrix.rs"]
mod k7_partial_matrix;
#[path = "head_coverage/placeholder_parameters.rs"]
mod placeholder_parameters;

use cases::{
    ALIAS_CONTROLS, ALIAS_CTAD as ALIAS_CTAD_CASES, ALIAS_CTAD_SITES, ALIAS_CTAD_VARIANTS,
    ALIAS_DEFAULT, ALIAS_DEFAULT_CONTROLS, Case, FRAMES, HOLE_MISSES, K7, K7_CONTROLS, K7_PARTIAL,
    MISSES, PARTIAL, SWAP_H, SWAP_POST, SWAP_PRE, written_times,
};
use head231r::{ORDER_OPERANDS, Pair, SPEC_MISS, causes, order_traced, pair, run};
use slip_digest::{Cause, Output, digest};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::written_refs::SubstKind::{
    self, Alias, DefaultArg, NttpType, PartialMatch, Satisfaction,
};
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::FindingKind::{self, Changed, DerivedChanged, DerivedIndeterminate};
use slip_model::verdict::VerdictKind;
use slip_verify::compare::{Exemptions, compare_groups, verdict};

const GA3_DEFAULT: &str = "bindings in default argument 2 of GA3 for <n::S>";
const GA3_OPERANDS_AND_DEFAULT: &[(FindingKind, &str)] =
    &[(DerivedChanged, GA3_DEFAULT), (DerivedChanged, "GA3::<operands>")];

type KeyedAccount = (SubstKind, usize, Option<u16>);
const ALIAS_EMPTY: KeyedAccount = (Alias, 0, Some(0));
const DEFAULT_ROW: KeyedAccount = (DefaultArg, 1, Some(0));
const DEFAULT_ALIAS: &[KeyedAccount] = &[DEFAULT_ROW, ALIAS_EMPTY];

fn case<'a>(set: &'a [Case<'a>], name: &str) -> &'a Case<'a> {
    set.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"))
}

fn not_verified(p: &Pair, what: &str) {
    assert_ne!(p.verdict, VerdictKind::Verified, "{what}: a wrong image verifies: {p:#?}");
}

/// Rows and misses here are the unkeyed evidence inventoried at the pin.
/// With no keys-off evidence, the substitution finding must reject the image.
fn partial_pair(p: &Pair, keys_off: (VerdictKind, usize, usize), name: &str) {
    let (_, rows, misses) = keys_off;
    assert_eq!(p.verdict, VerdictKind::Mismatch, "{name}: {p:#?}");
    assert_eq!((p.facts.x_rows, p.facts.misses), (rows, misses), "{name}: {p:#?}");
    if rows == 0 && misses == 0 {
        assert!(p.substitution_finding, "{name}: no substitution finding: {p:#?}");
    }
}

// ---------------------------------------------------------------------
// Item 1: miss conservation (design 231r §4).

/// V2 (`bg_hole_param`; `bg_gic2` until Kiln WP-4850): the miss is keyed
/// to the implicit guide's specialisation, a unit nothing decides.
/// `<order>` pays it, and the second writing of `<order>`'s operand unit
/// gives the same answer (mutant S3: the sweep computed per call).
#[test]
fn v2_implicit_guide_miss_swept() {
    let c = case(HOLE_MISSES, "bg_hole_param");
    let p = pair(c);
    assert_eq!(p.facts.misses, 1, "Kiln notes the miss: {p:#?}");
    not_verified(&p, c.name);
    assert!(p.order_has(SPEC_MISS), "<order> pays the miss: {p:#?}");
    let (_, same) = order_traced(c);
    assert!(same, "order() and order_again() differ on <order>'s operand unit");
}

/// `bg_gic2`, V2's fixture until Kiln WP-4850: the implicit guide's
/// default template argument is found from the parameter that wrote it,
/// so Kiln records its row and no miss. The row is `<order>`'s (the
/// guide's specialisation, which no unit decides) and rejects the wrong
/// image.
#[test]
fn wp367_implicit_guide_default_rowed_since_kiln_wp4850() {
    let p = pair(case(MISSES, "bg_gic2"));
    assert_eq!((p.facts.x_rows, p.facts.misses), (1, 0), "Kiln WP-4850 rows it: {p:#?}");
    assert_eq!(p.verdict, VerdictKind::Mismatch, "rejected by the row: {p:#?}");
    assert!(p.changed(ORDER_OPERANDS), "<order>'s operand unit changed: {p:#?}");
    assert!(!p.any(SPEC_MISS), "nothing is owed: {p:#?}");
    // With the constructor template the only one, its specialisation's
    // unit has the constructor's row beside the guide's.
    let p = pair(case(MISSES, "bg_implicit_default"));
    assert_eq!((p.facts.x_rows, p.facts.misses), (2, 0), "Kiln WP-4850 rows it: {p:#?}");
    assert_eq!(p.verdict, VerdictKind::Mismatch, "rejected by the rows: {p:#?}");
    assert!(p.changed(ORDER_OPERANDS), "<order>'s operand unit changed: {p:#?}");
    assert!(!p.any(SPEC_MISS), "nothing is owed: {p:#?}");
}

/// MF1 (`r3a_macro_explicit`, mutant R3): a macro-written `explicit`.
/// Kiln `d3d1d6964` noted two misses here (one at `89a60edbe`); since
/// Kiln WP-4477 each macro-spelled `T::X` has its own row and no miss is
/// left. The wrong image is a Mismatch by those rows. The miss path is
/// [`miss_keyed_to_decided_unit`]'s, at a shape Kiln still misses.
#[test]
fn mf1_r3a_macro_explicit() {
    let c = case(MISSES, "r3a_macro_explicit");
    let p = pair(c);
    assert_eq!(p.facts.misses, 0, "Kiln WP-4477 leaves no miss: {p:#?}");
    assert!(p.facts.x_rows >= 1, "Kiln records the row: {p:#?}");
    assert_eq!(p.verdict, VerdictKind::Mismatch, "rejected by the row: {p:#?}");
    // The synthesized guide's row is `<order>`'s (WP-218).
    assert!(p.changed("<order>::<operands>"), "the row's unit changed: {p:#?}");
    assert!(!p.any(SPEC_MISS), "nothing is owed: {p:#?}");
}

/// The macro-spelled miss fixtures of [`MISSES`] (`pm3`, a declaration of
/// another file, owned and read-only, and a function body). Kiln WP-4477
/// gives each `MX(typename T::X)` its own row: no miss is left, and every
/// wrong image is a Mismatch by the rows.
#[test]
fn macro_spelled_misses_rowed_since_kiln_wp4477() {
    let members: &[&str] = &["CD<n::S>::a::<operands>", "CD<n::S>::b::<operands>"];
    for (name, units) in [
        ("pm3", members),
        ("miss_other_file", members),
        ("miss_read_only_file", members),
        ("miss_fn_body", &["f<n::S>()::<operands>"]),
    ] {
        let p = pair(case(MISSES, name));
        assert_eq!(p.facts.misses, 0, "{name}: Kiln WP-4477 leaves no miss: {p:#?}");
        assert!(p.facts.x_rows >= 2, "{name}: a row per writing: {p:#?}");
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{name}: rejected by the rows: {p:#?}");
        for unit in units {
            assert!(p.changed(unit), "{name}: {unit} changed: {p:#?}");
        }
        assert!(!p.any(SPEC_MISS), "{name}: nothing is owed: {p:#?}");
    }
}

/// `hole_member` (`pm3`'s role at a shape Kiln WP-4477 still misses): a
/// miss keyed to a unit that is decided is paid there, and only there
/// (mutant: the sweep ignores what `decide` paid).
#[test]
fn miss_keyed_to_decided_unit() {
    let c = case(HOLE_MISSES, "hole_member");
    let p = pair(c);
    assert!(p.facts.misses >= 1, "Kiln notes the miss: {p:#?}");
    not_verified(&p, c.name);
    assert!(p.pre_has("CD<n::S>::<operands>", SPEC_MISS), "the unit pays the miss: {p:#?}");
    assert!(!p.order_has(SPEC_MISS), "the miss is not paid twice: {p:#?}");
}

/// `bg_hole_param_default` (`bg_implicit_default` until Kiln WP-4850): a
/// row and a miss of one implicit guide; the row is compared and the miss
/// is paid.
#[test]
fn g_implicit_guide_ctor_default() {
    let c = case(HOLE_MISSES, "bg_hole_param_default");
    let p = pair(c);
    assert!(p.facts.x_rows >= 1 && p.facts.misses >= 1, "a row and a miss: {p:#?}");
    not_verified(&p, c.name);
    assert!(p.any(SPEC_MISS), "the miss is paid: {p:#?}");
}

/// Class C3's own variants: a miss keyed to a declaration of another
/// file (owned and a dependency's) and to a function template
/// specialisation. Each is paid by its unit or by `<order>`, and the
/// wrong image never verifies. At a shape Kiln WP-4477 still misses
/// ([`HOLE_MISSES`]); the macro-spelled originals are rowed
/// ([`macro_spelled_misses_rowed_since_kiln_wp4477`]).
#[test]
fn miss_keyed_elsewhere_is_paid() {
    for name in ["hole_other_file", "hole_read_only_file", "hole_fn_body"] {
        let c = case(HOLE_MISSES, name);
        let p = pair(c);
        assert!(p.facts.misses >= 1, "{name}: Kiln notes the miss: {p:#?}");
        not_verified(&p, name);
        assert!(p.pre_any(SPEC_MISS), "{name}: the miss is paid: {p:#?}");
    }
}

/// WP-4313 keys references in a C++26 expansion statement to each
/// expansion of the body, in templated and non-template functions alike.
#[test]
fn expansion_stmt_rows_are_keyed_since_kiln_wp4313() {
    let facts = |src: &str| {
        let files = [("main.cpp", src)];
        let mut out = None;
        run(&files, "c++26", &[], &[], &RuleTable::empty(), &mut |input, opts, ast| {
            let misses = ast.written_refs.spec_misses();
            let tu = misses
                .iter()
                .filter(|m| ast.decls.get(m.spec).kind() == DeclKind::TranslationUnit)
                .count();
            let order = causes(&digest(input, opts))
                .iter()
                .any(|(n, c)| n == ORDER_OPERANDS && *c == SPEC_MISS);
            out = Some((misses.len(), tu, ast.written_refs.specs().count(), order));
        });
        out.expect("digested")
    };
    let plain = "int ex(int t) { int n = 0; template for (auto x : {1, 2}) { n += x; } return n; }\nint i = ex(0);\n";
    assert_eq!(facts(plain), (0, 0, 1, false), "a row for the non-template expansion");
    let templ = "template <class T> int ex(T t) { int n = 0; template for (auto x : {1, 2}) { n += x; } return n; }\nint i = ex(0);\n";
    assert_eq!(facts(templ), (0, 0, 1, false), "the control: a row, no miss");
}

/// Pin the entire verdict and the named indeterminate causes on both images.
fn pin_keyed_comparison(
    name: &str,
    pre: &Output,
    post: &Output,
    expected: &[(FindingKind, &str)],
    expected_causes: &[(&str, Cause)],
) {
    let pre_groups: Vec<_> = pre.digests.groups.iter().collect();
    let post_groups: Vec<_> = post.digests.groups.iter().collect();
    let cmp =
        compare_groups(&pre_groups, &post_groups, &Exemptions::none()).expect("comparable digests");
    let zero = slip_model::Digest([0; 32]);
    let actual = verdict(cmp, zero, zero, 64);
    assert_eq!(actual.kind, VerdictKind::Mismatch, "{name}: {actual:#?}");
    let findings: Vec<_> = actual
        .findings
        .iter()
        .map(|finding| {
            let name = pre
                .names
                .iter()
                .chain(&post.names)
                .find(|(id, _)| finding.key == Some(*id))
                .map_or(finding.name.as_str(), |(_, name)| name.as_str());
            (finding.kind, name)
        })
        .collect();
    assert_eq!(actual.total, expected.len() as u64, "{name}: finding count: {findings:?}");
    assert_eq!(findings, expected, "{name}: verdict groups");
    let expected_causes: Vec<_> =
        expected_causes.iter().map(|&(unit, cause)| (unit.to_owned(), cause)).collect();
    assert_eq!(causes(pre), expected_causes, "{name}: pre causes");
    assert_eq!(causes(post), expected_causes, "{name}: post causes");
}

fn pin_keyed_case(
    c: &Case<'_>,
    legacy: (usize, usize),
    expected: &[(FindingKind, &str)],
    expected_causes: &[(&str, Cause)],
    accounts: &[KeyedAccount],
) {
    let (pre, facts) = head231r::digest_side(c, false, &RuleTable::empty());
    let (post, _) = head231r::digest_side(c, true, &head231r::rename_x());
    assert_eq!((facts.x_rows, facts.misses), legacy, "{}: legacy rows and misses", c.name);
    pin_keyed_comparison(c.name, &pre, &post, expected, expected_causes);
    for b in [false, true] {
        assert_eq!(head231r::keyed_accounts(c, b), accounts, "{} B={b}: keyed accounts", c.name);
    }
}

// ---------------------------------------------------------------------
// Item 3: alias CTAD (design 231r §5.1), since Kiln WP-4189.

/// The one site whose wrong image is not a Mismatch: nothing is decided.
const UNINSTANTIATED: &str = "g1_uninstantiated";

/// The seven V1/row-78 shapes retain their WP-4189 row. Batch 56 also
/// records Alias (WP-4479/WP-4480), `DefaultArg` (WP-4481), and
/// Satisfaction (WP-4483) keys. Form 5 compares the selected bindings.
#[test]
fn alias_ctad_rejected_by_rows_since_kiln_wp4189() {
    const ORDER_DEFAULT: &[(FindingKind, &str)] =
        &[(DerivedChanged, ORDER_OPERANDS), (DerivedChanged, GA3_DEFAULT)];
    const ORDER_SATISFACTION: &[(FindingKind, &str)] = &[
        (DerivedChanged, ORDER_OPERANDS),
        (DerivedChanged, "bindings in the satisfaction of GA3<n::S>"),
    ];
    const ORDER_ALIAS: &[(FindingKind, &str)] =
        &[(DerivedChanged, ORDER_OPERANDS), (DerivedChanged, "bindings in alias GA4<n::S>")];
    const CONCRETE_GUIDE: &[(FindingKind, &str)] = &[
        (DerivedChanged, "<deduction guide for GA5><int>(n::S, int, void *)::<operands>"),
        (
            DerivedChanged,
            "template <class> G5<n::S, type-parameter-0-0> <deduction guide for GA5>(n::S, type-parameter-0-0, void *)::<operands>",
        ),
        (DerivedChanged, "GA5::<operands>"),
        // Kiln WP-5087 (Kiln `spec/ast.md` §18.14.12): a row the alias
        // guide's building records with no key scope open keeps its
        // `unkeyed` mark, so both sides charge an unkeyed alias unit.
        (DerivedIndeterminate, UNKEYED_ALIAS.0),
    ];
    const UNKEYED_ALIAS: (&str, Cause) =
        ("<substitution unkeyed alias>", Cause::Unaccounted("substitution/unkeyed"));
    const EXPLICIT: &[(FindingKind, &str)] = &[
        (
            Changed,
            "template <class> G5<n::S, type-parameter-0-0> <deduction guide for GA5>(n::S, type-parameter-0-0)",
        ),
        (DerivedChanged, "GA5::<operands>"),
        (DerivedIndeterminate, UNKEYED_ALIAS.0),
    ];

    for c in ALIAS_CTAD_CASES {
        let causes: &[(&str, Cause)] =
            if matches!(c.name, "bg_alias_concrete_guide" | "row78_alias_explicit") {
                &[UNKEYED_ALIAS]
            } else {
                &[]
            };
        let (findings, accounts) = match c.name {
            "bg_alias_default" | "bg_ag2_nttp_default" => (ORDER_DEFAULT, DEFAULT_ALIAS),
            "bg_ag1_requires" => {
                (ORDER_SATISFACTION, &[(Satisfaction, 1, Some(0)), ALIAS_EMPTY][..])
            }
            "bg_ag4_alias_of_alias" => {
                (ORDER_DEFAULT, &[DEFAULT_ROW, ALIAS_EMPTY, ALIAS_EMPTY][..])
            }
            "bg_ag6_rhs" => (ORDER_ALIAS, &[(Alias, 1, Some(0))][..]),
            "bg_alias_concrete_guide" => (CONCRETE_GUIDE, &[ALIAS_EMPTY][..]),
            "row78_alias_explicit" => (EXPLICIT, &[ALIAS_EMPTY][..]),
            name => panic!("no Alias CTAD pin for {name}"),
        };
        pin_keyed_case(c, (1, 0), findings, causes, accounts);
    }
}

/// Alias CTAD at every placeholder site, including a C++17 extension
/// and macro uses. The instantiated sites retain the WP-4189 row
/// beside the Alias and `DefaultArg` keys.
#[test]
fn alias_ctad_sites_rejected_by_rows_since_kiln_wp4189() {
    for c in ALIAS_CTAD_SITES.iter().filter(|c| c.name != UNINSTANTIATED) {
        if c.name == "g1_nttp" {
            // WP-332 compares the same complete WP-4670 PR3 attempt on
            // both sides. The successful default still changes.
            pin_keyed_case(
                c,
                (1, 0),
                &[(DerivedChanged, ORDER_OPERANDS), (DerivedChanged, GA3_DEFAULT)],
                &[],
                &[DEFAULT_ROW, DEFAULT_ROW, ALIAS_EMPTY],
            );
            continue;
        }
        let findings = match c.name {
            "g1_user_guide" => GA3_OPERANDS_AND_DEFAULT,
            "g1_member_alias" => &[
                (DerivedChanged, ORDER_OPERANDS),
                (DerivedChanged, "bindings in default argument 2 of H<int>::GA3 for <n::S>"),
            ],
            "g1_return" | "g1_new" | "g1_functional_cast" | "g1_local" | "g1_namespace"
            | "g1_static_member" | "g1_fn_template" | "g1_ttp" | "g1_cxx17_extension"
            | "g1_macro_whole" | "g1_macro_name" => {
                &[(DerivedChanged, ORDER_OPERANDS), (DerivedChanged, GA3_DEFAULT)]
            }
            name => panic!("no Alias CTAD site pin for {name}"),
        };
        pin_keyed_case(c, (1, 0), findings, &[], DEFAULT_ALIAS);
    }
}

/// The G1 class's variants (re-check c's a01-a21, aliases of aliases,
/// member alias templates, requires-clauses, a deduction guide on the
/// target on one side or both): each wrong image is a Mismatch by a row,
/// never Verified, and `<order>` is not what decides it.
#[test]
fn alias_ctad_variants_rejected_by_rows_since_kiln_wp4189() {
    for c in ALIAS_CTAD_VARIANTS {
        let p = pair(c);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{}: rejected: {p:#?}", c.name);
        assert!(p.facts.x_rows >= 1, "{}: Kiln WP-4189's row: {p:#?}", c.name);
        assert!(
            p.pre_causes.iter().all(|(n, _)| n != ORDER_OPERANDS),
            "{}: decided by a unit, not <order>: {p:#?}",
            c.name
        );
    }
}

/// G1's over-refusal (WP-231 merge round, the coordinator's ruling): the
/// alias is used in a function template never instantiated, so nothing
/// deduces and nothing binds `X`. clang 19: images A and B compile, and
/// `-DPROOF` with and without `-DB` compiles (the proof cannot fire: no
/// specialisation exists); the Nope twin is accepted by clang and Kiln.
/// G1 refused it at `<order>`; with G1 deleted it verifies, correctly.
#[test]
fn alias_ctad_uninstantiated_verifies() {
    let c = case(ALIAS_CTAD_SITES, UNINSTANTIATED);
    let p = pair(c);
    assert_eq!(
        (p.verdict, p.facts.x_rows, p.facts.misses),
        (VerdictKind::Verified, 0, 0),
        "nothing deduces, nothing to compare: {p:#?}"
    );
    assert!(p.pre_causes.is_empty(), "no cause: {p:#?}");
}

/// The controls: explicit template arguments (`ag8`), the non-alias
/// guide shapes and C++17 without alias CTAD are decided by rows. From
/// Kiln `d3d1d6964` three of them (an implicit guide of a member class
/// template) also carry a miss beside the row, paid by their own unit.
#[test]
fn g1_controls_decided_by_rows() {
    const WITH_MISS: &[&str] = &["bg_nested_implicit_outer", "ex1", "ex4"];
    for c in ALIAS_CONTROLS {
        if matches!(c.name, "inst_alias_explicit_ag8" | "g1_cxx17_none") {
            pin_keyed_case(c, (1, 0), GA3_OPERANDS_AND_DEFAULT, &[], DEFAULT_ALIAS);
            continue;
        }
        let p = pair(c);
        assert!(p.facts.x_rows >= 1, "{}: Kiln records the row: {p:#?}", c.name);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{}: rejected: {p:#?}", c.name);
        if WITH_MISS.contains(&c.name) {
            assert!(p.facts.misses >= 1, "{}: a miss beside the row: {p:#?}", c.name);
            assert!(
                !p.pre_causes.is_empty()
                    && p.pre_causes.iter().all(|(n, k)| *k == SPEC_MISS && n != ORDER_OPERANDS),
                "{}: the miss is paid by its unit: {p:#?}",
                c.name
            );
        } else {
            assert!(p.pre_causes.is_empty(), "{}: decided by the row, no cause: {p:#?}", c.name);
        }
    }
}

// ---------------------------------------------------------------------
// Item 4: K7 pins (design 231r §2.2).

/// K7 (CWG 1558 heads): expected-wrong pins to Kiln `89a60edbe`, where
/// Kiln never substituted these heads and the wrong image verified. Kiln
/// WP-4191 (pin `d3d1d6964`, WP-270) substitutes them and records the row:
/// each wrong image is a Mismatch by that row. WP-4720 records the
/// NTTP type in a complete key, replacing its unkeyed mark and the
/// outstanding Alias account. WP-332 reads that key: the changed binding
/// is a change of the NTTP type unit, with no refusal.
#[test]
fn k7_rejected_by_rows_since_kiln_wp4191() {
    let alias = "nttp_type_alias";
    pin_keyed_case(
        case(K7, alias),
        (1, 0),
        &[
            (DerivedChanged, "A::<operands>"),
            (DerivedChanged, "bindings in a non-type parameter type of A<n::S>"),
        ],
        &[],
        &[(NttpType, 1, Some(0))],
    );
    for c in K7.iter().filter(|c| c.name != alias) {
        let p = pair(c);
        assert_eq!(
            (p.verdict, p.facts.x_rows, p.facts.misses),
            (VerdictKind::Mismatch, 1, 0),
            "{}: Kiln WP-4191's row decides it: {p:#?}",
            c.name
        );
        let keyed = matches!(
            c.name,
            "dc_nttp_default" | "nttp_type_class_explicit" | "nttp_type_var" | "nttp_type_concept"
        );
        assert_nttp_kind(c.name, &p, keyed);
    }
}

/// K7 in a class or variable partial's head is compared by its
/// substitution unit. Kiln WP-4210 performs that substitution.
#[test]
fn k7_partial_head_bindings_are_compared() {
    for c in K7_PARTIAL {
        let p = pair(c);
        partial_pair(&p, (VerdictKind::Verified, 0, 0), c.name);
    }
}

/// Compare two and three macro-written occurrences in the partial's
/// NTTP type, with the scope Kiln WP-4224 supplies.
#[test]
fn k7_partial_macro_bindings_are_compared() {
    for c in K7_PARTIAL {
        for n in [2, 3] {
            let body = written_times(c.body, n, true).expect("repeat the K7 operand through MX");
            let p = pair(&Case { body: &body, ..*c });
            partial_pair(&p, (VerdictKind::Verified, 0, 0), &format!("{} x{n}", c.name));
        }
    }
}

/// Kiln WP-4224 moves the written scope of a partial's NTTP type to the
/// start of its declaration. Cross macro form with head context to pin
/// its effect on the keys-off miss and the current Slip verdict.
#[test]
fn k7_partial_macro_form_head_context_matrix() {
    use VerdictKind::{Mismatch, Verified};
    use k7_partial_matrix::{Head::*, MACRO_FORMS, source};

    const V: (VerdictKind, usize, usize) = (Verified, 0, 0);
    const KEYED: (VerdictKind, usize, usize) = (Mismatch, 0, 0);
    const ROW: (VerdictKind, usize, usize) = (Mismatch, 1, 0);

    // Object-like, function-like, nested, partial qualifier, whole type.
    let matrix = [
        (Class, [V, V, V, V, KEYED]),
        (Variable, [V, V, V, V, KEYED]),
        (MemberClass, [KEYED, KEYED, KEYED, V, KEYED]),
        (MemberVariable, [KEYED, KEYED, KEYED, V, KEYED]),
        (NestedNamespace, [V, V, V, V, KEYED]),
        (InFunction, [V, V, V, V, KEYED]),
        (IncludedHeader, [V, V, V, V, KEYED]),
        (Requires, [V, V, V, V, KEYED]),
        (DefaultArgs, [V, V, V, V, KEYED]),
        (TemplateTemplateParameter, [V, V, V, V, KEYED]),
        (FunctionPointer, [V, V, V, V, V]),
        (ConstPointer, [V, V, V, V, KEYED]),
        (Decltype, [KEYED, KEYED, KEYED, V, V]),
        (Alias, [ROW, ROW, ROW, ROW, ROW]),
        (EnableIf, [V, V, V, V, V]),
        (TwoNttps, [V, V, V, V, KEYED]),
    ];
    assert_eq!(matrix.map(|(head, _)| head).as_slice(), k7_partial_matrix::HEADS);
    for (head, row) in matrix {
        for (form, expected) in MACRO_FORMS.into_iter().zip(row) {
            let name = format!("{head:?}-{form:?}");
            let generated = source(head, form);
            let header = generated.header.as_deref().map(|text| [("partial.h", text)]);
            let files = header.as_ref().map_or(&[][..], |files| &files[..]);
            let c = Case { files, ..Case::new(&name, "", cases::Nope::Accepts, &generated.main) };
            let p = pair(&c);
            partial_pair(&p, expected, &name);
        }
    }
}

#[test]
fn wp291_k7_accounted_rows() {
    use k7_partial_matrix::{Head, source};
    use slip_kiln::kiln::ast::written_refs::SubstKind::{Alias, PartialMatch};

    let alias = [(Alias, 1, Some(0)), (PartialMatch, 1, Some(0))];
    let twice = [(PartialMatch, 2, Some(0))];
    let shapes = [
        (Head::EnableIf, &k7_partial_matrix::MACRO_FORMS[..], &alias[..]),
        (Head::TwoNttps, &k7_partial_matrix::MACRO_FORMS[..3], &twice[..]),
    ];
    for (head, forms, accounts) in shapes {
        for &form in forms {
            let generated = source(head, form);
            assert!(generated.header.is_none());
            let name = format!("{head:?}-{form:?}");
            let c = Case::new(&name, "", cases::Nope::Accepts, &generated.main);
            for b in [false, true] {
                assert_eq!(head231r::keyed_accounts(&c, b), accounts, "{name} B={b}");
            }
        }
    }
    for (name, accounts) in [("r1_enable_if_mx", &alias[..]), ("r1_two_nttps_mx", &twice[..])] {
        let (_, body, _) =
            k7_partial_fixtures::FIXTURES.iter().find(|(n, _, _)| *n == name).unwrap();
        let c = Case::new(name, "", cases::Nope::Accepts, body);
        for b in [false, true] {
            assert_eq!(head231r::keyed_accounts(&c, b), accounts, "{name} B={b}");
        }
    }
}

/// WP-4224 moves the keys-off miss only at particular intersections of
/// the partial's host, NTTP type wrapper, and macro spelling.
#[test]
fn k7_partial_host_wrapper_form_matrix() {
    for (name, body, expected) in k7_partial_cross::cells() {
        let p = pair(&Case::new(&name, "", cases::Nope::Accepts, &body));
        partial_pair(&p, expected, &name);
    }
}

/// Keep the on-disk fixture corpus and its exact verdict inventory in step.
#[test]
fn k7_partial_fixed_fixture_inventory() {
    let fixtures = k7_partial_fixtures::FIXTURES;
    assert_eq!(fixtures.len(), 70, "K7 fixed fixture count");
    let mut kinds = [0; 4];
    for &(name, _, expected) in fixtures {
        let kind = match expected {
            (VerdictKind::Verified, 0, 0) => 0,
            (VerdictKind::Mismatch, 0, 1) => 1,
            (VerdictKind::Mismatch, 1, 0) => 2,
            (VerdictKind::Mismatch, 0, 0) => 3,
            _ => panic!("K7 fixed fixture {name} has an unlisted kind: {expected:?}"),
        };
        kinds[kind] += 1;
    }
    // Kiln WP-4477 rowed the last mismatch by miss (`s_outer_param_operand`).
    assert_eq!(
        kinds,
        [55, 0, 5, 10],
        "K7 fixed fixtures: verified, mismatch by miss, mismatch by row, mismatch by key"
    );

    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/head_coverage/k7-partial");
    let cpp = std::ffi::OsStr::new("cpp");
    let mut on_disk = std::fs::read_dir(&dir)
        .expect("K7 fixture directory")
        .map(|entry| entry.expect("K7 fixture entry").path())
        .filter(|file| file.extension() == Some(cpp))
        .map(|file| file.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    on_disk.sort_unstable();
    let mut listed = fixtures.iter().map(|entry| entry.0).collect::<Vec<_>>();
    listed.sort_unstable();
    assert_eq!(on_disk, listed, "K7 fixture inventory (.cpp files vs. literal expectations)");
}

/// The review fixtures are also pinned as written. They include mixed
/// spellings, repeated occurrences, a macro spelling the whole partial,
/// and constraints whose `X` is outside the NTTP type. WP-267 must flip
/// the wrong images that still verify, while preserving the rejections.
#[test]
fn k7_partial_neighbour_bindings_are_compared() {
    for &(name, body, expected) in k7_partial_fixtures::FIXTURES {
        let files = k7_partial_fixtures::headers(name);
        let p = pair(&Case { files, ..Case::new(name, "", cases::Nope::Accepts, body) });
        partial_pair(&p, expected, name);
        if name == "s_outer_param_operand" {
            // Kiln WP-4477's row for the macro-spelled `O::X` is the
            // host's (a miss before).
            assert!(p.changed("Host<n::S>::<operands>"), "{name}: the row's unit: {p:#?}");
        }
    }
}

/// A keyed NTTP type is read without a refusal, and the changed binding
/// changes its unit (Kiln §18.14.1, `spec/digest.md` §2.5).
fn assert_nttp_kind(name: &str, pair: &Pair, keyed: bool) {
    assert!(pair.pre_causes.is_empty(), "{name} pre: {pair:#?}");
    assert!(pair.post_causes.is_empty(), "{name} post: {pair:#?}");
    assert_eq!(pair.nttp_type_changed, keyed, "{name}: {pair:#?}");
}

/// The raw K7 controls still record the changed row. The class default
/// additionally records an NTTP type key (WP-4720).
#[test]
fn k7_raw_controls_mismatch_by_row() {
    for c in K7_CONTROLS {
        let p = pair(c);
        assert!(p.facts.x_rows >= 1, "{}: Kiln records the row: {p:#?}", c.name);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{}: rejected: {p:#?}", c.name);
        assert_nttp_kind(c.name, &p, c.name == "dc_nttp_default_raw");
    }
}

/// Fix round 3 (re-check d, F1: d16, d26, d27, d28, d31): K7 reached
/// through an alias template's dependent default. Since Kiln `d3d1d6964`
/// (WP-270's pin; Kiln `89a60edbe` recorded nothing and the pair
/// verified) Kiln keys a row `X -> n::S::X` to `AD<n::S>`, so each wrong
/// image is a Mismatch by that row.
#[test]
fn alias_default_k7_mismatch_by_row() {
    for c in ALIAS_DEFAULT {
        let p = pair(c);
        assert!(p.facts.x_rows >= 1, "{}: Kiln records the row: {p:#?}", c.name);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{}: a wrong image verifies: {p:#?}", c.name);
    }
}

/// [`ALIAS_DEFAULT`]'s controls (d29, d30, d06): the same alias in a
/// function body, a return type and a local's type. Kiln substitutes
/// these at every pin: Mismatch by row.
#[test]
fn alias_default_controls_mismatch_by_row() {
    for c in ALIAS_DEFAULT_CONTROLS {
        let p = pair(c);
        assert!(p.facts.x_rows >= 1, "{}: Kiln records the row: {p:#?}", c.name);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{}: rejected: {p:#?}", c.name);
    }
}

// ---------------------------------------------------------------------
// Item 5: V3 pins.

/// Expected-wrong pins: partial-specialisation matching binds `T::X`,
/// and Slip reads only the outcome. WP-153 stage a's acceptance is that
/// all of them flip to not Verified (`ps_twice` proves it reads the key's
/// roots, not its rows). `ps_macro` flipped first (below).
#[test]
fn v3_partial_match_pins() {
    for c in PARTIAL.iter().filter(|c| c.name != "ps_macro") {
        let p = pair(c);
        partial_pair(&p, (VerdictKind::Verified, 0, 0), c.name);
    }
}

/// Kiln WP-4193 first rejected the macro-written partial argument
/// through an unkeyed miss. WP-4433 now supplies one fully accounted
/// `PartialMatch` row, and the change in that match alone rejects the image.
#[test]
fn ps_macro_rejected_by_keyed_match_since_kiln_wp4433() {
    let c = case(PARTIAL, "ps_macro");
    pin_keyed_case(
        c,
        (0, 0),
        &[(
            DerivedChanged,
            "bindings in the match of PS<type-parameter-0-0, void> for <n::S, void>",
        )],
        &[],
        &[(PartialMatch, 1, Some(0))],
    );
}

// ---------------------------------------------------------------------
// Item 6: the swap pin (design 231r §3.4, L-set).

fn ns(n: &str) -> slip_model::Digest {
    Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(n.as_bytes().to_vec()),
        disc: None,
    }
    .id()
}

/// Relocating `n1::A` and `n2::B` exchanges which `f` each `R<...>` calls
/// (Clang 19 with `-DPROOF`). The legacy row set stays the same. Kiln
/// WP-4479/WP-4480 records distinct Alias keys. Each key's changed binding
/// is a separate finding under form 5.
#[test]
fn lset_swap_rejected_by_both_alias_keys() {
    let moved = |from: &str, to: &str, cls: &str| Rule {
        parent: Parent::Unit(ns(to)),
        kind: KeyKind::Class,
        name: Name::Identifier(cls.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(ns(from)),
        to_name: Name::Identifier(cls.as_bytes().to_vec()),
    };
    let rules = RuleTable::new(vec![moved("n1", "n2", "A"), moved("n2", "n1", "B")])
        .expect("valid rule table");
    let side = |text: &str, rules: &RuleTable| {
        let mut out = None;
        run(
            &[("swap.h", SWAP_H), ("main.cpp", text)],
            "c++20",
            &[],
            &[],
            rules,
            &mut |i, o, ast| {
                let refs = &ast.written_refs;
                let accounts: Vec<_> = refs
                    .subst_keys()
                    .map(|(id, key)| (key.kind, refs.subst_rows(id).len(), key.unaccounted()))
                    .collect();
                assert_eq!(accounts, [(Alias, 2, Some(0)), (Alias, 2, Some(0))]);
                out = Some(digest(i, o));
            },
        );
        out.expect("digested")
    };
    let pre = side(SWAP_PRE, &RuleTable::empty());
    let post = side(SWAP_POST, &rules);
    pin_keyed_comparison(
        "lset_swap",
        &pre,
        &post,
        &[
            (DerivedChanged, "bindings in alias R<n1::A>"),
            (DerivedChanged, "bindings in alias R<n2::B>"),
        ],
        &[],
    );
}

// ---------------------------------------------------------------------
// Class C1: one fixture per frame kind.

/// Every frame kind in which `T::X` resolves records a row, a miss or a
/// named cause: the wrong image never verifies.
#[test]
fn c1_every_frame_kind_decided() {
    let mut wrong = Vec::new();
    for c in FRAMES {
        let p = pair(c);
        let decided = p.facts.x_rows >= 1 || p.facts.misses >= 1 || !p.pre_causes.is_empty();
        if p.verdict == VerdictKind::Verified || !decided {
            wrong.push((c.name, p));
        }
    }
    assert!(wrong.is_empty(), "verified, or no row, miss or cause: {wrong:#?}");
}

// ---------------------------------------------------------------------
// Class C4: the probed type written 2 and 3 times, with and without a
// macro.

/// Every fixture that is decided today stays decided when its probed
/// type is written several times (a repeated type is a guess to Kiln's
/// written-occurrence scope: a row, or a miss that is paid). Since Kiln
/// `d3d1d6964` (WP-270's pin) the K7 shapes (Kiln WP-4191) and the
/// alias-default shapes are decided too. Compare the K7 and V3 partial
/// variants under the substitution-unit contract.
#[test]
fn c4_written_several_times() {
    let decided = MISSES
        .iter()
        .chain(ALIAS_CTAD_CASES)
        .chain(ALIAS_CTAD_SITES.iter().filter(|c| c.name != UNINSTANTIATED))
        .chain(ALIAS_CONTROLS)
        .chain(K7)
        .chain(K7_CONTROLS)
        .chain(ALIAS_DEFAULT)
        .chain(FRAMES)
        .chain(K7_PARTIAL)
        .chain(PARTIAL);
    let mut tried = 0;
    let mut wrong = Vec::new();
    for c in decided {
        for (n, mx) in [(2, false), (3, false), (2, true), (3, true)] {
            let Some(body) = written_times(c.body, n, mx) else { continue };
            let p = pair(&Case { body: &body, ..*c });
            if p.verdict == VerdictKind::Verified {
                wrong.push(format!("{} x{n} macro={mx}", c.name));
            }
            tried += 1;
        }
    }
    assert!(wrong.is_empty(), "a wrong image verifies: {wrong:#?}");
    assert!(tried >= 100, "the generator met the fixtures: {tried}");
}

/// `<order>`'s operand unit's name, as `Output::names` gives it.
#[test]
fn order_operands_name() {
    let p = pair(case(HOLE_MISSES, "bg_hole_param"));
    assert!(p.pre_causes.iter().any(|(n, _)| n == ORDER_OPERANDS), "{p:#?}");
}
