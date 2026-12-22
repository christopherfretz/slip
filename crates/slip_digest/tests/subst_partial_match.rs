//! Permanent tests for WP-267 (WP-153 stage a, `spec/digest.md` §2.5):
//! one substitution unit per committed `PartialMatch` key, its stream the
//! key's rows and the selections recorded in its root.
//!
//! Every case is a partial specialisation whose argument list names
//! `typename T::X`, matched with `T = NS::S`. `NS::S` derives from `Base`,
//! which has its own `X`.
//!
//! - **Wrong image**: the post renames `NS::S::X` to `h` (rule `h -> X`)
//!   and leaves the pattern alone, so the post's `T::X` binds `Base::X`.
//!   The specialisation matches on both sides with the same arguments;
//!   the substitution unit must reject the changed binding (design 267r).
//! - **Control**: the post relocates `NS` from `n` to `m` (rule `m -> n`),
//!   a refactor that keeps every binding. It must verify.
//!
//! Repeated arguments get separate keyed rows, including the macro-written
//! arguments covered by Kiln WP-4456.
//!
//! Every case declares which sections of the unit's stream carry the
//! wrong image's difference (`carried`, design 267r2 §3 step 6): the
//! harness traces each substitution unit on both sides and asserts that
//! exactly those sections differ, and that none differs on the control.

#![allow(clippy::too_many_lines, reason = "integration test suite with C++ fixtures")]

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::written_refs::{
    RootSlot, SPEC_BUILTIN, SUBST_EXPANDED, SUBST_NO_ACCOUNT, SpecMiss, SpecMissFrame,
    SubstAccountCommit, SubstDelegation, SubstKind, SubstOutcome, SubstRef, Unrecorded,
};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::{Group, GroupClass, group_digest, tu_digest};
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_verify::compare::{Exemptions, compare_groups, verdict};

#[path = "subst_partial_match/attempt_adl.rs"]
mod attempt_adl;
#[path = "subst_partial_match/attempt_builtin.rs"]
mod attempt_builtin;
#[path = "subst_partial_match/attempt_places.rs"]
mod attempt_places;
#[path = "subst_partial_match/attempts.rs"]
mod attempts;
#[path = "subst_partial_match/indeterminate_attempt.rs"]
mod indeterminate_attempt;
#[path = "subst_partial_match/recheck_cases.rs"]
mod recheck_cases;
#[path = "subst_partial_match/review_cases.rs"]
mod review_cases;
#[path = "subst_partial_match/subst_keyed.rs"]
mod subst_keyed;
#[path = "subst_partial_match/wp548_base_clause_chain.rs"]
mod wp548_base_clause_chain;

/// `Base::X` exists; `NS::S` declares `MEMBER` (`X` in the pre, `h` in
/// the wrong image's post).
const HEAD: &str = "struct Base { struct X { int m; }; template <class> struct Z { int m; }; };\n\
namespace NS { struct S : Base { struct MEMBER { int m; }; }; }\n\
template <class...> using void_t = void;\n\
#define MX(a) a\n\
#define TX(T) typename T::X\n";

/// The prefix of a substitution unit's name (`names.rs`).
const UNIT_NAME: &str = "bindings in the match of";

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn ns_key(ns: &str) -> Digest {
    Key { kind: KeyKind::Namespace, parent: Parent::Root, name: ident(ns), disc: None }.id()
}

/// `n::S::h` (post) is `n::S::X` (pre).
fn rename_rule() -> RuleTable {
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key("n")),
        name: ident("S"),
        disc: None,
    }
    .id();
    RuleTable::new(vec![Rule {
        parent: Parent::Unit(cls),
        kind: KeyKind::Class,
        name: ident("h"),
        disc: None,
        to_parent: Parent::Unit(cls),
        to_name: ident("X"),
    }])
    .expect("valid rule table")
}

/// `m` (post) is `n` (pre).
fn relocate_rule() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("m"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("n"),
    }])
    .expect("valid rule table")
}

/// The front end's own count of what the case is about: committed
/// `PartialMatch` keys and their keyed rows.
#[derive(Debug, Default)]
struct Table {
    partial_keys: usize,
    keyed_rows: usize,
    all_rows: usize,
    unaccounted: Vec<Option<u16>>,
    /// Committed keys by Kiln's kind (index: `PartialMatch` 1,
    /// `Satisfaction` 2, `DefaultArg` 3, `Alias` 4), compared with the
    /// digest's `digest.substitution.keys.<kind>` ([`assert_keys`]).
    keys: [usize; 5],
    nttp_types: usize,
    /// Kiln WP-4986's base-clause keys.
    base_clauses: usize,
    /// Kiln WP-4996's initializer and constant-evaluated body keys.
    var_inits: usize,
    constexpr_bodies: usize,
    /// WP-4670 PR4's discarded deductions, counted separately from matches.
    deductions: Vec<SubstOutcome>,
    /// Each substitution unit's traced stream, by section.
    streams: Streams,
}

/// A section of a substitution unit's stream (`spec/digest.md` §2.5,
/// design 267r2 §3 step 6): `head` is `k`, `form`, `outcome` and
/// `deduced`; `slots` the root; `rows` the keyed rows; `edges` the delegations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Head,
    Slots,
    Rows,
    Edges,
    Attempt,
}

use Section::{Edges, Head, Rows, Slots};

impl Section {
    fn of(label: &str) -> Self {
        match label {
            "head" => Head,
            "slots" => Slots,
            "rows" => Rows,
            "edges" => Edges,
            "attempt" => Self::Attempt,
            other => panic!("unknown section {other}"),
        }
    }
}

/// Each substitution unit's stream (by its key), cut at its sections.
#[derive(Default)]
struct Streams(BTreeMap<Digest, Vec<(Section, Vec<u8>)>>);

impl std::fmt::Debug for Streams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} traced units", self.0.len())
    }
}

/// The index of `kind` in [`Table::keys`].
fn kind_index(kind: SubstKind) -> usize {
    match kind {
        SubstKind::PartialMatch => 1,
        SubstKind::Satisfaction => 2,
        SubstKind::DefaultArg => 3,
        SubstKind::Alias => 4,
        SubstKind::Deduction => 5,
        SubstKind::NttpType => 6,
        SubstKind::BaseClause => 7,
        SubstKind::VarInit => 8,
        SubstKind::ConstexprBody => 9,
    }
}

const KIND_WORDS: [&str; 5] = ["unknown", "partial_match", "satisfaction", "default_arg", "alias"];

fn digest_cpp(src: &str, rules: &RuleTable, args: &[&str]) -> (Output, Table) {
    inspect_cpp(src, rules, args, |_| ())
}

fn inspect_cpp(
    src: &str,
    rules: &RuleTable,
    args: &[&str],
    inspect: impl FnOnce(&Ast),
) -> (Output, Table) {
    inspect_cpp_with(src, rules, &Extra { args, ..Extra::default() }, inspect)
}

fn inspect_cpp_with(
    src: &str,
    rules: &RuleTable,
    extra: &Extra<'_>,
    inspect: impl FnOnce(&Ast),
) -> (Output, Table) {
    inspect_std(src, "c++20", rules, extra, inspect)
}

