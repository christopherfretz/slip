//! WP-313 reads committed `Alias`, `DefaultArg`, and `Satisfaction` keys.
//! Each fixture pins Kiln's records independently of the digest and verdict.

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest, trace};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::types::TemplateArg;
use slip_kiln::kiln::ast::written_refs::{
    DeductionExtra, DeductionStep, FailReason, RegionPart, RootSlot, RootTag, SpecUnkeyedKind,
    SubstAccountCommit, SubstDelegation, SubstFail, SubstKind, SubstOutcome, TokenLessRole,
};
use slip_kiln::kiln::ast::{Ast, DeclId, RawId};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_verify::compare::{Exemptions, compare_groups, verdict};

#[path = "subst_additional_kinds/failed_attempts.rs"]
mod failed_attempts;

const HEAD: &str = "struct Base { struct X { int m; }; struct Y { int m; }; };\n\
    namespace NS { struct S : Base { struct MEMBER { int m; }; }; }\n";

const ALIAS: &str = "template<class T> using R = decltype(sizeof(typename T::X)); R<NS::S> v, w;";
const DEFAULT: &str = "template<class T, int D = sizeof(typename T::X),\n\
    int E = alignof(typename T::Y)> struct C {}; C<NS::S> v, w;";
const SATISFACTION: &str = "template<class T> concept HasS = requires { typename T::X; };\n\
    constexpr bool v = HasS<NS::S>;";

const ALIAS_UNIT: &str = "bindings in alias R<n::S>";
const DEFAULT_2: &str = "bindings in default argument 2 of C for <n::S>";
const DEFAULT_3: &str = "bindings in default argument 3 of C for <n::S, 4>";
const SATISFACTION_UNIT: &str = "bindings in the satisfaction of HasS<n::S>";

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

/// The control maps namespace m to n. The wrong image maps the declaration
/// h back to X, but the untouched pattern selects the inherited `Base::X`.
fn rules() -> (RuleTable, RuleTable) {
    let namespace =
        Key { kind: KeyKind::Namespace, parent: Parent::Root, name: ident("n"), disc: None }.id();
    let class =
        Key { kind: KeyKind::Class, parent: Parent::Unit(namespace), name: ident("S"), disc: None }
            .id();
    let moved = Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: ident("m"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("n"),
    };
    let renamed = Rule {
        kind: KeyKind::Class,
        parent: Parent::Unit(class),
        name: ident("h"),
        disc: None,
        to_parent: Parent::Unit(class),
        to_name: ident("X"),
    };
    (
        RuleTable::new(vec![moved]).expect("namespace rule"),
        RuleTable::new(vec![renamed]).expect("member rule"),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fact {
    kind: SubstKind,
    parameter: Option<String>,
    rows: usize,
    account: Option<u16>,
    outcome: SubstOutcome,
    slots: Vec<RootTag>,
}

fn fact(
    kind: SubstKind,
    parameter: Option<&str>,
    rows: usize,
    outcome: SubstOutcome,
    slots: &[RootTag],
) -> Fact {
    Fact {
        kind,
        parameter: parameter.map(str::to_owned),
        rows,
        account: Some(0),
        outcome,
        slots: slots.to_vec(),
    }
}

fn declaration_name(ast: &Ast, d: DeclId) -> &str {
    let DeclNameView::Identifier(s) = ast.names.view(ast.decls.get(d).name()) else {
        panic!("unnamed declaration in the fixture");
    };
    ast.symbols().as_str(s)
}

fn census(ast: &Ast) -> Vec<Fact> {
    let refs = &ast.written_refs;
    let mut facts: Vec<_> = refs
        .subst_keys()
        .map(|(id, k)| Fact {
            kind: k.kind,
            parameter: k.parameter().map(|d| declaration_name(ast, d).to_owned()),
            rows: refs.subst_rows(id).len(),
            account: k.unaccounted(),
            outcome: k.outcome,
            slots: refs.subst_root(id).iter().map(|slot| slot.tag).collect(),
        })
        .collect();
    facts.sort_unstable_by(|a, b| {
        (a.kind as u8, a.parameter.as_deref()).cmp(&(b.kind as u8, b.parameter.as_deref()))
    });
    facts
}

type Sections = BTreeMap<&'static str, Vec<u8>>;

struct Image {
    output: Output,
    facts: Vec<Fact>,
    range_rows: [usize; 2],
    range_pattern_rows: [usize; 2],
    sections: BTreeMap<Digest, Sections>,
}

fn image(src: &str, rules: &RuleTable, traces: bool) -> Image {
    inspect(src, rules, traces, None)
}

fn inspect(src: &str, rules: &RuleTable, traces: bool, edit: Option<&dyn Fn(&mut Ast)>) -> Image {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}\n{src}", p.diagnostics);
        let edited = edit.map(|edit| {
            let bytes = slip_kiln::kiln::snap::to_bytes(p.ast);
            let mut ast: Ast = slip_kiln::kiln::snap::from_bytes(&bytes).expect("decode AST");
            ast.written_refs = p.ast.written_refs.clone();
            edit(&mut ast);
            ast
        });
        let ast = edited.as_ref().unwrap_or(p.ast);
        let path = |f| p.sm.file_name(f).as_bytes().to_vec();
        let input = Input { ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules,
            read_only: ReadOnly::new(&|_| false),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
            symbols: None,
        };
        let output = digest(&input, &opts);
        let sections = if traces { traced(&input, &opts, &output) } else { BTreeMap::new() };
        let refs = &ast.written_refs;
        let range_roles = [TokenLessRole::RangeBegin, TokenLessRole::RangeEnd];
        let range_rows = range_roles
            .map(|role| refs.token_less_selections().filter(|row| row.role == role).count());
        let range_pattern_rows = range_roles.map(|role| {
            refs.token_less_selections()
                .filter(|row| row.role == role && row.is_dependent())
                .count()
        });
        Image { output, facts: census(ast), range_rows, range_pattern_rows, sections }
    })
    .expect("parsed and digested")
}

fn unit_keys(o: &Output) -> Vec<Digest> {
    let mut keys: Vec<_> = o
        .names
        .iter()
        .filter(|(_, name)| name.starts_with("bindings in "))
        .map(|(key, _)| *key)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

fn traced(input: &Input<'_>, opts: &Options<'_>, o: &Output) -> BTreeMap<Digest, Sections> {
    let keys = unit_keys(o);
    assert!(!keys.is_empty(), "expected a substitution unit");
    let result = trace::trace(input, opts, &keys);
    assert!(!result.panicked, "substitution tracing panicked");
    assert_eq!(result.traces.len(), keys.len(), "every unit must trace");
    result
        .traces
        .iter()
        .map(|t| {
            let expected = if o
                .digests
                .groups
                .iter()
                .flat_map(|g| g.units.iter().flatten())
                .any(|u| u.key == t.key && u.is_substitution_attempt())
            {
                &["head", "slots", "rows", "edges", "attempt"][..]
            } else {
                &["head", "slots", "rows", "edges"][..]
            };
            assert_eq!(t.sections.iter().map(|&(label, _)| label).collect::<Vec<_>>(), expected);
            let sections = t
                .sections
                .iter()
                .enumerate()
                .map(|(i, &(label, start))| {
                    let start = usize::try_from(start).expect("stream offset");
                    let end = t.sections.get(i + 1).map_or(t.stream.len(), |&(_, end)| {
                        usize::try_from(end).expect("stream offset")
                    });
                    (label, t.stream[start..end].to_vec())
                })
                .collect();
            (t.key, sections)
        })
        .collect()
}

impl Image {
    fn count(&self, name: &str) -> u64 {
        let name = format!("digest.substitution.{name}");
        self.output.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
    }

    fn assert_read(&self, word: &str, keys: u64, rows: u64, empty: u64) {
        assert_eq!(self.output.causes, [], "unexpected indeterminate cause");
        assert_eq!(self.count("keys"), keys);
        assert_eq!(self.count("units"), keys);
        assert_eq!(self.count(&format!("keys.{word}")), keys);
        assert_eq!(self.count(&format!("units.{word}")), keys);
        assert_eq!(self.count("rows"), rows);
        assert_eq!(self.count("empty"), empty);
    }
}

fn compare(pre: &Image, post: &Image) -> (VerdictKind, Vec<(FindingKind, String)>) {
    let a: Vec<_> = pre.output.digests.groups.iter().collect();
    let b: Vec<_> = post.output.digests.groups.iter().collect();
    let cmp = compare_groups(&a, &b, &Exemptions::default()).expect("groups comparable");
    let zero = Digest([0; 32]);
    let v = verdict(cmp, zero, zero, 64);
    let findings = v
        .findings
        .iter()
        .map(|f| {
            let name = pre
                .output
                .names
                .iter()
                .chain(&post.output.names)
                .find_map(|(k, n)| (Some(*k) == f.key).then_some(n.as_str()))
                .unwrap_or("?");
            (f.kind, name.to_owned())
        })
        .collect();
    (v.kind, findings)
}

fn assert_verdict(pre: &Image, post: &Image, kind: VerdictKind, findings: &[(FindingKind, &str)]) {
    let actual = compare(pre, post);
    assert_eq!(
        (actual.0, actual.1.iter().map(|(kind, name)| (*kind, name.as_str())).collect::<Vec<_>>()),
        (kind, findings.to_vec())
    );
}

fn changes<'a>(pre: &'a Image, post: &Image) -> Vec<(&'a str, &'static str)> {
    assert_eq!(
        pre.sections.keys().collect::<Vec<_>>(),
        post.sections.keys().collect::<Vec<_>>(),
        "mapped unit identities"
    );
    let mut changes = Vec::new();
    for (key, a) in &pre.sections {
        let name = &pre.output.names.iter().find(|(k, _)| k == key).expect("unit name").1;
        let b = &post.sections[key];
        changes.extend(a.iter().filter_map(|(&section, bytes)| {
            (bytes != &b[section]).then_some((name.as_str(), section))
        }));
    }
    changes.sort_unstable();
    changes
}

