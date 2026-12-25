//! Design 231r's fixture model (`head231r_cases.rs`): image A as written,
//! image B with `-DB`, the rule `rename n::S::X => h`; digested and
//! compared as `slip verify` compares them.

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::written_refs::SubstKind;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::VerdictKind;
use slip_verify::compare::{Exemptions, compare_groups, verdict};

use crate::cases::{Case, HEAD};

/// The causes Slip names for design 231r.
pub const SPEC_MISS: Cause = Cause::Unsupported("kiln/spec-row-miss");

/// The name `<order>`'s operand unit carries.
pub const ORDER_OPERANDS: &str = "<order>::<operands>";

/// What Kiln recorded for image A: the `specs()` rows that resolve to a
/// declaration named `X`, and the `spec_misses()`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    pub x_rows: usize,
    pub misses: usize,
}

/// One digested pair.
#[derive(Debug)]
pub struct Pair {
    pub verdict: VerdictKind,
    pub substitution_finding: bool,
    /// A changed NTTP type substitution unit (Kiln WP-4720).
    pub nttp_type_changed: bool,
    pub pre_causes: Vec<(String, Cause)>,
    pub post_causes: Vec<(String, Cause)>,
    pub facts: Facts,
    /// The verdict's findings, by kind and unit name.
    pub findings: Vec<(slip_model::verdict::FindingKind, String)>,
}

impl Pair {
    /// Whether side A's unit `unit` carries `cause`.
    pub fn pre_has(&self, unit: &str, cause: Cause) -> bool {
        self.pre_causes.iter().any(|(n, c)| n == unit && *c == cause)
    }

    /// Whether side A carries `cause` on any unit.
    pub fn pre_any(&self, cause: Cause) -> bool {
        self.pre_causes.iter().any(|(_, c)| *c == cause)
    }

    /// Whether either side carries `cause` on any unit.
    pub fn any(&self, cause: Cause) -> bool {
        self.pre_any(cause) || self.post_causes.iter().any(|(_, c)| *c == cause)
    }

    /// Whether side A's `<order>` operand unit carries `cause`.
    pub fn order_has(&self, cause: Cause) -> bool {
        self.pre_has(ORDER_OPERANDS, cause)
    }

    /// Whether the verdict reports `unit` as a changed derived unit.
    pub fn changed(&self, unit: &str) -> bool {
        self.findings.iter().any(|(kind, name)| {
            *kind == slip_model::verdict::FindingKind::DerivedChanged && name == unit
        })
    }
}

/// The rule `rename n::S::X => h` (as a post-to-pre table: `h` was `X`).
pub fn rename_x() -> RuleTable {
    let ns = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"n".to_vec()),
        disc: None,
    }
    .id();
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns),
        name: Name::Identifier(b"S".to_vec()),
        disc: None,
    }
    .id();
    let rule = Rule {
        parent: Parent::Unit(cls),
        kind: KeyKind::Class,
        name: Name::Identifier(b"h".to_vec()),
        disc: None,
        to_parent: Parent::Unit(cls),
        to_name: Name::Identifier(b"X".to_vec()),
    };
    RuleTable::new(vec![rule]).expect("valid rule table")
}

fn facts(ast: &Ast) -> Facts {
    let refs = &ast.written_refs;
    let named_x = |d| {
        matches!(ast.names.view(ast.decls.get(d).name()),
            DeclNameView::Identifier(s) if ast.symbols().as_str(s) == "X")
    };
    let x_rows = refs.specs().filter(|(_, s)| s.entity.is_some_and(named_x)).count();
    Facts { x_rows, misses: refs.spec_misses().len() }
}

/// Parses `case`'s image (`b`: with `-DB`) and digests it under `rules`;
/// panics on a parse error.
pub fn digest_side(case: &Case<'_>, b: bool, rules: &RuleTable) -> (Output, Facts) {
    let mut out = None;
    read_side(case, b, rules, &mut |input, opts, ast| {
        out = Some((digest(input, opts), facts(ast)));
    });
    out.expect("digest produced")
}

/// Read the committed kinds, row counts and account for one fixture image.
pub fn keyed_accounts(case: &Case<'_>, b: bool) -> Vec<(SubstKind, usize, Option<u16>)> {
    let mut keys = Vec::new();
    read_side(case, b, &RuleTable::empty(), &mut |_, _, ast| {
        let refs = &ast.written_refs;
        keys.extend(
            refs.subst_keys().map(|(id, k)| (k.kind, refs.subst_rows(id).len(), k.unaccounted())),
        );
    });
    keys
}

fn read_side(
    case: &Case<'_>,
    b: bool,
    rules: &RuleTable,
    f: &mut dyn FnMut(&Input<'_>, &Options<'_>, &Ast),
) {
    let main = format!("#include \"head.h\"\n{}", case.body);
    let mut files: Vec<(&str, &str)> = vec![("head.h", HEAD), ("main.cpp", &main)];
    files.extend_from_slice(case.files);
    let defines: &[&str] = if b { &["B"] } else { &[] };
    run(&files, case.std, defines, case.read_only, rules, f);
}