fn inspect_std(
    src: &str,
    std: &str,
    rules: &RuleTable,
    extra: &Extra<'_>,
    inspect: impl FnOnce(&Ast),
) -> (Output, Table) {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
    let mut out = None;
    parse_with_tables(&snippet, extra, |p| {
        assert_eq!(p.errors, 0, "parse errors: {}\n{src}", p.diagnostics);
        inspect(p.ast);
        let refs = &p.ast.written_refs;
        let mut t = Table::default();
        for (id, k) in refs.subst_keys() {
            if k.kind == SubstKind::Deduction {
                t.deductions.push(k.outcome);
            } else if k.kind == SubstKind::NttpType {
                t.nttp_types += 1;
            } else if k.kind == SubstKind::BaseClause {
                t.base_clauses += 1;
            } else if k.kind == SubstKind::VarInit {
                t.var_inits += 1;
            } else if k.kind == SubstKind::ConstexprBody {
                t.constexpr_bodies += 1;
            } else {
                t.keys[kind_index(k.kind)] += 1;
            }
            t.all_rows += refs.subst_rows(id).len();
            if k.kind == SubstKind::PartialMatch {
                t.partial_keys += 1;
                t.keyed_rows += refs.subst_rows(id).len();
                t.unaccounted.push(k.unaccounted());
            }
        }
        let ro_fn = |_f: slip_kiln::kiln::source::FileId| false;
        let path = |f: slip_kiln::kiln::source::FileId| p.sm.file_name(f).as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules,
            read_only: ReadOnly::new(&ro_fn),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        let o = digest(&input, &opts);
        t.streams = traced_units(&input, &opts, &o);
        out = Some((o, t));
    })
    .expect("snippet parses");
    out.expect("digest produced")
}

/// The substitution units of `o`, written again into traced streams and
/// cut at their sections.
fn traced_units(input: &Input<'_>, opts: &Options<'_>, o: &Output) -> Streams {
    let keys: BTreeSet<Digest> =
        o.names.iter().filter(|(_, n)| is_substitution_unit(n)).map(|(k, _)| *k).collect();
    let keys: Vec<Digest> = keys.into_iter().collect();
    let traced = slip_digest::trace::trace(input, opts, &keys);
    assert!(!traced.panicked, "the second writing panicked");
    let mut streams = Streams::default();
    for t in traced.traces {
        let mut cut = Vec::new();
        for (i, &(label, at)) in t.sections.iter().enumerate() {
            let end = t.sections.get(i + 1).map_or(t.stream.len() as u64, |next| next.1);
            let bytes =
                t.stream[usize::try_from(at).unwrap()..usize::try_from(end).unwrap()].to_vec();
            cut.push((Section::of(label), bytes));
        }
        let labels = cut.iter().map(|(s, _)| *s).collect::<Vec<_>>();
        assert!(
            matches!(
                labels.as_slice(),
                [Head, Slots, Rows, Edges] | [Head, Slots, Rows, Edges, Section::Attempt]
            ),
            "a substitution unit's sections: {labels:?}"
        );
        streams.0.insert(t.key, cut);
    }
    streams
}

/// The sections that differ between the units both images have.
fn differing(pre: &Table, post: &Table) -> BTreeSet<Section> {
    let mut out = BTreeSet::new();
    for (key, a) in &pre.streams.0 {
        if let Some(b) = post.streams.0.get(key) {
            for ((section, x), (_, y)) in a.iter().zip(b) {
                if x != y {
                    out.insert(*section);
                }
            }
        }
    }
    out
}

/// The sections that carry the wrong image's difference are exactly
/// `carried`, and none differs on the control (design 267r2 §3 step 6).
fn assert_sections(name: &str, pre: &Table, wrong: &Table, control: &Table, carried: &[Section]) {
    assert!(!pre.streams.0.is_empty(), "{name}: no traced substitution unit");
    let carried: BTreeSet<Section> = carried.iter().copied().collect();
    assert_eq!(differing(pre, wrong), carried, "{name}: sections carrying the wrong image");
    assert_eq!(
        differing(pre, control),
        BTreeSet::new(),
        "{name}: sections differing on the control"
    );
}

/// The digest's key counters agree with the front end's own count, kind
/// by kind (design 267r2 §7.2).
fn assert_keys(out: &Output, table: &Table) {
    for (i, word) in KIND_WORDS.iter().enumerate() {
        assert_eq!(
            counter(out, &format!("digest.substitution.keys.{word}")),
            table.keys[i] as u64,
            "keys of kind {word}: {table:?}"
        );
    }
    assert_eq!(counter(out, "digest.substitution.keys.deduction"), table.deductions.len() as u64);
    assert_eq!(counter(out, "digest.substitution.keys.nttp_type"), table.nttp_types as u64);
    assert_eq!(counter(out, "digest.substitution.keys.base_clause"), table.base_clauses as u64);
    assert_eq!(counter(out, "digest.substitution.keys.var_init"), table.var_inits as u64);
    assert_eq!(
        counter(out, "digest.substitution.keys.constexpr_body"),
        table.constexpr_bodies as u64
    );
}

fn source(body: &str, ns: &str, member: &str) -> String {
    format!("{HEAD}{body}").replace("NS", ns).replace("MEMBER", member)
}

fn counter(o: &Output, name: &str) -> u64 {
    o.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
}

fn assert_row_count(out: &Output, table: &Table) {
    assert_eq!(counter(out, "digest.substitution.rows"), table.all_rows as u64);
    assert_keys(out, table);
}

fn unit_names(o: &Output) -> Vec<&str> {
    o.names.iter().map(|(_, n)| n.as_str()).filter(|n| n.starts_with(UNIT_NAME)).collect()
}

fn is_substitution_unit(name: &str) -> bool {
    name.starts_with(UNIT_NAME)
        || name.starts_with("bindings in alias ")
        || name.starts_with("bindings in default argument ")
        || name.starts_with("bindings in the satisfaction of ")
        || name.starts_with("bindings in deduction of ")
}

fn causes(o: &Output) -> Vec<(String, Cause)> {
    let names: BTreeMap<Digest, &str> = o.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    o.causes.iter().map(|(k, c)| ((*names.get(k).unwrap_or(&"?")).to_owned(), *c)).collect()
}

fn substitution_causes(o: &Output) -> Vec<(String, Cause)> {
    causes(o)
        .into_iter()
        .filter(|(n, _)| is_substitution_unit(n) || n.starts_with("<substitution"))
        .collect()
}

#[derive(Debug)]
struct Pair {
    kind: VerdictKind,
    findings: Vec<(FindingKind, String)>,
}

fn compare(pre: &Output, post: &Output) -> Pair {
    let pg: Vec<&Group> = pre.digests.groups.iter().collect();
    let qg: Vec<&Group> = post.digests.groups.iter().collect();
    let cmp = compare_groups(&pg, &qg, &Exemptions::default()).expect("comparable");
    let zero = Digest([0; 32]);
    let v = verdict(cmp, zero, zero, 64);
    let names: BTreeMap<Digest, &str> =
        pre.names.iter().chain(post.names.iter()).map(|(k, n)| (*k, n.as_str())).collect();
    let findings = v
        .findings
        .iter()
        .map(|f| (f.kind, f.key.and_then(|k| names.get(&k).copied()).unwrap_or("?").to_owned()))
        .collect();
    Pair { kind: v.kind, findings }
}

/// Pin producer counts, all changed units and a binding-preserving relocation.
fn assert_substitution_proof(
    name: &str,
    [pre, wrong, control]: [&(Output, Table); 3],
    keys: [usize; 5],
    (partial_rows, all_rows): (usize, usize),
    carried: &[Section],
    wrong_names: &[&str],
) {
    for (label, (out, table)) in [("pre", pre), ("wrong", wrong), ("control", control)] {
        assert_eq!(table.keys, keys, "{name} {label}: {table:?}");
        assert_eq!(table.unaccounted, vec![Some(0); keys[kind_index(SubstKind::PartialMatch)]]);
        assert_eq!((table.keyed_rows, table.all_rows), (partial_rows, all_rows));
        assert_eq!(table.streams.0.len(), keys.iter().sum::<usize>(), "{name} {label}");
        assert_eq!(causes(out), [], "{name} {label}");
        assert_row_count(out, table);
    }
    assert_sections(name, &pre.1, &wrong.1, &control.1, carried);
    let wrong = compare(&pre.0, &wrong.0);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{name}: wrong {wrong:?}");
    let expected: Vec<_> =
        wrong_names.iter().map(|unit| (FindingKind::DerivedChanged, (*unit).to_owned())).collect();
    assert_eq!(wrong.findings, expected, "{name}: wrong {wrong:?}");
    let control = compare(&pre.0, &control.0);
    assert_eq!(control.kind, VerdictKind::Verified, "{name}: control {control:?}");
    assert!(control.findings.is_empty(), "{name}: control {control:?}");
}

