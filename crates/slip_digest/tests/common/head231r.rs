//! Design 231r's fixture model (`head231r_cases.rs`): image A as written,
//! image B with `-DB`, the rule `rename n::S::X => h`; digested and
//! compared as `slip verify` compares them.

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::TypeId;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::types::{TypeKind, TypeView};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_verify::compare::{Exemptions, compare_groups, verdict};

use crate::cases::{Case, HEAD};

/// The causes Slip names for design 231r.
pub const SPEC_MISS: Cause = Cause::Unsupported("kiln/spec-row-miss");
pub const ALIAS_CTAD: Cause = Cause::Unsupported("kiln/alias-ctad-deducibility");

/// The name `<order>`'s operand unit carries.
pub const ORDER_OPERANDS: &str = "<order>::<operands>";

/// What Kiln recorded for image A: the `specs()` rows that resolve to a
/// declaration named `X`, the `spec_misses()`, and the two halves of G1's
/// predicate as Kiln's records show them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    pub x_rows: usize,
    pub misses: usize,
    pub alias_placeholder: bool,
    pub alias_guide: bool,
}

/// One digested pair.
#[derive(Debug)]
pub struct Pair {
    pub verdict: VerdictKind,
    pub findings: Vec<(FindingKind, String)>,
    pub pre_causes: Vec<(String, Cause)>,
    pub post_causes: Vec<(String, Cause)>,
    pub facts: Facts,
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

/// G1's two halves read from Kiln's records (as `operands::ledger`'s
/// `alias_ctad` reads them), for the handback's site variants.
pub fn alias_halves(ast: &Ast) -> (bool, bool) {
    let types = &ast.types;
    let is_alias = |d| ast.decls.get(d).kind() == DeclKind::TypeAliasTemplate;
    let placeholder = (1..=types.len()).filter_map(|i| u32::try_from(i).ok()).any(|i| {
        let t = TypeId::new(i);
        matches!(
            types.view_if(t, TypeKind::DeducedTemplateSpecialization),
            Some(TypeView::DeducedTemplateSpecialization { name, .. })
                if types.template_decl(name).is_some_and(is_alias)
        )
    });
    let guide = ast.decls.ids().any(|d| {
        let n = ast.decls.get(d);
        n.kind() == DeclKind::CXXDeductionGuide
            && matches!(ast.names.view(n.name()), DeclNameView::DeductionGuide(t) if is_alias(t))
    });
    (placeholder, guide)
}

fn facts(ast: &Ast) -> Facts {
    let refs = &ast.written_refs;
    let named_x = |d| {
        matches!(ast.names.view(ast.decls.get(d).name()),
            DeclNameView::Identifier(s) if ast.symbols().as_str(s) == "X")
    };
    let x_rows = refs.specs().filter(|(_, s)| s.entity.is_some_and(named_x)).count();
    let (alias_placeholder, alias_guide) = alias_halves(ast);
    Facts { x_rows, misses: refs.spec_misses().len(), alias_placeholder, alias_guide }
}

/// Parses `case`'s image (`b`: with `-DB`) and digests it under `rules`;
/// panics on a parse error.
pub fn digest_side(case: &Case<'_>, b: bool, rules: &RuleTable) -> (Output, Facts) {
    let main = format!("#include \"head.h\"\n{}", case.body);
    let mut files: Vec<(&str, &str)> = vec![("head.h", HEAD), ("main.cpp", &main)];
    files.extend_from_slice(case.files);
    let defines: &[&str] = if b { &["B"] } else { &[] };
    let mut out = None;
    run(&files, case.std, defines, case.read_only, rules, &mut |input, opts, ast| {
        out = Some((digest(input, opts), facts(ast)));
    });
    out.expect("digest produced")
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
            owned_lists: false,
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

fn causes(o: &Output) -> Vec<(String, Cause)> {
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
    let names: BTreeMap<Digest, &str> =
        pre.names.iter().chain(post.names.iter()).map(|(k, n)| (*k, n.as_str())).collect();
    let findings = v
        .findings
        .iter()
        .map(|f| (f.kind, f.key.and_then(|k| names.get(&k).copied()).unwrap_or("?").to_owned()))
        .collect();
    Pair { verdict: v.kind, findings, pre_causes: causes(pre), post_causes: causes(post), facts }
}
