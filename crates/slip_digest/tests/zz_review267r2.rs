//! WP-267 fix round 2 re-check probes (review-267r2). Not for merge.
//!
//! Each `zz_review267r2/<name>.cpp` compiles with clang 19 in three images:
//! the pre (no define), the wrong image (`-DB`: `n::S::X` renamed `h`,
//! `n::S::k` renamed `h7`, rules `h -> X`, `h7 -> k`) and the relocation
//! control (`-Dn=m`, rule `m -> n`). `-DPROOF` passes on the pre and fires
//! on the wrong image (`.build/review-267/r2/cxx/gen.py`).

#![allow(clippy::too_many_lines, reason = "probes")]

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::written_refs::SubstKind;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_verify::compare::{Exemptions, compare_groups, verdict};

const UNIT_NAME: &str = "bindings in the match of";

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn ns_key(ns: &str) -> Digest {
    Key { kind: KeyKind::Namespace, parent: Parent::Root, name: ident(ns), disc: None }.id()
}

fn rename_rules() -> RuleTable {
    let cls =
        Key { kind: KeyKind::Class, parent: Parent::Unit(ns_key("n")), name: ident("S"), disc: None }
            .id();
    RuleTable::new(
        [(KeyKind::Class, "h", "X"), (KeyKind::Variable, "h7", "k")]
            .into_iter()
            .map(|(kind, after, before)| Rule {
                parent: Parent::Unit(cls),
                kind,
                name: ident(after),
                disc: None,
                to_parent: Parent::Unit(cls),
                to_name: ident(before),
            })
            .collect(),
    )
    .expect("rules")
}

fn relocate_rules() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("m"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("n"),
    }])
    .expect("rules")
}

fn swap_rules() -> RuleTable {
    let moved = |from: &str, to: &str, cls: &str| Rule {
        parent: Parent::Unit(ns_key(to)),
        kind: KeyKind::Class,
        name: ident(cls),
        disc: None,
        to_parent: Parent::Unit(ns_key(from)),
        to_name: ident(cls),
    };
    RuleTable::new(vec![moved("n1", "n2", "A"), moved("n2", "n1", "B")]).expect("rules")
}

#[derive(Debug, Default)]
struct Table {
    partial_keys: usize,
    keyed_rows: usize,
    unaccounted: Vec<Option<u16>>,
    other_keys: usize,
    misses: usize,
}

fn run(src: &str, defines: &[&str], rules: &RuleTable) -> (Output, Table) {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = Extra { defines, ..Extra::default() };
    let mut out = None;
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors: {}\n{src}", p.diagnostics);
        let refs = &p.ast.written_refs;
        let mut t = Table { misses: refs.spec_misses().len(), ..Table::default() };
        for (id, k) in refs.subst_keys() {
            if k.kind == SubstKind::PartialMatch {
                t.partial_keys += 1;
                t.keyed_rows += refs.subst_rows(id).len();
                t.unaccounted.push(k.unaccounted());
            } else {
                t.other_keys += 1;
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
            owned_lists: false,
        };
        out = Some((digest(&input, &opts), t));
    })
    .expect("snippet parses");
    out.expect("digest")
}

fn counter(o: &Output, name: &str) -> u64 {
    o.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
}