fn mapped_binding(body: &str) -> [Image; 3] {
    let (moved, renamed) = rules();
    let source = format!("{HEAD}{body}");
    let pre = image(&source.replace("NS", "n").replace("MEMBER", "X"), &RuleTable::empty(), true);
    let control = image(&source.replace("NS", "m").replace("MEMBER", "X"), &moved, true);
    let wrong = image(&source.replace("NS", "n").replace("MEMBER", "h"), &renamed, true);
    assert_verdict(&pre, &control, VerdictKind::Verified, &[]);
    assert_eq!(changes(&pre, &control), []);
    [pre, wrong, control]
}

#[test]
fn alias_compares_each_binding_once() {
    let [pre, wrong, control] = mapped_binding(ALIAS);
    for i in [&pre, &wrong, &control] {
        assert_eq!(
            i.facts,
            [fact(SubstKind::Alias, None, 1, SubstOutcome::Substituted, &[RootTag::Type])]
        );
        i.assert_read("alias", 1, 1, 0);
    }
    assert_verdict(
        &pre,
        &wrong,
        VerdictKind::Mismatch,
        &[
            (FindingKind::DerivedChanged, "R::<operands>"),
            (FindingKind::DerivedChanged, ALIAS_UNIT),
        ],
    );
    assert_eq!(changes(&pre, &wrong), [(ALIAS_UNIT, "rows"), (ALIAS_UNIT, "slots")]);
}

/// Kiln WP-4986 keys a base-clause with a value-dependent argument
/// (`SubstKind::BaseClause`, Kiln §18.14.11): one `Substituted` key per
/// specialisation, one `Type` root slot per base. The digest reads it as a
/// substitution unit (`spec/digest.md` §2.5). The base is `Z<4>` in every
/// image; the unit and the specialisation's operands see `T::X` bind the
/// inherited `Base::X`.
#[test]
fn base_clause_compares_its_binding() {
    const UNIT: &str = "bindings in the base-clause of D<n::S>";
    const BODY: &str = "template<int N> struct Z {};
        template<class T> struct D : Z<sizeof(typename T::X)> {}; D<NS::S> v;";
    let [pre, wrong, control] = mapped_binding(BODY);
    for i in [&pre, &wrong, &control] {
        assert_eq!(
            i.facts,
            [fact(SubstKind::BaseClause, None, 1, SubstOutcome::Substituted, &[RootTag::Type])]
        );
        assert_eq!(i.count("unread.base_clause"), 0);
        i.assert_read("base_clause", 1, 1, 0);
    }
    assert_verdict(
        &pre,
        &wrong,
        VerdictKind::Mismatch,
        &[
            (FindingKind::DerivedChanged, "D<n::S>::<definition>::<operands>"),
            (FindingKind::DerivedChanged, UNIT),
            (FindingKind::DerivedChanged, "D<n::S>::<operands>"),
        ],
    );
    assert_eq!(changes(&pre, &wrong), [(UNIT, "rows"), (UNIT, "slots")]);
}

/// A `BaseClause` root holds one `Type` slot per base (Kiln §18.14.11). A
/// slot of another tag refuses the unit (`substitution/root-tag`); the same
/// key with `Type` slots only, of any count, is read.
#[test]
fn base_clause_root_holds_type_slots_only() {
    type Root = fn(RootSlot) -> Vec<RootSlot>;
    const SRC: &str = "template<int N> struct Z {};
        template<class T> struct D : Z<sizeof(T)> {};
        template<class T> struct E : Z<sizeof(T)> {};
        D<int> v; E<long> w;";
    let rules = RuleTable::empty();
    let control = image(SRC, &rules, false);
    control.assert_read("base_clause", 2, 0, 0);
    let root_tag = Cause::Unaccounted("substitution/root-tag");
    let roots: [(Root, Option<Cause>); 4] = [
        (|base| vec![base], None),
        (|base| vec![base, base], None),
        (|_| vec![RootSlot::FAILED], Some(root_tag)),
        (|base| vec![base, RootSlot::NOT_REACHED], Some(root_tag)),
    ];
    for (root, cause) in roots {
        let injected = inspect(
            SRC,
            &rules,
            false,
            Some(&|ast| {
                let e = ast
                    .decls
                    .ids()
                    .find(|&d| {
                        ast.decls.get(d).kind() == DeclKind::ClassTemplate
                            && declaration_name(ast, d) == "E"
                    })
                    .expect("E");
                let refs = &mut ast.written_refs;
                let (id, key) = refs.subst_keys().find(|(_, k)| k.template != e).expect("D's key");
                let base = refs.subst_root(id)[0];
                assert_eq!(base.tag, RootTag::Type);
                refs.commit_subst_with_account(
                    SubstKind::BaseClause,
                    SubstOutcome::Substituted,
                    e,
                    key.args,
                    0,
                    &[],
                    &root(base),
                    SubstAccountCommit { unaccounted: 0, ..SubstAccountCommit::default() },
                )
                .expect("new record");
            }),
        );
        assert_eq!(injected.count("keys.base_clause"), 3);
        assert_eq!(injected.count("units.base_clause"), 3);
        let causes = named_causes(&injected);
        match cause {
            None => assert!(causes.is_empty(), "{causes:?}"),
            Some(cause) => {
                assert_eq!(causes, [("bindings in the base-clause of E<int>", cause)]);
            }
        }
    }
}

/// WP-4658 records the settled selection even when the unused first argument
/// is still dependent. The mapped digest compares the binding by alias key.
#[test]
fn settled_dependent_alias_compares_its_binding() {
    const UNIT: &str = "bindings in alias R<type-parameter-0-0, n::S>";
    const BODY: &str = "template<class T, class U> using R = typename U::X;
        template<class T> struct Holder { R<T, NS::S> v; };";
    let [pre, wrong, control] = mapped_binding(BODY);
    for i in [&pre, &wrong, &control] {
        assert_eq!(
            i.facts,
            [fact(SubstKind::Alias, None, 1, SubstOutcome::Substituted, &[RootTag::Type])]
        );
        assert_eq!(i.count("unkeyed.alias"), 0);
        i.assert_read("alias", 1, 1, 0);
    }
    assert_verdict(
        &pre,
        &wrong,
        VerdictKind::Mismatch,
        &[
            (FindingKind::Changed, "Holder::v"),
            (FindingKind::DerivedChanged, UNIT),
            (FindingKind::DerivedChanged, "R::<operands>"),
        ],
    );
    assert_eq!(changes(&pre, &wrong), [(UNIT, "rows"), (UNIT, "slots")]);
}

/// Adding a lookup that still needs the first argument keeps the Alias mark.
#[test]
fn partially_dependent_alias_retains_unkeyed_refusal() {
    const UNIT: &str = "<substitution unkeyed alias>";
    let pattern = format!(
        "{HEAD}template<class, class> struct Pair;
            template<class T, class U> using R = Pair<typename U::X, typename T::Y>;
            template<class T> struct Holder {{ R<T, NS::S>* v; }};"
    );
    let before =
        image(&pattern.replace("NS", "n").replace("MEMBER", "X"), &RuleTable::empty(), false);
    let after = image(&pattern.replace("NS", "m").replace("MEMBER", "X"), &rules().0, false);
    for i in [&before, &after] {
        assert_eq!(i.count("keys.alias"), 0);
        assert_eq!(i.count("unkeyed.alias"), 1);
        assert_eq!(named_causes(i), [(UNIT, Cause::Unaccounted("substitution/unkeyed"))]);
    }
    assert_verdict(
        &before,
        &after,
        VerdictKind::Mismatch,
        &[(FindingKind::DerivedIndeterminate, UNIT)],
    );
}