/// Parses `files` (main file `main.cpp`) and calls `f` with the digest's
/// input and options; panics on a parse error.
pub fn run(
    files: &[(&str, &str)],
    std: &str,
    defines: &[&str],
    read_only: &[&str],
    rules: &RuleTable,
    f: &mut dyn FnMut(&Input<'_>, &Options<'_>, &Ast),
) {
    let snippet = Snippet { files, main: "main.cpp", include: &[""], std };
    let extra = Extra { defines, ..Extra::default() };
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{defines:?}: parse errors: {}", p.diagnostics);
        let ro = |id: slip_kiln::kiln::source::FileId| {
            let name = p.sm.file_name(id);
            read_only.iter().any(|r| name.ends_with(r))
        };
        let path = |id: slip_kiln::kiln::source::FileId| p.sm.file_name(id).as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules,
            read_only: ReadOnly::new(&ro),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
            symbols: false,
        };
        f(&input, &opts, p.ast);
    })
    .expect("snippet parses");
}

/// `<order>`'s operand unit of image A of `case` written twice: its
/// digest, and whether the second writing (`operands::order_again`, the
/// trace of `spec/verify.md` §6.1) hashed to the same digest.
pub fn order_traced(case: &Case<'_>) -> (Digest, bool) {
    let main = format!("#include \"head.h\"\n{}", case.body);
    let mut files: Vec<(&str, &str)> = vec![("head.h", HEAD), ("main.cpp", &main)];
    files.extend_from_slice(case.files);
    let mut out = None;
    run(&files, case.std, &[], case.read_only, &RuleTable::empty(), &mut |input, opts, _| {
        let o = digest(input, opts);
        let key = o
            .names
            .iter()
            .find(|(_, n)| n == ORDER_OPERANDS)
            .map(|(k, _)| *k)
            .expect("<order> has an operand unit");
        let unit = o
            .digests
            .groups
            .iter()
            .flat_map(|g| g.units.iter().flatten())
            .find(|u| u.key == key)
            .expect("the unit is written")
            .digest;
        let traced = slip_digest::trace::trace(input, opts, &[key]);
        let same = traced.traces.iter().any(|t| t.key == key && t.digest == unit);
        out = Some((unit, same && !traced.panicked));
    });
    out.expect("traced")
}

/// `o`'s causes, each with its unit's name.
pub fn causes(o: &Output) -> Vec<(String, Cause)> {
    let names: BTreeMap<Digest, &str> = o.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    o.causes
        .iter()
        .map(|(k, c)| (names.get(k).copied().unwrap_or("<unnamed>").to_owned(), *c))
        .collect()
}

/// Digests image A (no rules) and image B (`rename_x`) and compares them.
pub fn pair(case: &Case<'_>) -> Pair {
    let (pre, facts) = digest_side(case, false, &RuleTable::empty());
    let (post, _) = digest_side(case, true, &rename_x());
    compare(&pre, &post, facts)
}

/// Compares two digested images.
pub fn compare(pre: &Output, post: &Output, facts: Facts) -> Pair {
    let pg: Vec<&Group> = pre.digests.groups.iter().collect();
    let qg: Vec<&Group> = post.digests.groups.iter().collect();
    let cmp = compare_groups(&pg, &qg, &Exemptions::default()).expect("comparable digests");
    let zero = Digest([0; 32]);
    let v = verdict(cmp, zero, zero, 64);
    let substitution_finding = v.findings.iter().any(|finding| {
        use slip_model::verdict::FindingKind::{DerivedChanged, DerivedIndeterminate};
        matches!(finding.kind, DerivedChanged | DerivedIndeterminate)
            && finding.key.is_some_and(|key| {
                pre.names
                    .iter()
                    .chain(&post.names)
                    .any(|(id, name)| *id == key && name.starts_with("bindings in the match of"))
            })
    });
    let nttp_type_changed = v.findings.iter().any(|finding| {
        finding.kind == slip_model::verdict::FindingKind::DerivedChanged
            && finding.key.is_some_and(|key| {
                pre.names.iter().chain(&post.names).any(|(id, name)| {
                    *id == key && name.starts_with("bindings in a non-type parameter type of ")
                })
            })
    });
    let findings = v
        .findings
        .iter()
        .map(|finding| {
            let name = finding
                .key
                .and_then(|key| pre.names.iter().chain(&post.names).find(|(id, _)| *id == key));
            (finding.kind, name.map_or_else(String::new, |(_, n)| n.clone()))
        })
        .collect();
    Pair {
        verdict: v.kind,
        substitution_finding,
        nttp_type_changed,
        pre_causes: causes(pre),
        post_causes: causes(post),
        facts,
        findings,
    }
}
