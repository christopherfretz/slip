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
#[path = "common/head231r.rs"]
mod head231r;
#[path = "head_coverage/k7-partial/matrix.rs"]
mod k7_partial_matrix;

use cases::{
    ALIAS_CONTROLS, ALIAS_CTAD as ALIAS_CTAD_CASES, ALIAS_CTAD_SITES, ALIAS_CTAD_VARIANTS,
    ALIAS_DEFAULT, ALIAS_DEFAULT_CONTROLS, Case, FRAMES, K7, K7_CONTROLS, K7_PARTIAL, MISSES,
    PARTIAL, SWAP_H, SWAP_POST, SWAP_PRE, written_times,
};
use head231r::{ORDER_OPERANDS, Pair, SPEC_MISS, causes, compare, order_traced, pair, run};
use slip_digest::digest;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::VerdictKind;

/// The named limit of `spec/digest.md` §2.4 that item 5 pins.
const PARTIAL_LIMIT: &str = "limit partial-match-outcome-only (closed by WP-153 stage a, WP-267)";

/// The named limit of `spec/digest.md` §2.4 that item 6 pins.
const SET_LIMIT: &str = "limit spec-rows-set-semantics (closed by Kiln KR-F, WP-3550)";

fn case<'a>(set: &'a [Case<'a>], name: &str) -> &'a Case<'a> {
    set.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no case {name}"))
}

fn not_verified(p: &Pair, what: &str) {
    assert_ne!(p.verdict, VerdictKind::Verified, "{what}: a wrong image verifies: {p:#?}");
}

// ---------------------------------------------------------------------
// Item 1: miss conservation (design 231r §4).

/// V2 (`bg_gic2`): the miss is keyed to the implicit guide's
/// specialisation, a unit nothing decides. `<order>` pays it, and the
/// second writing of `<order>`'s operand unit gives the same answer
/// (mutant S3: the sweep computed per call).
#[test]
fn v2_implicit_guide_miss_swept() {
    let c = case(MISSES, "bg_gic2");
    let p = pair(c);
    assert_eq!(p.facts.misses, 1, "Kiln notes the miss: {p:#?}");
    not_verified(&p, c.name);
    assert!(p.order_has(SPEC_MISS), "<order> pays the miss: {p:#?}");
    let (_, same) = order_traced(c);
    assert!(same, "order() and order_again() differ on <order>'s operand unit");
}

/// MF1 (`r3a_macro_explicit`, mutant R3): the miss of a macro-written
/// `explicit` is paid by the class's unit or by `<order>`.
/// Kiln `d3d1d6964` notes two misses here (one at `89a60edbe`).
#[test]
fn mf1_r3a_macro_explicit() {
    let c = case(MISSES, "r3a_macro_explicit");
    let p = pair(c);
    assert!(p.facts.misses >= 1, "Kiln notes the miss: {p:#?}");
    not_verified(&p, c.name);
    assert!(
        p.order_has(SPEC_MISS) || p.pre_has("G<n::S>::<operands>", SPEC_MISS),
        "the class unit or <order> pays the miss: {p:#?}"
    );
}

/// `probe/pm3`: a miss keyed to a unit that is decided is paid there,
/// and only there (mutant: the sweep ignores what `decide` paid).
#[test]
fn miss_keyed_to_decided_unit() {
    let c = case(MISSES, "pm3");
    let p = pair(c);
    assert_eq!(p.facts.misses, 1, "Kiln notes the miss: {p:#?}");
    not_verified(&p, c.name);
    assert!(p.pre_has("CD<n::S>::<operands>", SPEC_MISS), "the unit pays the miss: {p:#?}");
    assert!(!p.order_has(SPEC_MISS), "the miss is not paid twice: {p:#?}");
}

/// `bg_implicit_default`: a row and a miss of one implicit guide; the
/// row is compared and the miss is paid.
#[test]
fn g_implicit_guide_ctor_default() {
    let c = case(MISSES, "bg_implicit_default");
    let p = pair(c);
    assert!(p.facts.x_rows >= 1 && p.facts.misses >= 1, "a row and a miss: {p:#?}");
    not_verified(&p, c.name);
    assert!(p.any(SPEC_MISS), "the miss is paid: {p:#?}");
}