#[test]
fn default_argument_parameter_positions_distinguish_units() {
    let [pre, wrong, control] = mapped_binding(DEFAULT);
    for i in [&pre, &wrong, &control] {
        assert_eq!(
            i.facts,
            [
                fact(
                    SubstKind::DefaultArg,
                    Some("D"),
                    1,
                    SubstOutcome::Substituted,
                    &[RootTag::Args]
                ),
                fact(
                    SubstKind::DefaultArg,
                    Some("E"),
                    1,
                    SubstOutcome::Substituted,
                    &[RootTag::Args]
                ),
            ]
        );
        i.assert_read("default_arg", 2, 2, 2);
    }
    // Their prior arguments already differ, so a two-unit count alone does
    // not prove the parameter's position participates in the discriminator.
    let keys: BTreeMap<_, _> = pre
        .output
        .names
        .iter()
        .filter(|(_, name)| name.starts_with("bindings in default "))
        .map(|(id, name)| (name.as_str(), id.to_string()))
        .collect();
    assert_eq!(
        keys,
        BTreeMap::from([
            (
                DEFAULT_2,
                "252541488a2cb7ab1531e2bb39e691c9ef1e5cf9755881f989c38c063b47eeef".to_owned()
            ),
            (
                DEFAULT_3,
                "e6fb678aff58c3ee7c48df74bc59b7e254b70418771084417515630f110dcbc8".to_owned()
            ),
        ])
    );
    assert_verdict(
        &pre,
        &wrong,
        VerdictKind::Mismatch,
        &[(FindingKind::DerivedChanged, DEFAULT_2), (FindingKind::DerivedChanged, "C::<operands>")],
    );
    assert_eq!(changes(&pre, &wrong), [(DEFAULT_2, "rows")]);
}

const INHERITED_DEFAULT: &str = "struct S { using X = int; };
    template<class T, class U = typename T::X> struct Box;
    using Before = Box<S>;
    template<class T, class U> struct Box {};
    using After = Box<S>;";

/// Kiln WP-4651 assigns both uses of the inherited default one complete key.
#[test]
fn inherited_default_redeclaration_reuses_the_complete_key() {
    let pre_text = format!("namespace n {{ {INHERITED_DEFAULT} }}");
    let post_text = format!("namespace m {{ {INHERITED_DEFAULT} }}");
    let (moved, _) = rules();
    let pre = image(&pre_text, &RuleTable::empty(), false);
    let post = image(&post_text, &moved, false);
    for side in [&pre, &post] {
        assert_eq!(
            side.facts,
            [fact(
                SubstKind::DefaultArg,
                Some("U"),
                1,
                SubstOutcome::Substituted,
                &[RootTag::Args]
            )]
        );
        side.assert_read("default_arg", 1, 1, 1);
    }
    assert_verdict(&pre, &post, VerdictKind::Verified, &[]);
}

/// Old Kiln records used two parameter handles for the same inherited default.
#[test]
fn inherited_default_redeclaration_refuses_a_duplicate_record() {
    const UNIT: &str = "bindings in default argument 2 of Box for <S>";
    let image = inspect(
        INHERITED_DEFAULT,
        &RuleTable::empty(),
        false,
        Some(&|ast| {
            let refs = &ast.written_refs;
            let keys: Vec<_> = refs.subst_keys().collect();
            let [(id, key)] = keys.as_slice() else {
                panic!("expected one committed default: {keys:?}");
            };
            let key = **key;
            let parameter = key.parameter().expect("original parameter");
            assert_eq!(ast.template_parm(parameter).expect("parameter").index, 1);
            let duplicate = ast
                .decls
                .ids()
                .find(|&d| {
                    d != parameter
                        && ast.template_parm(d).is_some_and(|p| p.index == 1)
                        && declaration_name(ast, d) == "U"
                })
                .expect("redeclared parameter");
            let root = refs.subst_root(*id).to_vec();
            let rows = refs.subst_rows(*id).to_vec();
            ast.written_refs
                .commit_subst_with_account(
                    key.kind,
                    key.outcome,
                    key.template,
                    key.args,
                    duplicate.raw(),
                    &rows,
                    &root,
                    SubstAccountCommit { unaccounted: 0, ..SubstAccountCommit::default() },
                )
                .expect("a second raw key identity");
        }),
    );
    assert_eq!(image.count("keys.default_arg"), 2);
    assert_eq!(image.count("units.default_arg"), 2);
    assert_eq!(named_causes(&image), [(UNIT, Cause::Collision)]);
    assert_verdict(
        &image,
        &image,
        VerdictKind::Mismatch,
        &[(FindingKind::DerivedIndeterminate, UNIT)],
    );
}

#[test]
fn satisfaction_compares_bindings_even_if_both_images_satisfy() {
    let [pre, wrong, control] = mapped_binding(SATISFACTION);
    for i in [&pre, &wrong, &control] {
        assert_eq!(
            i.facts,
            [fact(SubstKind::Satisfaction, None, 1, SubstOutcome::Substituted, &[RootTag::Expr])]
        );
        i.assert_read("satisfaction", 1, 1, 1);
    }
    assert_verdict(
        &pre,
        &wrong,
        VerdictKind::Mismatch,
        &[
            (FindingKind::DerivedChanged, SATISFACTION_UNIT),
            (FindingKind::DerivedChanged, "HasS::<operands>"),
        ],
    );
    assert_eq!(changes(&pre, &wrong), [(SATISFACTION_UNIT, "rows")]);
}

#[test]
fn satisfaction_distinguishes_unreached_failed_and_evaluated_false() {
    const PREFIX: &str = "struct X { static constexpr bool gate = GATE; };\n\
         template<class T> concept HasS = T::gate && (ATOM);\n\
         static_assert(!HasS<X>);";
    const SAT: &str = "bindings in the satisfaction of HasS<X>";
    // Kiln WP-5745: a conjunct behind an unsatisfied one counts, and so does a
    // failure that is not on Kiln's list (an array of negative size). The slot
    // is what the pair is about, and it is compared all the same.
    let not_judged = |i: &Image| {
        assert_eq!(i.output.causes.len(), 1, "{:?}", i.output.causes);
        assert_eq!(i.output.causes[0].1, Cause::Unaccounted("substitution/unaccounted"));
    };
    for (atom, reached, count) in [
        ("sizeof(T)==0", RootTag::Expr, 0),
        ("sizeof(int[(sizeof(T)==1) ? -1 : 1])==0", RootTag::Failed, 1),
    ] {
        let text = PREFIX.replace("ATOM", atom);
        let rules = RuleTable::empty();
        let pre = image(&text.replace("GATE", "false"), &rules, true);
        let post = image(&text.replace("GATE", "true"), &rules, true);
        for (i, tag, account) in [(&pre, RootTag::NotReached, 1), (&post, reached, count)] {
            let slots = [RootTag::Expr, tag];
            let mut want =
                fact(SubstKind::Satisfaction, None, 1, SubstOutcome::Unsatisfied, &slots);
            want.account = Some(account);
            assert_eq!(i.facts, [want]);
        }
        not_judged(&pre);
        if count == 0 {
            post.assert_read("satisfaction", 1, 1, 0);
        } else {
            not_judged(&post);
        }
        assert_verdict(
            &pre,
            &post,
            VerdictKind::Mismatch,
            &[
                (FindingKind::Changed, "X::gate"),
                (FindingKind::DerivedChanged, "X::gate::<value>"),
                (FindingKind::DerivedIndeterminate, SAT),
            ],
        );
        assert_eq!(changes(&pre, &post), [(SAT, "slots")]);
    }
}

#[test]
fn satisfaction_compares_the_outcome_with_identical_slot_and_row() {
    const TEXT: &str = "struct X { static constexpr bool gate = GATE; };\n\
         template<class T> concept HasS = T::gate; constexpr bool x = HasS<X>;";
    const SAT: &str = "bindings in the satisfaction of HasS<X>";
    let rules = RuleTable::empty();
    let pre = image(&TEXT.replace("GATE", "false"), &rules, true);
    let post = image(&TEXT.replace("GATE", "true"), &rules, true);
    for (i, outcome) in [(&pre, SubstOutcome::Unsatisfied), (&post, SubstOutcome::Substituted)] {
        assert_eq!(i.facts, [fact(SubstKind::Satisfaction, None, 1, outcome, &[RootTag::Expr])]);
        i.assert_read("satisfaction", 1, 1, 0);
    }
    assert_verdict(
        &pre,
        &post,
        VerdictKind::Mismatch,
        &[
            (FindingKind::Changed, "X::gate"),
            (FindingKind::Changed, "x"),
            (FindingKind::DerivedChanged, SAT),
            (FindingKind::DerivedChanged, "X::gate::<value>"),
            (FindingKind::DerivedChanged, "x::<value>"),
        ],
    );
    assert_eq!(changes(&pre, &post), [(SAT, "head")]);
}