/// Runs the wrong image and the control of one case and checks both.
/// `units` is how many substitution units the pre has; `rows`, how many
/// keyed rows Kiln records for its matches (0: only the root sees the
/// binding, design 231r KR-B); `carried`, the sections of the unit that
/// differ on the wrong image.
fn case(name: &str, body: &str, units: usize, rows: usize, carried: &[Section]) {
    let empty = RuleTable::empty();

    // The pre: a unit per committed `PartialMatch` key, no fail-closed cause.
    let (pre, table) = digest_cpp(&source(body, "n", "X"), &empty, &[]);
    assert_eq!(unit_names(&pre).len(), units, "{name}: units {:?}", unit_names(&pre));
    assert!(table.partial_keys >= units, "{name}: {table:?}");
    assert_eq!(
        counter(&pre, "digest.substitution.units.partial_match"),
        u64::try_from(units).unwrap(),
        "{name}"
    );
    assert_eq!(table.keyed_rows, rows, "{name}: {table:?}");
    let bad: Vec<_> = causes(&pre)
        .into_iter()
        .filter(|(n, _)| n.starts_with(UNIT_NAME) || n.starts_with("<substitution"))
        .collect();
    assert!(bad.is_empty(), "{name}: fail-closed substitution causes {bad:?}");
    let (post, post_table) = digest_cpp(&source(body, "n", "h"), &rename_rule(), &[]);
    let (relocated, relocated_table) = digest_cpp(&source(body, "m", "X"), &relocate_rule(), &[]);
    assert_sections(name, &table, &post_table, &relocated_table, carried);

    // The wrong image: rejected by a substitution unit.
    let wrong = compare(&pre, &post);
    assert_ne!(wrong.kind, VerdictKind::Verified, "{name}: wrong image verified");
    assert!(
        wrong
            .findings
            .iter()
            .any(|(k, n)| *k == FindingKind::DerivedChanged && n.starts_with(UNIT_NAME)),
        "{name}: no substitution unit among the findings {:?}",
        wrong.findings
    );

    // The control: the relocation verifies.
    let control = compare(&pre, &relocated);
    assert_eq!(control.kind, VerdictKind::Verified, "{name}: control {:?}", control.findings);
    assert_row_count(&pre, &table);
}

/// A case whose substitution units refuse on every image for `cause`
/// (`spec/digest.md` §2.5): the wrong image is not verified, the control
/// is indeterminate on a substitution unit, and the wrong image's
/// difference is in `carried` (design 267r2 §3 steps 2, 5, 7, 8).
fn refused_images(
    name: &str,
    [pre, wrong, control]: [&(Output, Table); 3],
    cause: &'static str,
    carried: &[Section],
) {
    for (tag, (out, _)) in [("pre", pre), ("wrong", wrong), ("control", control)] {
        assert!(
            causes(out).iter().any(|(unit, c)| {
                unit.starts_with(UNIT_NAME) && *c == Cause::Unaccounted(cause)
            }),
            "{name} {tag}: no {cause} on a substitution unit: {:?}",
            causes(out)
        );
    }
    assert_sections(name, &pre.1, &wrong.1, &control.1, carried);
    let verdict = compare(&pre.0, &wrong.0);
    assert_ne!(verdict.kind, VerdictKind::Verified, "{name}: wrong image verified");
    let verdict = compare(&pre.0, &control.0);
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{name}: control {verdict:?}");
    assert!(
        verdict.findings.iter().any(|(kind, unit)| {
            *kind == FindingKind::DerivedIndeterminate && unit.starts_with(UNIT_NAME)
        }),
        "{name}: control {verdict:?}"
    );
    for (out, table) in [pre, wrong, control] {
        assert_row_count(out, table);
    }
}

// ---- The four V3 repros of WP-231 review b ----