/// Class C3's own variants: a miss keyed to a declaration of another
/// file (owned and a dependency's) and to a function template
/// specialisation. Each is paid by its unit or by `<order>`, and the
/// wrong image never verifies.
#[test]
fn miss_keyed_elsewhere_is_paid() {
    for name in ["miss_other_file", "miss_read_only_file", "miss_fn_body"] {
        let c = case(MISSES, name);
        let p = pair(c);
        assert_eq!(p.facts.misses, 1, "{name}: Kiln notes the miss: {p:#?}");
        not_verified(&p, name);
        assert!(p.pre_any(SPEC_MISS), "{name}: the miss is paid: {p:#?}");
    }
}

/// Ledger row 108 (Kiln WP-4313), an expected-wrong pin: a C++26
/// expansion statement in a function that is not a template. Kiln
/// `d3d1d6964` notes one `SpecMiss` per expansion keyed to the
/// translation unit and records no row, so `<order>` pays it and the
/// translation unit is indeterminate (it fails closed; Kiln `89a60edbe`
/// noted none). The same body in a function template gets a row and no
/// miss. Kiln WP-4313 keys the rows to each expansion of the `template
/// for` body: when it is on the pin this fails, and the five fixtures of
/// row 108 go back to `differ/` and `rules/inert/` (the row's removal).
///
/// It is also, until WP-4313, the one test that drives `build` through
/// its `None` arm (a miss no unit holds: the TU-keyed miss maps to no
/// unit), so it kills mutant NU2 (`build` drops no-unit misses; re-check
/// e, N1). When WP-4313 lands that residual (`sf1-build-call-site`)
/// reopens.
#[test]
fn expansion_stmt_tu_miss_until_kiln_wp4313() {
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
    assert_eq!(
        facts(plain),
        (1, 1, 0, true),
        "(misses, keyed to the TU, rows, <order> pays): either Kiln WP-4313 landed (restore ledger \
         row 108's fixtures; residual sf1-build-call-site reopens), or `build` no longer owes a miss \
         no unit holds to <order> (its `None` arm changed: a wrong answer)"
    );
    let templ = "template <class T> int ex(T t) { int n = 0; template for (auto x : {1, 2}) { n += x; } return n; }\nint i = ex(0);\n";
    assert_eq!(facts(templ), (0, 0, 1, false), "the control: a row, no miss");
}

// ---------------------------------------------------------------------
// Item 3: alias CTAD (design 231r §5.1), since Kiln WP-4189.

/// The one site whose wrong image is not a Mismatch: nothing is decided.
const UNINSTANTIATED: &str = "g1_uninstantiated";

/// The seven V1/row-78 shapes: alias CTAD, whose deducibility check
/// Kiln substituted without a row or a miss before Kiln WP-4189. From
/// Kiln `d3d1d6964` (WP-270's pin) each has its row and no miss, and the
/// wrong image is a Mismatch by that row with no cause (WP-231's G1 is
/// deleted: merge round).
#[test]
fn alias_ctad_rejected_by_rows_since_kiln_wp4189() {
    for c in ALIAS_CTAD_CASES {
        let p = pair(c);
        assert_eq!(
            (p.verdict, p.facts.x_rows, p.facts.misses),
            (VerdictKind::Mismatch, 1, 0),
            "{}: Kiln WP-4189's row decides it: {p:#?}",
            c.name
        );
        assert!(p.pre_causes.is_empty(), "{}: decided by the row: {p:#?}", c.name);
    }
}