/// Both atoms evaluate to true. Alter only the completed key's expression
/// root so an unchanged outcome or row census cannot mask ignoring the slot.
#[test]
fn satisfaction_reads_the_reached_expression_root() {
    const SRC: &str = "template<class T> concept HasS = true;
        constexpr bool left = true;
        constexpr bool right = (1 == 1);";
    const UNIT: &str = "bindings in the satisfaction of HasS<const bool>";
    let make = |atom| {
        inspect(
            SRC,
            &RuleTable::empty(),
            true,
            Some(&|ast| {
                let concept = ast
                    .decls
                    .ids()
                    .find(|&d| ast.decls.get(d).kind() == DeclKind::Concept)
                    .expect("concept");
                let variable = ast
                    .decls
                    .ids()
                    .find(|&d| {
                        ast.decls.get(d).kind() == DeclKind::Var && declaration_name(ast, d) == atom
                    })
                    .expect("atom fixture");
                let ty = ast.decls.get(variable).ty().expect("bool");
                let expr = ast.decls.var(variable).and_then(|data| data.init).expect("initializer");
                let args = ast.types.arg_list(&[TemplateArg::ty(ty)]);
                ast.written_refs
                    .commit_subst_with_account(
                        SubstKind::Satisfaction,
                        SubstOutcome::Substituted,
                        concept,
                        args,
                        0,
                        &[],
                        &[RootSlot::expr(expr)],
                        SubstAccountCommit { unaccounted: 0, ..SubstAccountCommit::default() },
                    )
                    .expect("completed synthetic key");
            }),
        )
    };
    let left = make("left");
    let right = make("right");
    for image in [&left, &right] {
        image.assert_read("satisfaction", 1, 0, 1);
        assert_eq!(
            image.facts,
            [fact(SubstKind::Satisfaction, None, 0, SubstOutcome::Substituted, &[RootTag::Expr])]
        );
    }
    assert_verdict(&left, &right, VerdictKind::Mismatch, &[(FindingKind::DerivedChanged, UNIT)]);
    assert_eq!(changes(&left, &right), [(UNIT, "slots")]);
}

#[test]
fn completed_alias_with_empty_rows_still_has_a_unit() {
    let src = "template<int N> struct Box {};\n\
        template<class T> using R = Box<sizeof(T)>; R<int> v, w;";
    let image = image(src, &RuleTable::empty(), true);
    assert_eq!(
        image.facts,
        [fact(SubstKind::Alias, None, 0, SubstOutcome::Substituted, &[RootTag::Type])]
    );
    image.assert_read("alias", 1, 0, 0);
    assert_verdict(&image, &image, VerdictKind::Verified, &[]);
}

fn named_causes(i: &Image) -> Vec<(&str, Cause)> {
    let mut causes: Vec<_> = i
        .output
        .causes
        .iter()
        .map(|(key, cause)| {
            let name = i.output.names.iter().find(|(k, _)| k == key).expect("cause name");
            (name.1.as_str(), *cause)
        })
        .collect();
    causes.sort_unstable_by_key(|&(name, _)| name);
    causes
}

/// Kiln WP-4720 commits a complete `Substituted` `NttpType` key per
/// application, with one `Type` root slot (Kiln §18.14.1, §18.14.10).
/// WP-332 reads it as a substitution unit (`spec/digest.md` §2.5).
#[test]
fn adl_in_an_nttp_type_compares_complete_keys() {
    for source in [
        include_str!("subst_additional_kinds/nttp_type_pre.cpp"),
        include_str!("subst_additional_kinds/nttp_type_post.cpp"),
    ] {
        let files = [("main.cpp", source)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
            let refs = &parsed.ast.written_refs;
            assert_eq!(refs.subst_keys().count(), 3);
            for (id, key) in refs.subst_keys() {
                assert_eq!(key.kind, SubstKind::NttpType);
                assert_eq!(key.outcome, SubstOutcome::Substituted);
                assert_eq!(key.unaccounted(), Some(0));
                assert_eq!(refs.subst_rows(id).len(), 2);
                let slots: Vec<_> = refs.subst_root(id).iter().map(|slot| slot.tag).collect();
                assert_eq!(slots, [RootTag::Type]);
            }
            assert_eq!(
                SpecUnkeyedKind::ALL
                    .map(|kind| refs.specs().filter(|(_, row)| row.was_unkeyed(kind)).count()),
                [0, 0, 0, 0]
            );
        })
        .expect("parse the p11 source with Kiln's written-reference table");
        let image = image(source, &RuleTable::empty(), false);
        assert_eq!(image.count("keys.nttp_type"), 3);
        assert_eq!(image.count("unread.nttp_type"), 0);
        assert_eq!(image.count("units.nttp_type"), 3);
        assert!(named_causes(&image).is_empty(), "{:?}", named_causes(&image));
        assert_verdict(&image, &image, VerdictKind::Verified, &[]);
    }
}

/// Kiln marks an `NttpType` key incomplete by a positive account or by
/// divergence (Kiln §18.14.11, §18.14.12). Each refuses by name, even on
/// identical images. Nothing else about a complete key is refused.
#[test]
fn incomplete_nttp_type_keys_refuse() {
    type Edit = fn(&mut Ast, slip_kiln::kiln::ast::written_refs::SubstKeyId);
    let source = include_str!("subst_additional_kinds/nttp_type_pre.cpp");
    let edits: [(Edit, Cause); 2] = [
        (
            |ast, id| ast.written_refs.adjust_subst_unaccounted(id, 1),
            Cause::Unaccounted("substitution/unaccounted"),
        ),
        (
            |ast, id| ast.written_refs.mark_subst_diverged(id),
            Cause::Unaccounted("substitution/diverged"),
        ),
    ];
    for (edit, cause) in edits {
        let image = inspect(
            source,
            &RuleTable::empty(),
            false,
            Some(&|ast| {
                let (id, key) = ast.written_refs.subst_keys().next().expect("an NTTP type key");
                assert_eq!(key.kind, SubstKind::NttpType);
                edit(ast, id);
            }),
        );
        let causes = named_causes(&image);
        assert_eq!(causes.len(), 1, "{causes:?}");
        assert!(causes[0].0.starts_with("bindings in a non-type parameter type of "), "{causes:?}");
        assert_eq!(causes[0].1, cause);
        assert_verdict(
            &image,
            &image,
            VerdictKind::Mismatch,
            &[(FindingKind::DerivedIndeterminate, causes[0].0)],
        );
    }
}

#[test]
fn each_unkeyed_mark_refuses_even_on_identical_images() {
    const UNKEYED: Cause = Cause::Unaccounted("substitution/unkeyed");
    for kind in SpecUnkeyedKind::ALL {
        let (pattern, unit, word) = match kind {
            SpecUnkeyedKind::Alias => (ALIAS, "<substitution unkeyed alias>", "alias"),
            SpecUnkeyedKind::DefaultArg => {
                (DEFAULT, "<substitution unkeyed default_arg>", "default_arg")
            }
            SpecUnkeyedKind::Satisfaction => {
                (SATISFACTION, "<substitution unkeyed satisfaction>", "satisfaction")
            }
            SpecUnkeyedKind::NttpType => (ALIAS, "<substitution unkeyed nttp_type>", "nttp_type"),
        };
        let src = format!("{HEAD}{pattern}").replace("NS", "n").replace("MEMBER", "X");
        let rules = RuleTable::empty();
        let unmarked = image(&src, &rules, false);
        assert_eq!(unmarked.output.causes, []);
        assert_eq!(unmarked.count(&format!("unkeyed.{word}")), 0);
        // The producer supplies the specialization row. Add only the mark
        // through Kiln's public hook, leaving the row and key census intact.
        let marked = inspect(
            &src,
            &rules,
            false,
            Some(&|ast| {
                let refs = &mut ast.written_refs;
                let (id, row) = refs.specs().find(|(_, r)| r.entity.is_some()).expect("row");
                assert_eq!(row.unkeyed, 0);
                let row = *row;
                assert_eq!(
                    refs.push_spec(slip_kiln::kiln::ast::written_refs::SpecRef {
                        unkeyed: kind as u8,
                        ..row
                    }),
                    id
                );
                assert_eq!(refs.specs().filter(|(_, r)| r.was_unkeyed(kind)).count(), 1);
            }),
        );
        assert_eq!(marked.facts, unmarked.facts);
        assert_eq!(marked.count(&format!("unkeyed.{word}")), 1);
        assert_eq!(marked.count("sentinels"), 1);
        assert_eq!(named_causes(&marked), [(unit, UNKEYED)]);
        assert_verdict(
            &marked,
            &marked,
            VerdictKind::Mismatch,
            &[(FindingKind::DerivedIndeterminate, unit)],
        );
    }
}