#[test]
fn v3_p_partial_spec_args() {
    case(
        "p_partial_spec_args",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn v3_p_var_partial_spec_args() {
    case(
        "p_var_partial_spec_args",
        "template <class T, class = void> constexpr int pv = 0;\n\
         template <class T> constexpr int pv<T, void_t<typename T::X>> = 0;\n\
         int u = pv<NS::S>;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn v3_c2_partial_spec_args_member_of_class_tmpl() {
    case(
        "c2",
        "template <class P> struct O { template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; }; };\n\
         int u = O<int>::PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn v3_c3_partial_spec_args_used_in_fn_tmpl() {
    case(
        "c3",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class T> int g() { return PS<T>::v; }\n\
         int u = g<NS::S>();\n",
        1,
        1,
        &[Slots, Rows],
    );
}

// ---- Design 231r's `ps_*` cases ----

#[test]
fn ps_class() {
    case(
        "ps_class",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn ps_var() {
    case(
        "ps_var",
        "template <class T, class = void> constexpr int pv = 0;\n\
         template <class T> constexpr int pv<T, void_t<typename T::X>> = 0;\n\
         int u = pv<NS::S>;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn ps_member() {
    case(
        "ps_member",
        "template <class Q> struct Host {\n\
           template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
           template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         };\n\
         int u = Host<int>::PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn ps_in_fn() {
    case(
        "ps_in_fn",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class U> int f() { return PS<U>::v; }\n\
         int u = f<NS::S>();\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn ps_macro_rows_since_kiln_wp4456() {
    case(
        "ps_macro",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<MX(typename T::X)>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn ps_macro_twice_rows_since_kiln_wp4456() {
    case(
        "ps_macro_twice",
        "template <class T, class = void, class = void> struct PS3 { static constexpr int v = 0; };\n\
         template <class T> struct PS3<T, void_t<MX(typename T::X)>, void_t<MX(typename T::X)>> { static constexpr int v = 0; };\n\
         int u = PS3<NS::S>::v;\n",
        1,
        2,
        &[Slots, Rows],
    );
}

// ---- Design 231r's probes ----

/// Both occurrences have their own row since Kiln WP-4193.
#[test]
fn probe_tw1() {
    case(
        "tw1",
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        2,
        &[Slots, Rows],
    );
}

#[test]
fn probe_tw2() {
    case(
        "tw2",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X, typename T::X *, decltype(sizeof(typename T::X))>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        3,
        &[Slots, Rows],
    );
}

#[test]
fn probe_tw3() {
    case(
        "tw3",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { typename T::X m; static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

#[test]
fn probe_pm1_rows_since_kiln_wp4456() {
    case(
        "probe_pm1",
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<MX(typename T::X)>, void_t<MX(typename T::X)>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        2,
        &[Slots, Rows],
    );
}

#[test]
fn probe_pm2_rows_since_kiln_wp4456() {
    case(
        "probe_pm2",
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<TX(T)>, void_t<TX(T) *>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        2,
        &[Slots, Rows],
    );
}

// ---- Variants of the implementer (WP-267 handback) ----

/// A partial at namespace scope, in a namespace of its own.
#[test]
fn variant_namespace_scope() {
    case(
        "namespace_scope",
        "namespace lib { template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; }; }\n\
         int u = lib::PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

/// A partial of a member template of a plain class.
#[test]
fn variant_class_scope() {
    case(
        "class_scope",
        "struct Host { template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; }; };\n\
         int u = Host::PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

/// A variable partial whose argument is a pointer to the bound type.
#[test]
fn variant_var_pointer() {
    case(
        "var_pointer",
        "template <class T, class = void> constexpr int pv = 0;\n\
         template <class T> constexpr int pv<T, void_t<typename T::X *>> = 1;\n\
         int u = pv<NS::S>;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

/// A partial matched inside another partial's member: two matches.
#[test]
fn variant_nested() {
    case(
        "nested",
        "template <class T, class = void> struct In { static constexpr int v = 0; };\n\
         template <class T> struct In<T, void_t<typename T::X>> { static constexpr int v = 1; };\n\
         template <class T, class = void> struct Out { static constexpr int v = 0; };\n\
         template <class T> struct Out<T, void_t<typename T::X>> { static constexpr int v = In<T>::v; };\n\
         int u = Out<NS::S>::v;\n",
        2,
        2,
        &[Slots, Rows],
    );
}

/// The match reached only from a function template's instantiation,
/// deduced from a call.
#[test]
fn variant_from_deduced_fn_template() {
    case(
        "from_deduced_fn_template",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class U> int f(U) { return PS<U>::v; }\n\
         int u = f(NS::S{});\n",
        1,
        1,
        &[Slots, Rows],
    );
}

/// The bound type written by a macro that spells the whole name.
#[test]
fn variant_macro_whole_name_rows_since_kiln_wp4456() {
    case(
        "variant_macro_whole_name",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<TX(T)>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

/// The bound type written three times, in three arguments.
#[test]
fn variant_written_three_times() {
    case(
        "written_three_times",
        "template <class T, class = void, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>, void_t<typename T::X>, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        3,
        &[Slots, Rows],
    );
}

/// The bound type written twice in one argument.
#[test]
fn variant_written_twice_one_argument() {
    case(
        "written_twice_one_argument",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X, typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        2,
        &[Slots, Rows],
    );
}

/// Two uses of one specialisation: one key, one unit.
#[test]
fn variant_two_uses_one_key() {
    case(
        "two_uses_one_key",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n\
         int w = PS<NS::S>::v + 1;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

/// A pack in the partial's arguments.
#[test]
fn variant_pack() {
    case(
        "pack",
        "template <class... T> struct L {};\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class... T> struct PS<L<T...>, void_t<typename T::X...>> { static constexpr int v = 0; };\n\
         int u = PS<L<NS::S, NS::S>>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

/// A non-type argument: the slot holds the deduced value; the bound type
/// is under `sizeof`.
#[test]
fn variant_nttp_value() {
    case(
        "nttp_value",
        "template <class T, int = 0> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, sizeof(typename T::X) * 0> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
        &[Slots, Rows],
    );
}

/// WP-4670 PR2 retains a failed lookup in a partial match. Rejection at the
/// deduction step before the lookup still creates no key.
#[test]
fn nope_records_failed_match_only_when_lookup_was_attempted() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::Nope>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n";
    let (pre, table) = inspect_cpp(&source(body, "n", "X"), &RuleTable::empty(), &[], |ast| {
        let refs = &ast.written_refs;
        let (id, key) = refs.subst_keys().next().expect("failed partial match");
        assert_eq!(key.outcome, SubstOutcome::Failed);
        assert_eq!(key.unaccounted(), Some(0));
        assert_eq!(
            refs.subst_fail(id).unwrap().reason.spelling(),
            "sema_typename_nested_not_found"
        );
    });
    assert_eq!(table.partial_keys, 1, "{table:?}");
    assert_eq!(
        unit_names(&pre),
        ["bindings in the match of PS<type-parameter-0-0, void> for <n::S, void>"]
    );
    assert!(substitution_causes(&pre).is_empty(), "{:?}", causes(&pre));

    let unreachable = body.replace("PS<T, void_t", "PS<T*, void_t");
    let (pre, table) = digest_cpp(&source(&unreachable, "n", "X"), &RuleTable::empty(), &[]);
    assert_eq!(table.partial_keys, 0, "{table:?}");
    assert!(unit_names(&pre).is_empty(), "{:?}", unit_names(&pre));
}

/// The unit's own name and the counters of the keys.
#[test]
fn unit_name_and_counters() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n";
    let (pre, _) = digest_cpp(&source(body, "n", "X"), &RuleTable::empty(), &[]);
    assert_eq!(
        unit_names(&pre),
        ["bindings in the match of PS<type-parameter-0-0, void> for <n::S, void>"]
    );
    assert_eq!(counter(&pre, "digest.substitution.keys.partial_match"), 1);
    assert_eq!(counter(&pre, "digest.substitution.units.partial_match"), 1);
    assert_eq!(counter(&pre, "digest.substitution.sentinels"), 0);
}

/// A match whose argument is a class local to a function: the partial
/// (`D`) is not local (no partial specialisation can be), so the key has
/// a unit, keyed under `D`; WP-153 §6.4's local `D` is not reachable for
/// `PartialMatch`.
#[test]
fn local_argument_has_unit() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int f() { struct L { using X = int; }; return PS<L>::v; }\n";
    let (pre, table) = digest_cpp(&source(body, "n", "X"), &RuleTable::empty(), &[]);
    assert_eq!(table.partial_keys, 1, "{table:?}");
    assert_eq!(counter(&pre, "digest.substitution.local"), 0, "the partial is not local");
    assert_eq!(unit_names(&pre).len(), 1, "{:?}", unit_names(&pre));
}

/// One-sided completed matches alone are no finding (WP-153 §3.9).
/// WP-4670 PR4 records the failed deduction that reached the ambiguity.
/// Kiln WP-4742 places its entries in the pattern (Kiln §18.14.12), so the
/// one-sided attempt is a determinate `derived_changed` finding
/// (`spec/digest.md` §2.5 "Comparing").
#[test]
fn one_sided_completed_matches_do_not_supersede_the_failed_deduction() {
    let head = "namespace a {\n\
        struct S {};\n\
        template <class T, class U> struct X {};\n\
        template <class T> struct X<T, S> { using t = int; };\n\
        template <class U> struct X<S, U> { using t = int; };\n\
        template <class T> auto probe(T) -> typename X<T, S>::t;\n\
        }\n\
        int probe(...);\n";
    for tail in [
        "",
        "template <> struct a::X<a::S, a::S> { using t = int; };\na::X<a::S, a::S>::t after = 0;\n",
    ] {
        let side = |call: &str| format!("{head}int u() {{ return {call}(a::S{{}}); }}\n{tail}");
        let empty = RuleTable::empty();
        let (mut pre, pre_table) = digest_cpp(&side("probe"), &empty, &[]);
        let (post, post_table) = digest_cpp(&side("::probe"), &empty, &[]);
        assert_eq!(pre_table.deductions, [SubstOutcome::Failed], "{pre_table:?}");
        assert!(post_table.deductions.is_empty(), "{post_table:?}");
        assert_eq!(pre_table.unaccounted, [Some(0), Some(0)], "{pre_table:?}");
        assert!(post_table.unaccounted.is_empty(), "{post_table:?}");
        assert_keys(&pre, &pre_table);
        assert_keys(&post, &post_table);
        let mut units = unit_names(&pre);
        units.sort_unstable();
        let attempt = "bindings in deduction of template <class> typename X<type-parameter-0-0, S>::t a::probe(type-parameter-0-0)<a::S>";
        assert_eq!(
            units,
            [
                "bindings in the match of a::X<a::S, type-parameter-0-0> for <a::S, a::S>",
                "bindings in the match of a::X<type-parameter-0-0, a::S> for <a::S, a::S>",
            ]
        );
        assert!(unit_names(&post).is_empty(), "{:?}", unit_names(&post));
        assert!(pre.causes.is_empty(), "{:?}", causes(&pre));
        assert!(post.causes.is_empty(), "{:?}", post.causes);
        let pair = compare(&pre, &post);
        assert_eq!(pair.kind, VerdictKind::Mismatch, "{tail}: {:?}", pair.findings);
        assert_eq!(pair.findings, [(FindingKind::DerivedChanged, attempt.to_owned())]);

        // Compare the exact same groups with just the independently pinned
        // attempt removed. The two one-sided PartialMatch units remain.
        let key = pre.names.iter().find(|(_, n)| n == attempt).expect("named attempt").0;
        let group = pre
            .digests
            .groups
            .iter_mut()
            .find(|g| {
                g.class == GroupClass::Derived && g.units.iter().flatten().any(|u| u.key == key)
            })
            .expect("derived group with the attempt");
        let units = group.units.as_mut().expect("detailed derived group");
        assert!(
            units
                .iter()
                .any(|u| u.key == key && u.is_substitution_attempt() && !u.is_indeterminate())
        );
        assert_eq!(group.indeterminate, 0);
        units.retain(|u| u.key != key);
        assert_eq!(units.len() as u64 + 1, group.count);
        group.count -= 1;
        group.digest = group_digest(units);
        pre.digests.tu = tu_digest(&pre.digests.groups);
        let partials_only = compare(&pre, &post);
        assert_eq!(
            partials_only.kind,
            VerdictKind::Verified,
            "{tail}: {:?}",
            partials_only.findings
        );
        assert!(partials_only.findings.is_empty(), "{:?}", partials_only.findings);
    }
}

// ---- WP-267 fix round 1, WA-1: a name bound during the match lives only
// in non-alias type sugar while the canonical type stays the same. The
// root's names (`spec/digest.md` §2.5) read it: here `E<typename T::X>`
// is the qualifier of a member typedef whose canonical type is `void` (or
// `int`) on both sides, and only the qualifier's argument binds `T::X`.

/// The reviewer's repro: the member typedef `E<…>::type` is the slot.
#[test]
fn wa1_member_typedef() {
    case(
        "wa1_member_typedef",
        "template <class> struct E { using type = void; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        2,
        &[Rows],
    );
}

/// libc++'s `__common_type_impl` shape (`common_type.h:62`): the member
/// typedef inside an alias's written arguments.
#[test]
fn wa1_alias_argument() {
    case(
        "wa1_alias_argument",
        "template <class> struct E { using type = int; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, void_t<typename E<typename T::X>::type>> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        2,
        &[Rows],
    );
}

/// The member typedef inside an expression root (`sizeof`).
#[test]
fn wa1_expression_root() {
    case(
        "wa1_expression_root",
        "template <class> struct E { using type = int; };\n\
         template <class T, int = 0> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, sizeof(typename E<typename T::X>::type) * 0> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        2,
        &[Rows],
    );
}

/// Under a variadic primary.
#[test]
fn wa1_variadic_primary() {
    case(
        "wa1_variadic_primary",
        "template <class> struct E { using type = void; };\n\
         template <class... T> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
         int u = PP<NS::S, void>::v;\n",
        1,
        2,
        &[Rows],
    );
}

// ---- The implementer's variants of WA-1's class ----

/// A chain of member typedefs: `E<E2<T::X>::type>::type`.
#[test]
fn wa1_variant_typedef_chain() {
    case(
        "wa1_variant_typedef_chain",
        "template <class> struct E { using type = void; };\n\
         template <class U> struct E2 { using type = U; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, typename E<typename E2<typename T::X>::type>::type> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        3,
        &[Rows],
    );
}

/// The typedef is a base class's: `E<T::X>::type` names `B0::type` on
/// both sides, and only the qualifier's argument differs.
#[test]
fn wa1_variant_typedef_of_base() {
    case(
        "wa1_variant_typedef_of_base",
        "struct B0 { using type = void; };\n\
         template <class> struct E : B0 {};\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        2,
        &[Rows],
    );
}

/// The typedef-name through a using-declaration (`Using` sugar): its
/// shadow is `B0::type` on both sides.
#[test]
fn wa1_variant_using_declaration() {
    case(
        "wa1_variant_using_declaration",
        "struct B0 { using type = void; };\n\
         template <class> struct E : B0 { using B0::type; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        2,
        &[Rows],
    );
}

/// `decltype` of a static member of the specialisation.
#[test]
fn wa1_variant_decltype_member() {
    case(
        "wa1_variant_decltype_member",
        "template <class> struct E { static constexpr int value = 0; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, decltype(void(E<typename T::X>::value))> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        2,
        &[Slots, Rows],
    );
}

/// An enumerator of the specialisation in an expression root.
#[test]
fn wa1_variant_enumerator() {
    case(
        "wa1_variant_enumerator",
        "template <class> struct E { enum K { value = 0 }; };\n\
         template <class T, int = 0> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, E<typename T::X>::value * 0> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        3,
        &[Slots, Rows],
    );
}

/// The member typedef inside an alias template `Id` that names its
/// argument: the alias's written arguments hold the typedef.
#[test]
fn wa1_variant_typedef_to_builtin_through_alias_template() {
    case(
        "wa1_variant_typedef_to_builtin_through_alias_template",
        "template <class> struct E { using type = void; };\n\
         template <class U> using Id = U;\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, Id<typename E<typename T::X>::type>> { static constexpr int v = 1; };\n\
         int u = PP<NS::S>::v;\n",
        1,
        2,
        &[Rows],
    );
}

/// The member typedef as a pointer's pointee and a function type's
/// parameter: the walk descends written types.
#[test]
fn wa1_variant_inside_compound_types() {
    case(
        "wa1_variant_inside_compound_types",
        "template <class> struct E { using type = int; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, void (*)(typename E<typename T::X>::type *)> { static constexpr int v = 1; };\n\
         int u = PP<NS::S, void (*)(int *)>::v;\n",
        1,
        2,
        &[Rows],
    );
}

/// The member typedef in a second slot, the first slot plain.
#[test]
fn wa1_variant_second_slot() {
    case(
        "wa1_variant_second_slot",
        "template <class> struct E { using type = void; };\n\
         template <class T, class U, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, int, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
         int u = PP<NS::S, int>::v;\n",
        1,
        2,
        &[Rows],
    );
}

/// The names are what the sugar binds, not how it is qualified: a
/// partial whose arguments relocate requalifies (`::m::vt<…>`,
/// `typename ::m::E<…>::type`) verifies against the unqualified pre
/// (`spec/digest.md` §2.5; p1 `render_wp221_libcxx_class_traits_has_xxx`
/// found a namespace qualifier written as a name). The member renamed in
/// the same image is still rejected.
#[test]
fn wa1_requalified_qualifier_is_the_same_match() {
    let image = |ns: &str, q: &str, member: &str| {
        format!(
            "namespace {ns} {{\n\
             template <class...> using vt = void;\n\
             template <class> struct E {{ using type = void; }};\n\
             struct B {{ struct X {{}}; }};\n\
             struct S : B {{ struct {member} {{}}; }};\n\
             template <class T, class = void, class = void> struct PP {{ static constexpr int v = 0; }};\n\
             template <class T> struct PP<T, {q}vt<typename T::X>, typename {q}E<typename T::X>::type> {{ static constexpr int v = 1; }};\n\
             }}\n\
             int u = {ns}::PP<{ns}::S>::v;\n"
        )
    };
    let empty = RuleTable::empty();
    let (pre, pre_table) = digest_cpp(&image("n", "", "X"), &empty, &[]);
    assert_eq!(unit_names(&pre).len(), 1, "{:?}", unit_names(&pre));
    let (post, post_table) = digest_cpp(&image("m", "::m::", "X"), &relocate_rule(), &[]);
    let control = compare(&pre, &post);
    assert_eq!(control.kind, VerdictKind::Verified, "requalified: {:?}", control.findings);
    let (post, same_table) = digest_cpp(&image("n", "::n::", "X"), &empty, &[]);
    let same = compare(&pre, &post);
    assert_eq!(same.kind, VerdictKind::Verified, "qualified in place: {:?}", same.findings);
    assert_eq!(differing(&pre_table, &same_table), BTreeSet::new(), "qualified in place");
    let (post, wrong_table) = digest_cpp(&image("n", "::n::", "h"), &rename_rule(), &[]);
    assert_sections("wa1_requalified", &pre_table, &wrong_table, &post_table, &[Slots, Rows]);
    let wrong = compare(&pre, &post);
    assert!(
        wrong
            .findings
            .iter()
            .any(|(k, n)| *k == FindingKind::DerivedChanged && n.starts_with(UNIT_NAME)),
        "renamed member, qualified: {:?}",
        wrong.findings
    );
}

// ---- WP-267 fix round 1, MF-1: every fail-closed path of §2.5 fires.
// The V3 case's written-reference table is changed through Kiln's public
// hooks before the digest (the reviewer's `zz_q2_sentinels_fire`).

const V3_FAIL_CLOSED_BODY: &str = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
    template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
    int u = PS<NS::S>::v;\n";

/// Digests the V3 case after `edit` changes its table: the causes of the
/// substitution units and sentinels.
fn fail_closed(
    edit: &dyn Fn(&mut Ast, &[slip_kiln::kiln::source::FileId]),
) -> Vec<(String, Cause)> {
    fail_closed_case(V3_FAIL_CLOSED_BODY, edit)
}

fn fail_closed_case(
    body: &str,
    edit: &dyn Fn(&mut Ast, &[slip_kiln::kiln::source::FileId]),
) -> Vec<(String, Cause)> {
    substitution_causes(&digest_after_edit(body, edit))
}

fn digest_after_edit(
    body: &str,
    edit: &dyn Fn(&mut Ast, &[slip_kiln::kiln::source::FileId]),
) -> Output {
    let text = source(body, "n", "X");
    let files = [("main.cpp", text.as_str())];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let rules = RuleTable::empty();
    let mut out = None;
    parse_with_tables(&snippet, &Extra::default(), |p| {
        let bytes = slip_kiln::kiln::snap::to_bytes(p.ast);
        let mut ast: Ast = slip_kiln::kiln::snap::from_bytes(&bytes).expect("decode ast");
        ast.written_refs = p.ast.written_refs.clone();
        let files: Vec<_> = p.sm.file_ids().collect();
        edit(&mut ast, &files);
        let ro_fn = |_f: slip_kiln::kiln::source::FileId| false;
        let path = |f: slip_kiln::kiln::source::FileId| p.sm.file_name(f).as_bytes().to_vec();
        let input =
            Input { ast: &ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules: &rules,
            read_only: ReadOnly::new(&ro_fn),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        out = Some(digest(&input, &opts));
    })
    .expect("snippet parses");
    out.expect("digested")
}

/// Whether `c` holds cause `word`.
fn has(c: &[(String, Cause)], word: &'static str) -> bool {
    c.iter().any(|(_, k)| *k == Cause::Unaccounted(word))
}

/// The first committed key of `a`.
fn first_key(a: &Ast) -> slip_kiln::kiln::ast::written_refs::SubstKey {
    a.written_refs.subst_keys().next().map(|(_, k)| *k).expect("a key")
}

#[test]
fn fail_closed_none_unedited() {
    let c = fail_closed(&|_, _| {});
    assert!(c.is_empty(), "{c:?}");
}

#[test]
fn fail_closed_prefix_keys() {
    let c = fail_closed(&|a, _| {
        a.written_refs.note_unrecorded_keys(Unrecorded::PrefixKeys { files: 1 });
    });
    assert!(has(&c, "substitution/prefix-keys"), "{c:?}");
}

#[test]
fn fail_closed_module_keys() {
    let c = fail_closed(&|a, files| {
        a.written_refs.note_unrecorded_keys(Unrecorded::ModuleKeys {
            module: "M".to_owned(),
            files: files[..1].into(),
        });
    });
    assert!(has(&c, "substitution/module-keys"), "{c:?}");
}

#[test]
fn fail_closed_module_keys_left_out() {
    let c = fail_closed(&|a, _| {
        a.written_refs.note_unrecorded_keys(Unrecorded::ModuleKeysLeftOut {
            module: "M".to_owned(),
            keys: 1,
            rows: 0,
        });
    });
    assert!(has(&c, "substitution/module-keys-left-out"), "{c:?}");
}

/// A gap that is not the keys' own (`Prefix`): the keys are not whole.
#[test]
fn fail_closed_incomplete() {
    let c = fail_closed(&|a, _| a.written_refs.note_unrecorded(Unrecorded::Prefix { files: 1 }));
    assert!(has(&c, "substitution/incomplete"), "{c:?}");
}

/// Reading Satisfaction still requires Kiln to supply an account: an
/// absent one is `substitution/no-account` (WP-341), not a count.
#[test]
fn satisfaction_without_account_refuses_its_own_unit() {
    let c = fail_closed(&|a, _| {
        let k = first_key(a);
        a.written_refs
            .commit_subst(
                SubstKind::Satisfaction,
                SubstOutcome::Substituted,
                k.template,
                k.args,
                0,
                &[],
                &[],
            )
            .expect("committed");
    });
    assert_eq!(
        c,
        [(
            "bindings in the satisfaction of PS<type-parameter-0-0, void><n::S, void>".to_owned(),
            Cause::Unaccounted("substitution/no-account"),
        )]
    );
}

/// Commits a `PartialMatch` key under another `D` (a class template, so
/// another identity than the case's own key) without its deduced list,
/// with slots `root`; with the case's deduced list when `deduced`.
fn commit_under_primary(a: &mut Ast, root: &[RootSlot], deduced: bool) {
    commit_rows_under_primary(a, root, &[], deduced);
}

fn commit_rows_under_primary(a: &mut Ast, root: &[RootSlot], rows: &[SubstRef], deduced: bool) {
    commit_primary_with_account(
        a,
        root,
        rows,
        deduced,
        SubstAccountCommit { unaccounted: 0, ..SubstAccountCommit::default() },
    );
}

fn commit_primary_with_account(
    a: &mut Ast,
    root: &[RootSlot],
    rows: &[SubstRef],
    deduced: bool,
    account: SubstAccountCommit<'_>,
) {
    let k = first_key(a);
    let other = a
        .decls
        .ids()
        .find(|&d| {
            d != k.template
                && a.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::ClassTemplate
        })
        .expect("the primary");
    a.written_refs
        .commit_subst_with_account(
            SubstKind::PartialMatch,
            SubstOutcome::Substituted,
            other,
            k.args,
            if deduced { k.extra } else { 0 },
            rows,
            root,
            account,
        )
        .expect("committed");
}

#[test]
fn fail_closed_unaccounted() {
    for (account, refuses) in [(0, false), (1, true), (SUBST_NO_ACCOUNT, true)] {
        let out = digest_after_edit(V3_FAIL_CLOSED_BODY, &|a, _| {
            let (id, _) = a.written_refs.subst_keys().next().expect("a key");
            let rows = a.written_refs.subst_rows(id).to_vec();
            let root = a.written_refs.subst_root(id).to_vec();
            commit_primary_with_account(
                a,
                &root,
                &rows,
                true,
                SubstAccountCommit { unaccounted: account, ..SubstAccountCommit::default() },
            );
        });
        let causes = substitution_causes(&out);
        assert_eq!(causes.len(), usize::from(refuses), "{account}: {causes:?}");
        // A positive account and an absent one are two causes (WP-341).
        let positive = refuses && account != SUBST_NO_ACCOUNT;
        assert_eq!(has(&causes, "substitution/unaccounted"), positive, "{account}: {causes:?}");
        assert_eq!(
            has(&causes, "substitution/no-account"),
            account == SUBST_NO_ACCOUNT,
            "{account}: {causes:?}"
        );
        assert_eq!(counter(&out, "digest.substitution.unaccounted"), u64::from(refuses));
        assert_eq!(
            counter(&out, "digest.substitution.unaccounted.none"),
            u64::from(account == SUBST_NO_ACCOUNT),
            "account {account}"
        );
    }
}

/// Kiln WP-4497. Replay a recorded `PartialMatch` → Alias → `DefaultArg` chain
/// whose two local accounts were zero. The leaf's missing account still
/// refuses the match, with `substitution/no-account` on each unit that
/// reaches it (WP-341). An unaccounted lookup on that leaf refuses it with
/// `substitution/unaccounted` on each: the real shape that pinned this,
/// `In::k` through `using typename T::In;`, is decided since Kiln WP-4825
/// (WP-360). A numeric zero on that same leaf passes the account check. The
/// edited table reproduces the older account states.
#[test]
fn fail_closed_missing_account_reached_through_alias() {
    use slip_kiln::kiln::ast::RawId;
    use slip_kiln::kiln::ast::decl::DeclKind;

    for (leaf_account, cause) in [
        (SUBST_NO_ACCOUNT, Some("substitution/no-account")),
        (1, Some("substitution/unaccounted")),
        (0, None),
    ] {
        let out = digest_after_edit(V3_FAIL_CLOSED_BODY, &|a, _| {
            let (id, key) = a.written_refs.subst_keys().next().expect("the real partial match");
            let key = *key;
            let rows = a.written_refs.subst_rows(id).to_vec();
            let root = a.written_refs.subst_root(id).to_vec();
            let alias = a
                .decls
                .ids()
                .find(|&d| a.decls.get(d).kind() == DeclKind::TypeAliasTemplate)
                .expect("the void_t template");
            let parameter = a
                .decls
                .ids()
                .find(|&d| a.decls.get(d).kind() == DeclKind::TemplateTypeParm)
                .expect("a type parameter");
            let ty = a.decls.get(parameter).ty().expect("parameter type");
            let alias_root = [RootSlot::ty(ty)];
            let arg = a.types.args(key.args)[0];
            let default_root = [RootSlot::args(a.types.arg_list(&[arg]))];
            let default = SubstDelegation {
                kind: SubstKind::DefaultArg,
                template: key.template,
                args: key.args,
                extra: parameter.raw(),
            };
            a.written_refs
                .commit_subst_with_account(
                    default.kind,
                    SubstOutcome::Substituted,
                    default.template,
                    default.args,
                    default.extra,
                    &[],
                    &default_root,
                    SubstAccountCommit {
                        unaccounted: leaf_account,
                        ..SubstAccountCommit::default()
                    },
                )
                .expect("committed DefaultArg");
            let alias = SubstDelegation {
                kind: SubstKind::Alias,
                template: alias,
                args: key.args,
                extra: 0,
            };
            a.written_refs
                .commit_subst_with_account(
                    alias.kind,
                    SubstOutcome::Substituted,
                    alias.template,
                    alias.args,
                    alias.extra,
                    &[],
                    &alias_root,
                    SubstAccountCommit {
                        unaccounted: 0,
                        delegations: &[default],
                        ..SubstAccountCommit::default()
                    },
                )
                .expect("committed Alias");
            commit_primary_with_account(
                a,
                &root,
                &rows,
                true,
                SubstAccountCommit {
                    unaccounted: 0,
                    delegations: &[alias],
                    ..SubstAccountCommit::default()
                },
            );
        });
        let causes = substitution_causes(&out);
        let expected_count = if cause.is_some() { 3 } else { 0 };
        assert_eq!(causes.len(), expected_count, "{leaf_account}: {causes:?}");
        for name in [
            "bindings in alias void_t<n::S, void>",
            "bindings in default argument 1 of PS<type-parameter-0-0, void> for <n::S, void>",
            "bindings in the match of Base::Z for <n::S, void>",
        ] {
            let expected = cause.map(|cause| (name.to_owned(), Cause::Unaccounted(cause)));
            assert_eq!(
                causes.iter().find(|(unit, _)| unit == name).cloned(),
                expected,
                "{name}: {causes:?}"
            );
        }
        assert_eq!(counter(&out, "digest.substitution.unaccounted"), expected_count as u64);
    }
}

#[test]
fn fail_closed_row_miss() {
    let causes = fail_closed(&|a, _| {
        let (id, key) = a.written_refs.subst_keys().next().expect("a key");
        let row = a.written_refs.subst_rows(id)[0];
        let miss = SpecMiss {
            spec: key.template,
            at: a.written_refs.get(row.entry).range.lo,
            frame: SpecMissFrame::Instantiation,
        };
        let root = a.written_refs.subst_root(id).to_vec();
        commit_under_primary(a, &root, true);
        a.written_refs.note_spec_miss(miss);
    });
    assert_eq!(causes.len(), 1, "{causes:?}");
    assert!(has(&causes, "substitution/row-miss"), "{causes:?}");
}

#[test]
fn fail_closed_row_unresolved() {
    let causes = fail_closed(&|a, _| {
        let (id, _) = a.written_refs.subst_keys().next().expect("a key");
        let mut row = a.written_refs.subst_rows(id)[0];
        let root = a.written_refs.subst_root(id).to_vec();
        row.entity = None;
        row.found = None;
        row.flags = 0;
        commit_rows_under_primary(a, &root, &[row], true);
    });
    assert_eq!(causes.len(), 1, "{causes:?}");
    assert!(has(&causes, "substitution/row-unresolved"), "{causes:?}");
}

/// Every cause of each substitution unit, in the unit's order (WP-341).
fn every_substitution_cause(o: &Output) -> Vec<(String, Vec<Cause>)> {
    let names: BTreeMap<Digest, &str> = o.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    o.all_causes
        .iter()
        .map(|(k, c)| ((*names.get(k).unwrap_or(&"?")).to_owned(), c.clone()))
        .filter(|(n, _)| is_substitution_unit(n) || n.starts_with("<substitution"))
        .collect()
}

/// The V3 key's row, unresolved (`substitution/row-unresolved`), in a key
/// committed under another template with `account`, and a `SpecMiss`
/// naming that template (`substitution/row-miss`): one unit with both.
fn row_miss_and_unresolved(a: &mut Ast, account: u16) {
    let (id, template) =
        a.written_refs.subst_keys().next().map(|(id, k)| (id, k.template)).expect("a key");
    let mut row = a.written_refs.subst_rows(id)[0];
    let at = a.written_refs.get(row.entry).range.lo;
    let root = a.written_refs.subst_root(id).to_vec();
    row.entity = None;
    row.found = None;
    row.flags = 0;
    commit_primary_with_account(
        a,
        &root,
        &[row],
        true,
        SubstAccountCommit { unaccounted: account, ..SubstAccountCommit::default() },
    );
    let spec = a
        .written_refs
        .subst_keys()
        .map(|(_, k)| k.template)
        .find(|&t| t != template)
        .expect("the committed key");
    a.written_refs.note_spec_miss(SpecMiss { spec, at, frame: SpecMissFrame::Instantiation });
}

/// WP-341 masking: a waivable first cause (`row-miss`, design
/// verified-by-outcome W1) used to hide a row Slip could not read. The
/// unit keeps both, the waivable one first; the first-cause report is
/// unchanged.
#[test]
fn row_miss_keeps_the_unresolved_row_behind_it() {
    let out = digest_after_edit(V3_FAIL_CLOSED_BODY, &|a, _| row_miss_and_unresolved(a, 0));
    let first = substitution_causes(&out);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].1, Cause::Unaccounted("substitution/row-miss"), "{first:?}");
    let every = every_substitution_cause(&out);
    assert_eq!(every.len(), 1, "{every:?}");
    assert_eq!(
        every[0].1,
        [
            Cause::Unaccounted("substitution/row-miss"),
            Cause::Unaccounted("substitution/row-unresolved"),
        ],
        "{every:?}"
    );
    let shard = slip_digest::map::counters(&out);
    let count = |name: &str| shard.iter().find(|c| c.name == name).map_or(0, |c| c.value);
    assert_eq!(count("digest.cause.unaccounted.substitution.row_unresolved"), 0);
    assert_eq!(count("digest.causes.unaccounted.substitution.row_unresolved"), 1);
    assert_eq!(count("digest.causes.unaccounted.substitution.row_miss"), 1);
}

/// WP-341 masking: behind a waivable first cause, an account of `None`
/// (`substitution/no-account`, never waivable) and a positive account
/// (`substitution/unaccounted`, waivable) are each kept after the row
/// causes.
#[test]
fn row_miss_keeps_the_account_behind_it() {
    for (account, last) in [
        (SUBST_NO_ACCOUNT, Some("substitution/no-account")),
        (1, Some("substitution/unaccounted")),
        (0, None),
    ] {
        let out =
            digest_after_edit(V3_FAIL_CLOSED_BODY, &|a, _| row_miss_and_unresolved(a, account));
        let every = every_substitution_cause(&out);
        let mut want = vec![
            Cause::Unaccounted("substitution/row-miss"),
            Cause::Unaccounted("substitution/row-unresolved"),
        ];
        want.extend(last.map(Cause::Unaccounted));
        assert_eq!(every.len(), 1, "{account}: {every:?}");
        assert_eq!(every[0].1, want, "{account}: {every:?}");
    }
}

/// A committed row whose entity is a namespace (design 267r2 step 10): no
/// dependent lookup names one, so the row is not skipped but refused
/// (`what` 5, `substitution/row-namespace`). The neighbour, the same row
/// with its own entity committed the same way, passes.
#[test]
fn fail_closed_row_namespace() {
    for namespace in [true, false] {
        let causes = fail_closed(&|a, _| {
            let (id, _) = a.written_refs.subst_keys().next().expect("a key");
            let mut row = a.written_refs.subst_rows(id)[0];
            let root = a.written_refs.subst_root(id).to_vec();
            if namespace {
                row.entity = a.decls.ids().find(|&d| {
                    a.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::Namespace
                });
                assert!(row.entity.is_some(), "a namespace");
            }
            commit_rows_under_primary(a, &root, &[row], true);
        });
        assert_eq!(causes.len(), usize::from(namespace), "{namespace}: {causes:?}");
        assert_eq!(has(&causes, "substitution/row-namespace"), namespace, "{causes:?}");
    }
}

#[test]
fn rows_expanded() {
    let body = "template<class T, class = void> struct PS { static constexpr int v = 0; };
        template<class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 1; };
        int u = PS<NS::S>::v;";
    let output = digest_after_edit(body, &|a, _| {
        let (id, _) = a.written_refs.subst_keys().next().expect("a key");
        let mut row = a.written_refs.subst_rows(id)[0];
        let root = a.written_refs.subst_root(id).to_vec();
        assert_ne!(row.flags & SUBST_EXPANDED, SUBST_EXPANDED);
        assert_eq!(row.flags & SPEC_BUILTIN, 0);
        row.flags |= SUBST_EXPANDED;
        commit_rows_under_primary(a, &root, &[row], true);
    });
    assert_eq!(counter(&output, "digest.substitution.rows"), 2);
    assert_eq!(counter(&output, "digest.substitution.rows.expanded"), 1);
}

#[test]
fn fail_closed_root_argument() {
    let c = fail_closed(&|a, _| {
        commit_under_primary(a, &[RootSlot::NOT_REACHED, RootSlot::FAILED], false);
    });
    assert!(has(&c, "substitution/root-argument"), "{c:?}");
}

/// An Alias key must have one root slot even when none of its rows bind a name.
#[test]
fn alias_without_root_refuses_its_own_unit() {
    use slip_kiln::kiln::ast::decl::DeclKind;
    let c = fail_closed(&|a, _| {
        let key = first_key(a);
        let alias = a
            .decls
            .ids()
            .find(|&d| a.decls.get(d).kind() == DeclKind::TypeAliasTemplate)
            .expect("the void_t template");
        a.written_refs
            .commit_subst_with_account(
                SubstKind::Alias,
                SubstOutcome::Substituted,
                alias,
                key.args,
                0,
                &[],
                &[],
                SubstAccountCommit { unaccounted: 0, ..SubstAccountCommit::default() },
            )
            .expect("committed");
    });
    let [(name, reason)] = c.as_slice() else { panic!("expected one cause: {c:?}") };
    assert_eq!(name, "bindings in alias void_t<n::S, void>");
    assert_eq!(*reason, Cause::Unaccounted("substitution/root-tag"));
}

#[test]
fn fail_closed_pack_root() {
    let body = "template<class... T> struct PV { static constexpr int v = 0; };
        template<class T> struct PV<T, void_t<typename T::X>> { static constexpr int v = 1; };
        int u = PV<NS::S, void>::v;";
    let causes = fail_closed_case(body, &|ast, _| {
        let key = first_key(ast);
        commit_under_primary(ast, &[RootSlot::args(key.args)], true);
    });
    assert!(has(&causes, "substitution/pack-root"), "{causes:?}");
}

#[test]
fn fail_closed_local() {
    let body = "template<class T, class = void> struct PS { static constexpr int v = 0; };
        template<class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 1; };
        int u = PS<NS::S>::v;
        int f() { auto l = [] { return 1; }; return l(); }";
    let causes = fail_closed_case(body, &|ast, _| {
        let key = first_key(ast);
        let local = ast
            .decls
            .ids()
            .find(|&d| ast.decls.record(d).is_some_and(|r| r.lambda.is_some()))
            .expect("a closure type");
        ast.written_refs
            .commit_subst(
                SubstKind::PartialMatch,
                SubstOutcome::Substituted,
                local,
                key.args,
                key.extra,
                &[],
                &[],
            )
            .expect("a key for the local control");
    });
    assert!(has(&causes, "substitution/local"), "{causes:?}");
}

#[test]
fn sugar_depth_is_walk_depth() {
    let ty =
        (0..200).fold("typename T::X".to_owned(), |inner, _| format!("typename E<{inner}>::type"));
    let body = format!(
        "template<class> struct E {{ using type = void; }};
        template<class T, class = void> struct PS {{ static constexpr int v = 0; }};
        template<class T> struct PS<T, {ty}> {{ static constexpr int v = 1; }};
        int u = PS<NS::S>::v;"
    );
    let causes = fail_closed_case(&body, &|_, _| {});
    assert!(has(&causes, "walk/depth"), "{causes:?}");
}

/// A partial whose own key is out of reach (more than the walk's depth
/// of 200 enclosing namespaces): its unit is still written, parented at
/// the root, and fails closed for its key's cause (WP-153 §3.3); it is
/// not read as no unit.
#[test]
fn no_key_partial_has_unit() {
    let depth = 210;
    let open: Vec<String> = (0..depth).map(|i| format!("d{i}")).collect();
    let body = format!(
        "namespace {} {{\n\
         template <class T, class = void> struct PS {{ static constexpr int v = 0; }};\n\
         template <class T> struct PS<T, ::void_t<typename T::X>> {{ static constexpr int v = 0; }};\n\
         int u = PS<::NS::S>::v;\n\
         }}\n",
        open.join("::")
    );
    let (pre, table) = digest_cpp(&source(&body, "n", "X"), &RuleTable::empty(), &[]);
    assert_eq!(table.partial_keys, 1, "{table:?}");
    assert_eq!(unit_names(&pre).len(), 1, "{:?}", unit_names(&pre));
    let c: Vec<_> = causes(&pre).into_iter().filter(|(n, _)| n.starts_with(UNIT_NAME)).collect();
    assert_eq!(c.len(), 1, "the unit fails closed: {c:?}");
}
#[path = "subst_partial_match/zz_review_386r2_chains.rs"]
mod zz_review_386r2_chains;
#[path = "subst_partial_match/zz_review_386r2_roles.rs"]
mod zz_review_386r2_roles;