fn causes(o: &Output) -> Vec<(String, Cause)> {
    let names: BTreeMap<Digest, &str> = o.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    o.causes.iter().map(|(k, c)| ((*names.get(k).unwrap_or(&"?")).to_owned(), *c)).collect()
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

fn summary(tag: &str, o: &Output, t: &Table) -> String {
    let c: Vec<_> = causes(o)
        .into_iter()
        .filter(|(n, _)| n.starts_with(UNIT_NAME) || n.starts_with("<substitution"))
        .collect();
    format!(
        "{tag}: keys={} rows={} unacc={:?} other={} misses={} | rows={} miss={} head={} folded={} unexpl={} site3={} | subst causes {c:?}",
        t.partial_keys,
        t.keyed_rows,
        t.unaccounted,
        t.other_keys,
        t.misses,
        counter(o, "digest.substitution.rows"),
        counter(o, "digest.substitution.row_miss"),
        counter(o, "digest.substitution.head_operand"),
        counter(o, "digest.substitution.folded"),
        counter(o, "digest.substitution.names_unexplained"),
        counter(o, "digest.operands.site.3"),
    )
}

fn short(p: &Pair) -> String {
    let subst: Vec<_> = p.findings.iter().filter(|(_, n)| n.starts_with(UNIT_NAME)).collect();
    let other: Vec<_> = p.findings.iter().filter(|(_, n)| !n.starts_with(UNIT_NAME)).take(4).collect();
    format!("{:?} subst={subst:?} other(first 4 of {})={other:?}", p.kind, p.findings.len())
}

/// Prints the three images' facts; returns (wrong, control).
fn probe(name: &str, src: &str) -> (Pair, Pair) {
    let (pre, pt) = run(src, &[], &RuleTable::empty());
    let (wrong, wt) = run(src, &["B"], &rename_rules());
    let (ctl, ct) = run(src, &["n=m"], &relocate_rules());
    let w = compare(&pre, &wrong);
    let c = compare(&pre, &ctl);
    println!("PROBE {name}");
    println!("  {}", summary("pre    ", &pre, &pt));
    println!("  {}", summary("wrong  ", &wrong, &wt));
    println!("  {}", summary("control", &ctl, &ct));
    println!("  WRONG   {}", short(&w));
    println!("  CONTROL {}", short(&c));
    (w, c)
}

macro_rules! probe {
    ($test:ident) => {
        #[test]
        fn $test() {
            let (w, _) = probe(
                stringify!($test),
                include_str!(concat!("zz_review267r2/", stringify!($test), ".cpp")),
            );
            assert_ne!(w.kind, VerdictKind::Verified, "WRONG IMAGE VERIFIED");
        }
    };
}

probe!(alias_default);
probe!(alias_default_in_void_t);
probe!(alias_default_nested);
probe!(member_alias_of_class_template);
probe!(member_alias_dependent_outer);
probe!(dependent_base);
probe!(dependent_base_template_member);
probe!(pack_second);
probe!(pack_in_alias_expansion);
probe!(member_partial);
probe!(member_partial_outer_binding);
probe!(head_alias_value);
probe!(head_alias_type);
probe!(head_bound_operand);
probe!(macro_qualifier_fn);
probe!(macro_object_like);
probe!(macro_nested_template_id);
probe!(macro_whole_partial);
probe!(macro_head_nttp);
probe!(macro_member_partial);
probe!(bound_constant_in_args);
probe!(bound_array_of_member);

/// No binding of the match changes here: only the control matters (a
/// constant or deduced bound in a root must not refuse a relocation).
#[test]
fn bound_deduced_array() {
    let (_, c) =
        probe("bound_deduced_array", include_str!("zz_review267r2/bound_deduced_array.cpp"));
    assert_eq!(c.kind, VerdictKind::Verified, "control refused");
}

/// Guard width: `head-operand` for a literal `4` in a head NTTP type
/// (nothing bound in it). The control should verify; compare
/// `head_no_literal`, the same shape without the literal.
#[test]
fn head_literal_operand() {
    let (w, c) =
        probe("head_literal_operand", include_str!("zz_review267r2/head_literal_operand.cpp"));
    assert_ne!(w.kind, VerdictKind::Verified, "WRONG IMAGE VERIFIED");
    assert_eq!(c.kind, VerdictKind::Verified, "control refused (guard wider than its case)");
}

#[test]
fn head_no_literal() {
    let (w, c) = probe("head_no_literal", include_str!("zz_review267r2/head_no_literal.cpp"));
    assert_ne!(w.kind, VerdictKind::Verified, "WRONG IMAGE VERIFIED");
    assert_eq!(c.kind, VerdictKind::Verified, "control refused");
}

fn swap(name: &str, pre: &str, post: &str) -> Pair {
    let (a, at) = run(pre, &[], &RuleTable::empty());
    let (b, bt) = run(post, &[], &swap_rules());
    let p = compare(&a, &b);
    println!("PROBE {name}");
    println!("  {}", summary("pre ", &a, &at));
    println!("  {}", summary("post", &b, &bt));
    println!("  WRONG   {}", short(&p));
    p
}

#[test]
fn swap_alias() {
    let p = swap(
        "swap_alias",
        include_str!("zz_review267r2/swap_alias_pre.cpp"),
        include_str!("zz_review267r2/swap_alias_post.cpp"),
    );
    assert_ne!(p.kind, VerdictKind::Verified, "WRONG IMAGE VERIFIED");
}

#[test]
fn swap_direct() {
    let p = swap(
        "swap_direct",
        include_str!("zz_review267r2/swap_direct_pre.cpp"),
        include_str!("zz_review267r2/swap_direct_post.cpp"),
    );
    assert_ne!(p.kind, VerdictKind::Verified, "WRONG IMAGE VERIFIED");
}

/// Guard width (Q2g): a vector or `_BitInt` type as a deduced argument;
/// the relocation keeps every binding and must verify as on main.
fn control_only(name: &str, src: &str) -> Pair {
    let (_, c) = probe(name, src);
    c
}

#[test]
fn folded_deduced_vector() {
    let c = control_only("folded_deduced_vector", include_str!("zz_review267r2/folded_deduced_vector.cpp"));
    assert_eq!(c.kind, VerdictKind::Verified, "control refused");
}

#[test]
fn folded_deduced_bitint() {
    let c = control_only("folded_deduced_bitint", include_str!("zz_review267r2/folded_deduced_bitint.cpp"));
    assert_eq!(c.kind, VerdictKind::Verified, "control refused");
}

#[test]
fn folded_control_plain() {
    let c = control_only("folded_control_plain", include_str!("zz_review267r2/folded_control_plain.cpp"));
    assert_eq!(c.kind, VerdictKind::Verified, "control refused");
}

/// One class moved (`relocate n1::A => n2`), other users of the alias in
/// both namespaces unmoved: the alias's row set stays `{n1::f, n2::f}`.
fn move_rules() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Unit(ns_key("n2")),
        kind: KeyKind::Class,
        name: ident("A"),
        disc: None,
        to_parent: Parent::Unit(ns_key("n1")),
        to_name: ident("A"),
    }])
    .expect("rules")
}

fn moved(name: &str, pre: &str, post: &str) -> Pair {
    let (a, at) = run(pre, &[], &RuleTable::empty());
    let (b, bt) = run(post, &[], &move_rules());
    let p = compare(&a, &b);
    println!("PROBE {name}");
    println!("  {}", summary("pre ", &a, &at));
    println!("  {}", summary("post", &b, &bt));
    println!("  WRONG   {}", short(&p));
    p
}

#[test]
fn move_alias() {
    let p = moved(
        "move_alias",
        include_str!("zz_review267r2/move_alias_pre.cpp"),
        include_str!("zz_review267r2/move_alias_post.cpp"),
    );
    assert_ne!(p.kind, VerdictKind::Verified, "WRONG IMAGE VERIFIED");
}

/// The same alias with no partial specialisation: the limit is the
/// alias's own (main has it too).
#[test]
fn move_plain() {
    let p = moved(
        "move_plain",
        include_str!("zz_review267r2/move_plain_pre.cpp"),
        include_str!("zz_review267r2/move_plain_post.cpp"),
    );
    assert_ne!(p.kind, VerdictKind::Verified, "WRONG IMAGE VERIFIED");
}