/// Nonzero attempt accounts refuse for every readable kind, as
/// `substitution/unaccounted` (WP-341). Each injected record has a
/// distinct, real template owner.
#[test]
fn wp313_new_variants_fail_closed() {
    const SRC: &str = "template<int N> struct Box {};
        template<class T> using R = Box<sizeof(T)>;
        template<class T> using Other = Box<sizeof(T)>;
        template<class T> void candidate(T);
        R<int> r;";
    let rules = RuleTable::empty();
    let control = image(SRC, &rules, false);
    control.assert_read("alias", 1, 0, 0);
    for (kind, outcome, owner_kind, owner_name, unit, cause) in [
        (
            SubstKind::Alias,
            SubstOutcome::Failed,
            DeclKind::TypeAliasTemplate,
            "Other",
            "bindings in alias Other<int>",
            Cause::Unaccounted("substitution/unaccounted"),
        ),
        (
            SubstKind::Deduction,
            SubstOutcome::Rejected,
            DeclKind::FunctionTemplate,
            "candidate",
            "bindings in deduction of ",
            Cause::Unaccounted("substitution/unaccounted"),
        ),
    ] {
        let injected = inspect(
            SRC,
            &rules,
            false,
            Some(&|ast| {
                let owner = ast
                    .decls
                    .ids()
                    .find(|&d| {
                        ast.decls.get(d).kind() == owner_kind
                            && declaration_name(ast, d) == owner_name
                    })
                    .expect("injection target");
                let refs = &mut ast.written_refs;
                let (_, key) = refs.subst_keys().next().expect("complete R key");
                let args = key.args;
                let mut account =
                    SubstAccountCommit { unaccounted: 1, ..SubstAccountCommit::default() };
                let extra = if kind == SubstKind::Alias {
                    account.failure = Some(SubstFail {
                        entry: None,
                        child: SubstFail::NO_CHILD,
                        reason: FailReason::MISMATCH,
                    });
                    0
                } else {
                    DeductionExtra::new(DeductionStep::Post, 0, 0).encode()
                };
                refs.commit_subst_with_account(
                    kind,
                    outcome,
                    owner,
                    args,
                    extra,
                    &[],
                    &[],
                    account,
                )
                .expect("new record");
            }),
        );
        assert_eq!(injected.facts.len(), 2);
        assert!(
            injected
                .facts
                .iter()
                .any(|f| { f.kind == kind && f.outcome == outcome && f.account == Some(1) })
        );
        let causes = named_causes(&injected);
        let [(name, actual)] = causes.as_slice() else { panic!("{causes:?}") };
        assert!(name.starts_with(unit), "{causes:?}");
        assert_eq!(*actual, cause);
        assert_verdict(
            &injected,
            &injected,
            VerdictKind::Mismatch,
            &[(FindingKind::DerivedIndeterminate, name)],
        );
        if kind == SubstKind::Deduction {
            assert_eq!(injected.count("keys.deduction"), 1);
            assert_eq!(injected.count("unread.deduction"), 0);
            assert_eq!(injected.count("units.deduction"), 1);
        }
    }
}

#[test]
fn two_partial_matches_share_one_changed_alias_key() {
    let pre = include_str!("../../../docs/design/notes/267r2-cxx/move_alias_shared_pre.cpp");
    let moved = include_str!("../../../docs/design/notes/267r2-cxx/move_alias_shared_post.cpp");
    let control = include_str!("../../../docs/design/notes/267r2-cxx/move_alias_shared_ctl.cpp");
    let wrong_rule = RuleTable::new(vec![class_move("n2", "n1", "A")]).expect("move A");
    let renamed = RuleTable::new(vec![Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: ident("m1"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("n1"),
    }])
    .expect("namespace rule");

    let [pre, wrong, control] = [
        image(pre, &RuleTable::empty(), true),
        image(moved, &wrong_rule, true),
        image(control, &renamed, true),
    ];
    for i in [&pre, &wrong, &control] {
        assert_eq!(i.output.causes, []);
        assert_eq!(
            i.facts.iter().map(|f| (f.kind, f.rows, f.account)).collect::<Vec<_>>(),
            [(SubstKind::PartialMatch, 0, Some(0)); 6]
                .into_iter()
                .chain([(SubstKind::Alias, 2, Some(0)); 3])
                .collect::<Vec<_>>()
        );
        assert_eq!(i.count("units.alias"), 3);
        assert_eq!(i.count("units.partial_match"), 6);
        assert_eq!(i.count("edges.key.alias"), 6);
        assert_eq!(i.count("rows"), 6);
    }
    assert_verdict(&pre, &control, VerdictKind::Verified, &[]);
    assert_eq!(changes(&pre, &control), []);
    let unit = "bindings in alias R<n1::A>";
    assert_verdict(&pre, &wrong, VerdictKind::Mismatch, &[(FindingKind::DerivedChanged, unit)]);
    assert_eq!(changes(&pre, &wrong), [(unit, "rows"), (unit, "slots")]);
}

fn ns_parent(name: &str) -> Parent {
    Parent::Unit(
        Key { kind: KeyKind::Namespace, parent: Parent::Root, name: ident(name), disc: None }.id(),
    )
}

fn class_move(from: &str, to: &str, name: &str) -> Rule {
    Rule {
        kind: KeyKind::Class,
        parent: ns_parent(from),
        name: ident(name),
        disc: None,
        to_parent: ns_parent(to),
        to_name: ident(name),
    }
}

const OUTER_ALIASES: &str = "template<int N> struct Box {};\n\
    template<class T> using R = Box<sizeof(T)>;\n\
    template<class T> using U = Box<alignof(T)>;\n\
    template<class T> using Outer = Box<sizeof(T)>;\n\
    template<class T> using Missing = Box<sizeof(typename T::Y)>;\n\
    R<int> r; U<int> u;";

fn with_outer_edges(targets: &[&str]) -> Image {
    inspect(
        OUTER_ALIASES,
        &RuleTable::empty(),
        true,
        Some(&|ast| {
            let alias = |name| {
                ast.decls
                    .ids()
                    .filter(|&d| ast.decls.get(d).kind() == DeclKind::TypeAliasTemplate)
                    .find(|&d| declaration_name(ast, d) == name)
                    .expect("declared alias template")
            };
            let template = alias("Outer");
            let refs = &ast.written_refs;
            let keys: Vec<_> = refs.subst_keys().collect();
            assert_eq!(keys.len(), 2);
            let (first, key) = keys[0];
            let args = key.args;
            let delegations: Vec<_> = targets
                .iter()
                .map(|&name| {
                    let target = keys
                        .iter()
                        .map(|(_, key)| *key)
                        .find(|k| declaration_name(ast, k.template) == name);
                    let edge = SubstDelegation {
                        kind: SubstKind::Alias,
                        template: target.map_or_else(|| alias(name), |k| k.template),
                        args,
                        extra: 0,
                    };
                    if name == "Missing" {
                        assert!(refs.subst_delegation_key(edge).is_none());
                        assert!(!refs.is_delegation_trivial(ast, edge));
                    } else {
                        let target = refs.subst_delegation_key(edge).expect("committed target");
                        assert_eq!(refs.subst_key(target).unaccounted(), Some(0));
                    }
                    edge
                })
                .collect();
            let root = refs.subst_root(first).to_vec();
            let refs = &mut ast.written_refs;
            let outer = refs
                .commit_subst_with_account(
                    SubstKind::Alias,
                    SubstOutcome::Substituted,
                    template,
                    args,
                    0,
                    &[],
                    &root,
                    SubstAccountCommit {
                        unaccounted: 0,
                        delegations: &delegations,
                        ..SubstAccountCommit::default()
                    },
                )
                .expect("new Outer key");
            assert_eq!(refs.subst_key(outer).unaccounted(), Some(0));
            assert_eq!(refs.subst_delegations(outer), delegations);
        }),
    )
}

#[test]
fn delegation_order_and_duplicates_are_ignored_but_the_target_is_hashed() {
    // Kiln's commit hook isolates the edges from the key's result. The two
    // live target aliases both produce Box<4>. Only the edge list is edited.
    let forward = with_outer_edges(&["R", "U"]);
    let permuted = with_outer_edges(&["U", "R", "R"]);
    let left = with_outer_edges(&["R"]);
    let right = with_outer_edges(&["U"]);
    for i in [&forward, &permuted, &left, &right] {
        i.assert_read("alias", 3, 0, 0);
    }
    assert_eq!(forward.count("edges.key.alias"), 2);
    assert_eq!(permuted.count("edges.key.alias"), 2);
    assert_eq!(left.count("edges.key.alias"), 1);
    assert_eq!(right.count("edges.key.alias"), 1);
    assert_verdict(&forward, &permuted, VerdictKind::Verified, &[]);
    assert_eq!(changes(&forward, &permuted), []);
    let unit = "bindings in alias Outer<int>";
    assert_verdict(&left, &right, VerdictKind::Mismatch, &[(FindingKind::DerivedChanged, unit)]);
    assert_eq!(changes(&left, &right), [(unit, "edges")]);
}