/// Alias CTAD at every placeholder site, in C++17 as an extension (Kiln,
/// as clang, accepts alias CTAD there with a warning) and made by a
/// macro: each is a Mismatch by Kiln WP-4189's row, no cause.
#[test]
fn alias_ctad_sites_rejected_by_rows_since_kiln_wp4189() {
    for c in ALIAS_CTAD_SITES.iter().filter(|c| c.name != UNINSTANTIATED) {
        let p = pair(c);
        assert_eq!(
            (p.verdict, p.facts.x_rows, p.facts.misses),
            (VerdictKind::Mismatch, 1, 0),
            "{}: Kiln WP-4189's row decides it: {p:#?}",
            c.name
        );
        assert!(p.pre_causes.is_empty(), "{}: decided by the row: {p:#?}", c.name);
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
/// each wrong image is a Mismatch by that row, with no cause.
#[test]
fn k7_rejected_by_rows_since_kiln_wp4191() {
    for c in K7 {
        let p = pair(c);
        assert_eq!(
            (p.verdict, p.facts.x_rows, p.facts.misses),
            (VerdictKind::Mismatch, 1, 0),
            "{}: Kiln WP-4191's row decides it: {p:#?}",
            c.name
        );
        assert!(p.pre_causes.is_empty(), "{}: decided by the row: {p:#?}", c.name);
    }
}

/// The coordinator's addition to item 4: K7 in a partial
/// specialisation's head (a class and a variable template). Since Kiln
/// WP-4210 (pin `d3d1d6964`) Kiln substitutes the NTTP's type during the
/// match (the twins are rejected, `slip_kiln --test nope_twins`), but
/// what the match binds is read only as its outcome, so the wrong image
/// still verifies: an expected-wrong pin of `partial-match-outcome-only`
/// (WP-267's partial-match units). When it closes, this fails: flip each
/// to "not Verified" and delete ledger row 100.
#[test]
fn k7_partial_pins_verify_until_partial_match_units() {
    for c in K7_PARTIAL {
        let p = pair(c);
        assert_eq!(
            (p.verdict, p.facts.x_rows, p.facts.misses),
            (VerdictKind::Verified, 0, 0),
            "{}: {PARTIAL_LIMIT} changed: flip this pin: {p:#?}",
            c.name
        );
    }
}

/// Ledger row 100 also covers two and three macro-written occurrences
/// since Kiln WP-4224. WP-267 closes `partial-match-outcome-only` for these
/// cases when Slip compares the rows of each partial match.
#[test]
fn k7_partial_macro_variants_verify_until_partial_match_units() {
    for c in K7_PARTIAL {
        for n in [2, 3] {
            let body = written_times(c.body, n, true).expect("repeat the K7 operand through MX");
            let p = pair(&Case { body: &body, ..*c });
            assert_eq!(
                (p.verdict, p.facts.x_rows, p.facts.misses),
                (VerdictKind::Verified, 0, 0),
                "{} x{n} macro=true: {PARTIAL_LIMIT}, ledger row 100: {p:#?}",
                c.name
            );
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
    const MISS: (VerdictKind, usize, usize) = (Mismatch, 0, 1);
    const ROW: (VerdictKind, usize, usize) = (Mismatch, 1, 0);

    // Object-like, function-like, nested, partial qualifier, whole type.
    let matrix = [
        (Class, [V, V, V, V, MISS]),
        (Variable, [V, V, V, V, MISS]),
        (MemberClass, [MISS, MISS, MISS, V, MISS]),
        (MemberVariable, [MISS, MISS, MISS, V, MISS]),
        (NestedNamespace, [V, V, V, V, MISS]),
        (InFunction, [V, V, V, V, MISS]),
        (IncludedHeader, [V, V, V, V, MISS]),
        (Requires, [V, V, V, V, MISS]),
        (DefaultArgs, [V, V, V, V, MISS]),
        (TemplateTemplateParameter, [V, V, V, V, MISS]),
        (FunctionPointer, [V, V, V, V, V]),
        (ConstPointer, [V, V, V, V, MISS]),
        (Decltype, [MISS, MISS, MISS, V, V]),
        (Alias, [ROW, ROW, ROW, ROW, ROW]),
        (EnableIf, [V, V, V, V, V]),
        (TwoNttps, [V, V, V, V, MISS]),
    ];
    for (head, row) in matrix {
        for (form, expected) in MACRO_FORMS.into_iter().zip(row) {
            let name = format!("{head:?}-{form:?}");
            let generated = source(head, form);
            let header = generated.header.as_deref().map(|text| [("partial.h", text)]);
            let files = header.as_ref().map_or(&[][..], |files| &files[..]);
            let c = Case { files, ..Case::new(&name, "", cases::Nope::Accepts, &generated.main) };
            let p = pair(&c);
            assert_eq!(
                (p.verdict, p.facts.x_rows, p.facts.misses),
                expected,
                "{name}: {PARTIAL_LIMIT}, ledger row 100: {p:#?}"
            );
        }
    }
}

/// The review fixtures are also pinned as written. They include mixed
/// spellings, repeated occurrences, a macro spelling the whole partial,
/// and constraints whose `X` is outside the NTTP type. WP-267 must flip
/// the wrong images that still verify, while preserving the rejections.
#[test]
fn k7_partial_neighbours_verify_until_partial_match_units() {
    macro_rules! fixture {
        ($name:literal, $verdict:ident, $rows:literal, $misses:literal) => {
            (
                $name,
                include_str!(concat!("head_coverage/k7-partial/", $name, ".cpp")),
                (VerdictKind::$verdict, $rows, $misses),
            )
        };
    }
    for (name, body, expected) in [
        fixture!("a_class_x1_mx", Verified, 0, 0),
        fixture!("a_var_x1_mx", Verified, 0, 0),
        fixture!("b_class_mixed", Verified, 0, 0),
        fixture!("b_var_mixed", Verified, 0, 0),
        fixture!("c2_class_mx_param", Verified, 0, 0),
        fixture!("c_class_mx_whole", Mismatch, 0, 1),
        fixture!("d_member_x1", Verified, 0, 0),
        fixture!("d_member_x2_mx", Mismatch, 0, 1),
        fixture!("e_nested_ns_x1", Verified, 0, 0),
        fixture!("e_nested_ns_x2_mx", Verified, 0, 0),
        fixture!("f_fnptr_x1", Verified, 0, 0),
        fixture!("f_fnptr_x2_mx", Verified, 0, 0),
        fixture!("g_in_fn_x2_mx", Verified, 0, 0),
        fixture!("j_class_x2_mx_value", Verified, 0, 0),
        fixture!("ours_class_alias_pack_mx", Mismatch, 0, 1),
        fixture!("ours_class_qualifier_mx", Verified, 0, 0),
        fixture!("ours_member_var_x2_mx", Mismatch, 0, 1),
        fixture!("ours_nested_var_name_mx", Verified, 0, 0),
        fixture!("r1_alias_tmpl_mx", Mismatch, 1, 0),
        fixture!("r1_alias_tmpl_plain", Mismatch, 1, 0),
        fixture!("r1_const_ref_mx", Verified, 0, 0),
        fixture!("r1_decltype_mx", Mismatch, 0, 1),
        fixture!("r1_decltype_plain", Verified, 0, 0),
        fixture!("r1_deep_member_x1_mx", Mismatch, 0, 1),
        fixture!("r1_default_args_mx", Verified, 0, 0),
        fixture!("r1_enable_if_mx", Verified, 0, 0),
        fixture!("r1_macro_whole_partial", Verified, 0, 0),
        fixture!("r1_member_var_x1_mx", Mismatch, 0, 1),
        fixture!("r1_member_x1_mx", Mismatch, 0, 1),
        fixture!("r1_name_only_x1_mx", Verified, 0, 0),
        fixture!("r1_nested_macro_x2", Verified, 0, 0),
        fixture!("r1_object_macro_x1", Verified, 0, 0),
        fixture!("r1_object_macro_x2", Verified, 0, 0),
        fixture!("r1_qual_prefix_mx", Verified, 0, 0),
        fixture!("r1_qualifier_x2", Verified, 0, 0),
        fixture!("r1_requires_clause_mx", Mismatch, 1, 0),
        fixture!("r1_requires_clause_plain", Mismatch, 1, 0),
        fixture!("r1_requires_mx", Verified, 0, 0),
        fixture!("r1_ttp_mx", Verified, 0, 0),
        fixture!("r1_two_nttps_mx", Verified, 0, 0),
        fixture!("r1_var_nested_ns_x1_mx", Verified, 0, 0),
        fixture!("r1_xfile", Verified, 0, 0),
    ] {
        let files: &[(&str, &str)] = if name == "r1_xfile" {
            &[("r1_xfile_w.h", include_str!("head_coverage/k7-partial/r1_xfile_w.h"))]
        } else {
            &[]
        };
        let p = pair(&Case { files, ..Case::new(name, "", cases::Nope::Accepts, body) });
        assert_eq!(
            (p.verdict, p.facts.x_rows, p.facts.misses),
            expected,
            "{name}: {PARTIAL_LIMIT}, ledger row 100: {p:#?}"
        );
    }
}

/// The raw spellings of the K7 shapes are substituted: Mismatch by row.
#[test]
fn k7_raw_controls_mismatch_by_row() {
    for c in K7_CONTROLS {
        let p = pair(c);
        assert!(p.facts.x_rows >= 1, "{}: Kiln records the row: {p:#?}", c.name);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{}: rejected: {p:#?}", c.name);
        assert!(p.pre_causes.is_empty(), "{}: decided by the row: {p:#?}", c.name);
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
        assert_eq!(
            (p.verdict, p.facts.x_rows, p.facts.misses),
            (VerdictKind::Verified, 0, 0),
            "{}: {PARTIAL_LIMIT} changed: flip this pin: {p:#?}",
            c.name
        );
    }
}

/// `ps_macro` (`void_t<MX(typename T::X)>` in the partial's argument
/// list): an expected-wrong pin to Kiln `89a60edbe`. Since Kiln WP-4193
/// (pin `d3d1d6964`: the partial's argument list has its own occurrence
/// scope, and a macro-made occurrence is a miss) Kiln notes a miss keyed
/// to the partial, which its unit pays: rejected.
#[test]
fn ps_macro_rejected_by_miss_since_kiln_wp4193() {
    let c = case(PARTIAL, "ps_macro");
    let p = pair(c);
    assert_eq!(p.facts.misses, 1, "Kiln notes the miss: {p:#?}");
    not_verified(&p, c.name);
    assert!(
        p.pre_has("PS<type-parameter-0-0, void>::<operands>", SPEC_MISS),
        "the partial's unit pays the miss: {p:#?}"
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

/// `swap/pre.cpp` -> `swap/post.cpp` (relocate `n1::A => n2`,
/// `n2::B => n1`): which `f` each `R<...>` calls is exchanged (clang 19:
/// `-DPROOF` fires on post), and the rows of `R`, keyed by the alias
/// template, are one set `{n1::f, n2::f}` before and after. An
/// expected-wrong pin: when per-specialisation alias keys land (Kiln
/// KR-F, WP-3550; WP-153 stage d), this fails: flip it to "not Verified"
/// and strike the limit from the spec in that change.
#[test]
fn lset_swap_pin_verifies_until_alias_keys() {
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
        run(&[("swap.h", SWAP_H), ("main.cpp", text)], "c++20", &[], &[], rules, &mut |i, o, _| {
            out = Some(digest(i, o));
        });
        out.expect("digested")
    };
    let pre = side(SWAP_PRE, &RuleTable::empty());
    let post = side(SWAP_POST, &rules);
    let p = compare(&pre, &post, head231r::Facts::default());
    assert_eq!(p.verdict, VerdictKind::Verified, "{SET_LIMIT} changed: flip this pin: {p:#?}");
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
/// alias-default shapes are decided too. The K7 partial-match pins also
/// verify through `MX` since WP-4224. The other partial-match pins verify
/// only without a macro, except `c2_member_partial`, whose unit pays the
/// miss in both forms. WP-267 closes `partial-match-outcome-only`.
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
        .chain(FRAMES);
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
    let mut verifying = Vec::new();
    let mut expected = Vec::new();
    let partials = K7_PARTIAL.iter().map(|c| (c, true)).chain(PARTIAL.iter().map(|c| (c, false)));
    for (c, macro_verifies) in partials {
        for (n, mx) in [(2, false), (3, false), (2, true), (3, true)] {
            let Some(body) = written_times(c.body, n, mx) else { continue };
            let p = pair(&Case { body: &body, ..*c });
            let name = format!("{} x{n} macro={mx}", c.name);
            if p.verdict == VerdictKind::Verified {
                verifying.push(name.clone());
            }
            if (!mx || macro_verifies) && c.name != "c2_member_partial" {
                expected.push(name);
            }
        }
    }
    assert_eq!(verifying, expected, "{PARTIAL_LIMIT}: a pin changed");
}

/// `<order>`'s operand unit's name, as `Output::names` gives it.
#[test]
fn order_operands_name() {
    let p = pair(case(MISSES, "bg_gic2"));
    assert!(p.pre_causes.iter().any(|(n, _)| n == ORDER_OPERANDS), "{p:#?}");
}