#[test]
fn edge_unlinked_refuses() {
    const UNIT: &str = "bindings in alias Outer<int>";
    let linked = with_outer_edges(&["R"]);
    let unlinked = with_outer_edges(&["Missing"]);
    linked.assert_read("alias", 3, 0, 0);
    assert_eq!(unlinked.facts, linked.facts);
    for i in [&linked, &unlinked] {
        assert_eq!(i.count("edges"), 1);
        assert_eq!(i.count("edges.trivial.alias"), 0);
    }
    assert_eq!(linked.count("edges.key.alias"), 1);
    assert_eq!(linked.count("edges.unlinked.alias"), 0);
    assert_eq!(linked.count("account_disagree"), 0);
    assert_eq!(unlinked.count("edges.key.alias"), 0);
    assert_eq!(unlinked.count("edges.unlinked.alias"), 1);
    assert_eq!(unlinked.count("account_disagree"), 1);
    assert_eq!(
        named_causes(&unlinked),
        [(UNIT, Cause::Unaccounted("substitution/delegation-unlinked"))]
    );
    for (i, tag) in [(&linked, 1), (&unlinked, 3)] {
        let (key, _) = i.output.names.iter().find(|(_, name)| name == UNIT).expect("Outer unit");
        assert!(i.sections[key]["edges"].starts_with(&[1, tag, SubstKind::Alias as u8]));
    }
    assert_eq!(changes(&linked, &unlinked), [(UNIT, "edges")]);
    assert_verdict(&linked, &linked, VerdictKind::Verified, &[]);
    assert_verdict(
        &unlinked,
        &unlinked,
        VerdictKind::Mismatch,
        &[(FindingKind::DerivedIndeterminate, UNIT)],
    );
}

#[test]
fn edge_trivial_is_not_a_key() {
    const SRC: &str = "namespace NS { struct S { struct X {}; }; }\n\
        template<class...> using void_t = void;\n\
        template<class T, class = void> struct Probe { static constexpr int selected = 0; };\n\
        template<class T> struct Probe<T, void_t<typename T::X>> { static constexpr int selected = 1; };\n\
        static_assert(Probe<NS::S>::selected == 1);";
    let audit = |ast: &mut Ast| {
        let refs = &ast.written_refs;
        let [(id, key)] = refs.subst_keys().collect::<Vec<_>>()[..] else {
            panic!("expected exactly one committed key");
        };
        assert_eq!(key.kind, SubstKind::PartialMatch);
        let [edge] = refs.subst_delegations(id) else {
            panic!("expected exactly one delegation");
        };
        assert_eq!(edge.kind, SubstKind::Alias);
        assert_eq!(declaration_name(ast, edge.template), "void_t");
        assert!(refs.subst_delegation_key(*edge).is_none());
        assert!(refs.is_delegation_trivial(ast, *edge));
    };
    let pre = inspect(&SRC.replace("NS", "n"), &RuleTable::empty(), true, Some(&audit));
    let (moved, _) = rules();
    let post = inspect(&SRC.replace("NS", "m"), &moved, true, Some(&audit));
    for i in [&pre, &post] {
        assert_eq!(i.output.causes, []);
        assert_eq!(i.count("keys.partial_match"), 1);
        assert_eq!(i.count("units.partial_match"), 1);
        assert_eq!(i.count("keys.alias"), 0);
        assert_eq!(i.count("units.alias"), 0);
        assert_eq!(i.count("edges"), 1);
        assert_eq!(i.count("edges.trivial.alias"), 1);
        assert_eq!(i.count("edges.key.alias"), 0);
        assert_eq!(i.count("edges.unlinked.alias"), 0);
        let sections = i.sections.values().next().expect("the sole match unit trace");
        assert!(sections["edges"].starts_with(&[1, 2, SubstKind::Alias as u8]));
    }
    assert_verdict(&pre, &post, VerdictKind::Verified, &[]);
    assert_eq!(changes(&pre, &post), []);
}

// Pinned Kiln records six owner-wide begin/end selections, one pair per
// specialization, and since Kiln WP-4786 one more pair on the dependent
// pattern, but does not attach those tokenless selections to the
// corresponding keys.
const RANGE_HEAD: &str = "struct B {};
    namespace n1 {
        struct A : B {}; struct D : B {};
        inline constexpr int seq[] = {1};
        constexpr const int *begin(B) { return seq; }
        constexpr const int *end(B) { return seq + 1; }
    }
    namespace n2 {
        struct C : B {};
        inline constexpr int seq[] = {1};
        constexpr const int *begin(B) { return seq; }
        constexpr const int *end(B) { return seq + 1; }
    }
    ";
const RANGE_EXPR: &str = "[] { for (auto v : T{}) return v; return 0; }()";
const RANGE_DEFAULT: &str = "template<class T, int N = RANGE>
    struct X { static constexpr int value = N; };
    X<n1::A> x;
    X<n1::D> y;
    X<n2::C> z;";
const RANGE_SAT: &str = "template<class T> concept S = (RANGE == 1);
    static_assert(S<n1::D>);
    static_assert(S<n1::A>);
    static_assert(S<n2::C>);";

#[test]
fn implicit_range_targets_refuse_in_both_default_and_satisfaction_roots() {
    for (body, key, rows, root, parameter, word, unit, operands) in [
        (
            RANGE_DEFAULT,
            SubstKind::DefaultArg,
            1,
            RootTag::Args,
            Some("N"),
            "default_arg",
            "bindings in default argument 2 of X for ",
            Some("X::<operands>"),
        ),
        (
            RANGE_SAT,
            SubstKind::Satisfaction,
            2,
            RootTag::Expr,
            None,
            "satisfaction",
            "bindings in the satisfaction of S",
            None,
        ),
    ] {
        let source = format!("{RANGE_HEAD}{body}").replace("RANGE", RANGE_EXPR);
        let wrong = source
            .replace("struct A : B {}; ", "")
            .replace("struct C : B {};", "struct A : B {}; struct C : B {};")
            .replace("n1::A", "n2::A");
        let namespace = Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: ident("m1"),
            disc: None,
            to_parent: Parent::Root,
            to_name: ident("n1"),
        };
        let [pre, control, wrong] = [
            image(&source, &RuleTable::empty(), false),
            image(
                &source.replace("n1", "m1"),
                &RuleTable::new(vec![namespace]).expect("namespace rule"),
                false,
            ),
            image(
                &wrong,
                &RuleTable::new(vec![class_move("n2", "n1", "A")]).expect("move A"),
                false,
            ),
        ];
        let names = ["n1::A", "n1::D", "n2::C"].map(|arg| format!("{unit}<{arg}>"));
        let mut expected_findings: Vec<_> =
            names.iter().map(|name| (FindingKind::DerivedIndeterminate, name.clone())).collect();
        expected_findings
            .extend(operands.map(|name| (FindingKind::DerivedIndeterminate, name.to_owned())));
        expected_findings.sort_unstable();
        for (i, args) in [
            (&pre, ["n1::A", "n1::D", "n2::C"]),
            (&control, ["m1::A", "m1::D", "n2::C"]),
            (&wrong, ["n2::A", "n1::D", "n2::C"]),
        ] {
            // One `begin` and one `end` selection per specialization, and
            // since Kiln WP-4786 one more of each on the dependent pattern.
            assert_eq!(i.range_rows, [4, 4]);
            assert_eq!(i.range_pattern_rows, [1, 1]);
            // WP-4635 counts callable constant evaluation in the account.
            let mut expected = fact(key, parameter, rows, SubstOutcome::Substituted, &[root]);
            expected.account = Some(1);
            assert_eq!(i.facts, vec![expected; 3]);
            assert_eq!(i.count(&format!("keys.{word}")), 3);
            assert_eq!(i.count(&format!("units.{word}")), 3);
            assert_eq!(i.count("rows"), (3 * rows) as u64);
            let actual = named_causes(i);
            let names = args.map(|arg| format!("{unit}<{arg}>"));
            let mut expected: Vec<_> =
                names.iter().map(|name| (name.as_str(), Cause::UndeclaredLocal)).collect();
            expected
                .extend(operands.map(|name| (name, Cause::Unsupported("operands/unwalked-local"))));
            expected.sort_unstable_by_key(|&(name, _)| name);
            assert_eq!(actual, expected);
        }
        for i in [&control, &wrong] {
            let (kind, mut findings) = compare(&pre, i);
            findings.sort_unstable();
            assert_eq!((kind, &findings), (VerdictKind::Mismatch, &expected_findings));
        }
    }
}

/// WP-4651 supplies a key when the default's lookups settle under a
/// dependent prior argument. The dependent and concrete moves both verify.
#[test]
fn settled_default_lookups_are_keyed_with_dependent_prior_arguments() {
    const SELECT: &str = "struct List { static constexpr unsigned size = 4; };
        template<unsigned N, class L, bool Enabled = (N <= L::size)> struct Select {};
        template<unsigned N> struct Uses : Select<PRIOR, List> {};";
    const INVOCABLE: &str = "template<class T> struct Flag;
        template<> struct Flag<void> { static constexpr bool value = true; };
        template<class A, class R, bool Enabled = Flag<R>::value> struct Impl {};
        template<class A> struct Uses : Impl<PRIOR, void> {};";
    let (moved, _) = rules();
    for (source, dependent, concrete, dependent_rows) in
        [(SELECT, "N", "1", 2), (INVOCABLE, "A", "int", 1)]
    {
        for prior in [dependent, concrete] {
            let source = source.replace("PRIOR", prior);
            let pre = image(&format!("namespace n {{ {source} }}"), &RuleTable::empty(), true);
            let control = image(&format!("namespace m {{ {source} }}"), &moved, true);
            for i in [&pre, &control] {
                assert_eq!(i.count("unkeyed.default_arg"), 0);
                assert_eq!(i.count("keys.default_arg"), 1);
                if prior == dependent {
                    assert_eq!(
                        i.facts,
                        [fact(
                            SubstKind::DefaultArg,
                            Some("Enabled"),
                            dependent_rows,
                            SubstOutcome::Substituted,
                            &[RootTag::Args]
                        )]
                    );
                }
            }
            assert_verdict(&pre, &control, VerdictKind::Verified, &[]);
            assert_eq!(changes(&pre, &control), []);
        }
    }
}

/// The libstdc++ `__match_cv_qualifiers` shape from the LLVM sample.
/// WP-4696 accounts for the inherited pure trait initializer.
#[test]
fn default_trait_value_accounts_for_the_inherited_initializer() {
    const BODY: &str = "
        template<bool B> struct Constant { static constexpr bool value = B; };
        template<class T> struct IsConst : Constant<false> {};
        template<class T> struct IsConst<const T> : Constant<true> {};
        template<class T, bool B = DEFAULT> struct Qualifier { static constexpr bool flag = B; };
        static_assert(Qualifier<const int>::flag);";
    let (moved, _) = rules();
    let inherited = BODY.replace("DEFAULT", "IsConst<T>::value");
    let pre = image(&format!("namespace n {{ {inherited} }}"), &RuleTable::empty(), false);
    let post = image(&format!("namespace m {{ {inherited} }}"), &moved, false);
    let expected =
        fact(SubstKind::DefaultArg, Some("B"), 1, SubstOutcome::Substituted, &[RootTag::Args]);
    for draft in [&pre, &post] {
        assert_eq!(
            draft.facts,
            [
                fact(SubstKind::PartialMatch, None, 0, SubstOutcome::Substituted, &[RootTag::Args]),
                expected.clone(),
            ]
        );
        assert_eq!(draft.count("unkeyed.default_arg"), 0);
        assert!(named_causes(draft).is_empty(), "{:?}", named_causes(draft));
    }
    assert_verdict(&pre, &post, VerdictKind::Verified, &[]);
    let rebound = inherited.replace(
        "template<class T> struct IsConst<const T> : Constant<true> {};",
        "struct Alternative { static constexpr bool value = true; };
        template<class T> struct IsConst<const T> : Alternative {};",
    );
    let wrong = image(&format!("namespace m {{ {rebound} }}"), &moved, false);
    let (verdict, findings) = compare(&pre, &wrong);
    assert_eq!(verdict, VerdictKind::Mismatch, "{findings:?}");
    assert!(
        findings.contains(&(
            FindingKind::DerivedChanged,
            "bindings in default argument 2 of n::Qualifier for <const int>".to_owned(),
        )),
        "{findings:?}"
    );

    let literal = BODY.replace("DEFAULT", "true");
    let pre = image(&format!("namespace n {{ {literal} }}"), &RuleTable::empty(), false);
    let post = image(&format!("namespace m {{ {literal} }}"), &moved, false);
    assert_eq!((pre.count("keys.default_arg"), post.count("keys.default_arg")), (0, 0));
    assert_verdict(&pre, &post, VerdictKind::Verified, &[]);
}

/// WP-4651 keys the settled `B::n` lookup; WP-4696 completes its account.
/// A still-dependent `A::n` keeps the unkeyed mark.
#[test]
fn member_alias_defaults_distinguish_complete_key_and_unkeyed_occurrence() {
    const PREFIX: &str = "template<int V> struct Ratio { static constexpr int n = V; };
        template<class Period> struct Duration {
          template<class A, class B, int V = DEFAULT> using Divide = Ratio<V>;";
    const MEMBER: &str = "template<class Other> using Harmonic = Divide<Other, Period>;
        }; Duration<Ratio<2>> instance;";
    let settled = format!("{}{MEMBER}", PREFIX.replace("DEFAULT", "B::n"));
    let settled = image(&settled, &RuleTable::empty(), false);
    let mut expected =
        fact(SubstKind::DefaultArg, Some("V"), 1, SubstOutcome::Substituted, &[RootTag::Args]);
    assert_eq!(settled.facts, [expected.clone()]);
    assert_eq!(settled.count("keys.default_arg"), 1);
    assert_eq!(settled.count("unkeyed.default_arg"), 0);
    assert!(named_causes(&settled).is_empty());
    assert_verdict(&settled, &settled, VerdictKind::Verified, &[]);

    let deferred = format!("{}{MEMBER}", PREFIX.replace("DEFAULT", "A::n + B::n"));
    let deferred = image(&deferred, &RuleTable::empty(), false);
    assert_eq!(deferred.count("keys.default_arg"), 0);
    assert_eq!(deferred.count("unkeyed.default_arg"), 1);
    assert_only_unkeyed_default(&deferred);

    let concrete = |default| {
        format!(
            "{}}}; using Concrete = Duration<Ratio<2>>::Divide<Ratio<1>, Ratio<2>>;",
            PREFIX.replace("DEFAULT", default),
        )
    };
    // Both lookups settle; WP-4696 accounts for their pure initializers.
    let complete_args = image(&concrete("A::n + B::n"), &RuleTable::empty(), false);
    expected.rows = 3;
    assert_eq!(
        complete_args.facts,
        [expected, fact(SubstKind::Alias, None, 0, SubstOutcome::Substituted, &[RootTag::Type]),]
    );
    assert_eq!(complete_args.count("keys.default_arg"), 1);
    assert_eq!(complete_args.count("unkeyed.default_arg"), 0);
    assert!(named_causes(&complete_args).is_empty());
    assert_verdict(&complete_args, &complete_args, VerdictKind::Verified, &[]);

    let literal = image(&concrete("3"), &RuleTable::empty(), false);
    assert_eq!(literal.count("unkeyed.default_arg"), 0);
    assert_eq!(literal.count("keys.default_arg"), 0);
    assert_verdict(&literal, &literal, VerdictKind::Verified, &[]);
}

fn assert_only_unkeyed_default(image: &Image) {
    const UNIT: &str = "<substitution unkeyed default_arg>";
    assert_eq!(named_causes(image), [(UNIT, Cause::Unaccounted("substitution/unkeyed"))]);
    assert_verdict(
        image,
        image,
        VerdictKind::Mismatch,
        &[(FindingKind::DerivedIndeterminate, UNIT)],
    );
}

/// A trivial `NttpType` delegation records its parameter position, as for
/// `DefaultArg` (`spec/digest.md` §2.5, "Delegations" and the `NttpType`
/// paragraph). `S<T, 0, 1>` substitutes the parameter types `T` of `V` and
/// `W` at the prior arguments `<int>` and `<int, 0>`. Neither is a
/// non-trivial dependent type (Kiln §18.14.1), so no `NttpType` key
/// commits and both of the alias key's delegations are trivial (Kiln
/// `is_delegation_trivial`). Each edge is tag 2, the kind, the template
/// and the parameter's index. The two edges differ only by that index, so
/// both survive deduplication.
#[test]
fn trivial_nttp_type_edge_records_the_parameter_position() {
    const SRC: &str = "template<class T, T V, T W> struct S {};
        template<class T> using A = S<T, 0, 1>;
        A<int> a;";
    let audit = |ast: &mut Ast| {
        let refs = &ast.written_refs;
        let [(id, key)] = refs.subst_keys().collect::<Vec<_>>()[..] else {
            panic!("expected exactly one committed key");
        };
        assert_eq!(key.kind, SubstKind::Alias);
        let mut parameters: Vec<_> = refs
            .subst_delegations(id)
            .iter()
            .map(|edge| {
                assert_eq!(edge.kind, SubstKind::NttpType);
                assert_eq!(declaration_name(ast, edge.template), "S");
                assert!(refs.subst_delegation_key(*edge).is_none());
                assert!(refs.is_delegation_trivial(ast, *edge));
                declaration_name(ast, edge.parameter().expect("a parameter"))
            })
            .collect();
        parameters.sort_unstable();
        assert_eq!(parameters, ["V", "W"]);
    };
    let image = inspect(SRC, &RuleTable::empty(), true, Some(&audit));
    image.assert_read("alias", 1, 0, 0);
    assert_eq!(image.count("edges"), 2);
    assert_eq!(image.count("edges.trivial.nttp_type"), 2);
    assert_eq!(image.count("edges.key.nttp_type"), 0);
    assert_eq!(image.count("edges.unlinked.nttp_type"), 0);
    assert_eq!(image.count("account_disagree"), 0);
    let sections = image.sections.values().next().expect("the sole alias unit trace");
    let edges = &sections["edges"];
    assert_eq!(edges[0], 2, "deduplicated edge count: {edges:?}");
    let (first, second) = edges[1..].split_at((edges.len() - 1) / 2);
    let kind = SubstKind::NttpType as u8;
    for (edge, index) in [(first, 1), (second, 2)] {
        assert_eq!(edge[..2], [2, kind], "tag and kind: {edges:?}");
        assert_eq!(edge.last(), Some(&index), "parameter index: {edges:?}");
    }
    assert_eq!(first[..first.len() - 1], second[..second.len() - 1], "{edges:?}");
    assert_verdict(&image, &image, VerdictKind::Verified, &[]);
}

/// Kiln WP-4996's R1 shape (`has_FormatProvider`): a static data member
/// whose initializer is `sizeof` of a call that probes a member's address.
/// `Sig` names `T::X`, which binds `NS::S`'s own `X` and, with it renamed
/// away, the inherited `Base::X`.
const VAR_INIT: &str = "struct OutStream {}; struct StrView {};
    template <class T, T> struct SameType;
    template <class T> struct format_provider;
    template <> struct format_provider<NS::S> {
        static void format(const NS::S::MEMBER &, OutStream &, StrView);
    };
    template <class T> class has_fp {
    public:
        typedef void (*Sig)(const typename T::X &, OutStream &, StrView);
        template <class U> static char test(SameType<Sig, &U::format> *);
        template <class U> static double test(...);
        static bool const value = (sizeof(test<format_provider<T>>(0)) == 1);
    };
    constexpr bool b = has_fp<NS::S>::value;";

/// Kiln WP-4996's R2 shape (`std::__call_is_nothrow`): a `constexpr`
/// function whose body is `noexcept` of a call of a fixed functor.
const CONSTEXPR_BODY: &str = "template <class T> T &&declval() noexcept;
    template <class Fn, class... Args> constexpr bool call_is_nt() {
        return noexcept(declval<Fn>()(declval<Args>()...));
    }
    namespace NS { struct F { unsigned long operator()(int) const noexcept; }; }
    constexpr bool b = call_is_nt<const NS::F &, const int &>();";

/// The traced sections of the unit named `unit` that differ between `pre`
/// and `post` (the unit sets themselves may differ).
fn unit_changes(pre: &Image, post: &Image, unit: &str) -> Vec<&'static str> {
    let key = pre.output.names.iter().find(|(_, n)| n == unit).expect("unit in pre").0;
    let (a, b) = (&pre.sections[&key], &post.sections[&key]);
    a.iter().filter(|&(section, bytes)| bytes != &b[section]).map(|(&section, _)| section).collect()
}

/// Kiln WP-4996 keys a static data member's dependent initializer
/// (`SubstKind::VarInit`, Kiln §18.14.11): one `Substituted` key with an
/// empty root, its rows the initializer's lookups. The digest reads it as
/// a substitution unit (`spec/digest.md` §2.5). Moving the namespace
/// verifies; with `n::S::X` renamed away, `Sig` binds the inherited
/// `Base::X`, the probe's deduction fails, and the unit's rows and edges
/// carry it.
#[test]
fn var_init_compares_its_binding() {
    const UNIT: &str = "bindings in the initializer of has_fp::value<n::S>";
    let (moved, renamed) = rules();
    let source = format!("{HEAD}{VAR_INIT}");
    let pre = image(&source.replace("NS", "n").replace("MEMBER", "X"), &RuleTable::empty(), true);
    let control = image(&source.replace("NS", "m").replace("MEMBER", "X"), &moved, true);
    let wrong = image(&source.replace("NS", "n").replace("MEMBER", "h"), &renamed, true);
    for i in [&pre, &control] {
        assert_eq!(i.facts, [fact(SubstKind::VarInit, None, 1, SubstOutcome::Substituted, &[])]);
        assert_eq!(i.count("unread.var_init"), 0);
        i.assert_read("var_init", 1, 1, 1);
    }
    assert_verdict(&pre, &control, VerdictKind::Verified, &[]);
    assert_eq!(
        wrong.facts,
        [
            fact(SubstKind::Deduction, None, 2, SubstOutcome::Failed, &[]),
            fact(SubstKind::VarInit, None, 1, SubstOutcome::Substituted, &[]),
        ]
    );
    assert_eq!(wrong.output.causes, [], "unexpected indeterminate cause");
    let (kind, findings) = compare(&pre, &wrong);
    assert_eq!(kind, VerdictKind::Mismatch);
    assert!(
        findings.iter().any(|(k, n)| *k == FindingKind::DerivedChanged && n == UNIT),
        "{findings:?}"
    );
    assert_eq!(unit_changes(&pre, &wrong, UNIT), ["edges", "rows"]);
}

/// Kiln WP-4996 keys a dependent `constexpr` body instantiated for
/// constant evaluation (`SubstKind::ConstexprBody`): one `Substituted` key
/// with an empty root, its rows the body's lookups (`declval` twice and the
/// functor's `operator()`). The digest reads it; moving the namespace that
/// holds the functor verifies.
#[test]
fn constexpr_body_is_read_and_follows_a_move() {
    const UNIT: &str = "bindings in the constant-evaluated body of \
        template <class, class...> bool call_is_nt()<const n::F &, const int &>";
    let (moved, _) = rules();
    let pre = image(&CONSTEXPR_BODY.replace("NS", "n"), &RuleTable::empty(), true);
    let control = image(&CONSTEXPR_BODY.replace("NS", "m"), &moved, true);
    for i in [&pre, &control] {
        assert_eq!(
            i.facts,
            [fact(SubstKind::ConstexprBody, None, 3, SubstOutcome::Substituted, &[])]
        );
        assert_eq!(i.count("unread.constexpr_body"), 0);
        i.assert_read("constexpr_body", 1, 3, 1);
    }
    assert!(pre.output.names.iter().any(|(_, n)| n == UNIT), "{:?}", pre.output.names);
    assert_verdict(&pre, &control, VerdictKind::Verified, &[]);
    assert_eq!(changes(&pre, &control), []);
}

/// A `VarInit` or `ConstexprBody` root is empty (Kiln §18.14.11): what the
/// initializer or the body bound is in the rows and delegations alone. A
/// key with any root slot refuses its unit (`substitution/root-tag`); the
/// same key with an empty root is read. The injected key copies Kiln's
/// key, rows and account onto another template of the fixture
/// (`format_provider`, `declval`), so that it has a unit of its own.
#[test]
fn var_init_and_constexpr_body_roots_are_empty() {
    let rules = RuleTable::empty();
    let kinds = [
        (
            VAR_INIT,
            SubstKind::VarInit,
            "var_init",
            "format_provider",
            "bindings in the initializer of ",
        ),
        (
            CONSTEXPR_BODY,
            SubstKind::ConstexprBody,
            "constexpr_body",
            "declval",
            "bindings in the constant-evaluated body of ",
        ),
    ];
    for (body, kind, word, other, prefix) in kinds {
        let src = format!("{HEAD}{body}").replace("NS", "n").replace("MEMBER", "X");
        let root_tag = Cause::Unaccounted("substitution/root-tag");
        let slots: [(&[RootSlot], Option<Cause>); 3] = [
            (&[], None),
            (&[RootSlot::NOT_REACHED], Some(root_tag)),
            (&[RootSlot::FAILED, RootSlot::FAILED], Some(root_tag)),
        ];
        for (root, cause) in slots {
            let injected = inspect(
                &src,
                &rules,
                false,
                Some(&|ast| {
                    let d = ast
                        .decls
                        .ids()
                        .find(|&d| {
                            matches!(
                                ast.decls.get(d).kind(),
                                DeclKind::ClassTemplate | DeclKind::FunctionTemplate
                            ) && declaration_name(ast, d) == other
                        })
                        .expect("the other template");
                    let refs = &mut ast.written_refs;
                    let (id, key) =
                        refs.subst_keys().find(|(_, k)| k.kind == kind).expect("Kiln's key");
                    assert!(refs.subst_root(id).is_empty(), "Kiln's root is empty");
                    let rows = refs.subst_rows(id).to_vec();
                    refs.commit_subst_with_account(
                        kind,
                        SubstOutcome::Substituted,
                        d,
                        key.args,
                        0,
                        &rows,
                        root,
                        SubstAccountCommit { unaccounted: 0, ..SubstAccountCommit::default() },
                    )
                    .expect("new record");
                }),
            );
            assert_eq!(injected.count(&format!("keys.{word}")), 2);
            assert_eq!(injected.count(&format!("units.{word}")), 2);
            let causes = named_causes(&injected);
            match cause {
                None => assert!(causes.is_empty(), "{causes:?}"),
                Some(cause) => {
                    assert_eq!(causes.len(), 1, "{causes:?}");
                    let (name, actual) = causes[0];
                    assert!(name.starts_with(prefix) && name.contains(other), "{name}");
                    assert_eq!(actual, cause);
                }
            }
        }
    }
}
