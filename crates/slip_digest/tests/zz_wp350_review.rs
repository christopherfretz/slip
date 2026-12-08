//! Review probes for WP-350 (stage 2 of the verified-by-outcome tier): a
//! spec-row miss Kiln frames as a discarded substitution is waived on its
//! operand unit. These attack whether a pair the waiver touches can hide a
//! behaviour change.

#![allow(clippy::too_many_lines, reason = "review probes")]

use slip_digest::{Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::ByOutcome;
use slip_verify::compare::{Exemptions, compare_groups};
use slip_verify::outcome::{Image, KeyFacts, Refused, by_outcome};

fn digest_cpp(src: &str, rules: &RuleTable) -> Output {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let mut out = None;
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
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
        out = Some(digest(&input, &opts));
    })
    .expect("snippet parses");
    out.expect("digest produced")
}

fn key_facts(out: &Output) -> Vec<KeyFacts> {
    out.all_causes
        .iter()
        .zip(&out.outcome_keys)
        .map(|((key, causes), o)| KeyFacts {
            key: *key,
            kinds: o.kinds.clone(),
            causes: causes.iter().map(ToString::to_string).collect(),
            subst_kind: o.subst_kind.to_owned(),
            template: o.template.clone(),
        })
        .collect()
}

/// Step 5 over a pre and a post source, the post digested under `rules`.
/// Returns the number of findings and the tier's answer.
fn tier(pre_src: &str, post_src: &str, rules: &RuleTable) -> (usize, Result<ByOutcome, Refused>) {
    let pre = digest_cpp(pre_src, &RuleTable::empty());
    let post = digest_cpp(post_src, rules);
    let pre_groups: Vec<&Group> = pre.digests.groups.iter().collect();
    let post_groups: Vec<&Group> = post.digests.groups.iter().collect();
    let cmp = compare_groups(&pre_groups, &post_groups, &Exemptions::default())
        .expect("comparable digests");
    let (pre_keys, post_keys) = (key_facts(&pre), key_facts(&post));
    eprintln!("pre causes: {:?}", pre_keys.iter().map(|k| (&k.causes, &k.subst_kind)).collect::<Vec<_>>());
    eprintln!("post causes: {:?}", post_keys.iter().map(|k| (&k.causes, &k.subst_kind)).collect::<Vec<_>>());
    eprintln!("findings: {:?}", cmp.findings.iter().map(|f| f.kind).collect::<Vec<_>>());
    let pre_image = Image { keys: &pre_keys, groups: &pre_groups, counters: &pre.counters };
    let post_image = Image { keys: &post_keys, groups: &post_groups, counters: &post.counters };
    let n = cmp.findings.len();
    (n, by_outcome(&cmp.findings, &pre_image, &post_image, cmp.accepted.len()))
}

/// Rename field `m::Agg::<post>` (post image) back to `<pre>`.
fn rename_field(post_member: &str, pre_member: &str) -> RuleTable {
    let ns = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"m".to_vec()),
        disc: None,
    }
    .id();
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns),
        name: Name::Identifier(b"Agg".to_vec()),
        disc: None,
    }
    .id();
    let rule = Rule {
        parent: Parent::Unit(cls),
        kind: KeyKind::Field,
        name: Name::Identifier(post_member.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(cls),
        to_name: Name::Identifier(pre_member.as_bytes().to_vec()),
    };
    RuleTable::new(vec![rule]).expect("valid rule table")
}

const TAIL: &str = "\
template <class...> using void_t = void;
template <class T, class = void> struct PDepAgg { static constexpr int v = 0; };
template <class T> struct PDepAgg<T, void_t<decltype(T{.DESIG = 1})>> { static constexpr int v = 1; };
int r1 = PDepAgg<m::Agg>::v;
int r2 = PDepAgg<int>::v;
";

fn src(field: &str, desig: &str) -> String {
    format!("namespace m {{ struct Agg {{ int {field}; }}; }}\n{}", TAIL.replace("DESIG", desig))
}

/// WA attack: the rename moves the field but leaves the designator in the
/// partial specialisation's SFINAE check. In the post image the partial
/// specialisation's substitution for `m::Agg` fails (discarded), so
/// `PDepAgg<m::Agg>` picks the primary template and `r1` goes 1 -> 0. The
/// observer must not be `verified-by-outcome`.
#[test]
fn zz_wp350_discarded_frame_that_flips_the_selection_is_refused() {
    let pre = src("a", "a");
    let post = src("b", "a");
    let (n, got) = tier(&pre, &post, &rename_field("b", "a"));
    eprintln!("findings {n}: {got:?}");
    assert!(n > 0, "the comparison must find the flipped selection");
    assert!(got.is_err(), "WRONG: tier waived a pair whose selection flipped: {got:?}");
}

/// Same, the other way: the pre image's check fails for `m::Agg` (a
/// designator naming no field) and the post's succeeds.
#[test]
fn zz_wp350_discarded_frame_in_pre_only_is_refused() {
    let pre = src("a", "b");
    let post = src("b", "b");
    let (n, got) = tier(&pre, &post, &rename_field("b", "a"));
    eprintln!("findings {n}: {got:?}");
    assert!(n > 0, "the comparison must find the flipped selection");
    assert!(got.is_err(), "WRONG: tier waived a pair whose selection flipped: {got:?}");
}

/// Control: a correct rename (field and designator both moved). Records
/// what the tier says; the selection is the same on both sides.
#[test]
fn zz_wp350_control_correct_rename() {
    let pre = src("a", "a");
    let post = src("b", "b");
    let (n, got) = tier(&pre, &post, &rename_field("b", "a"));
    eprintln!("control findings {n}: {got:?}");
}

/// Coordinator attack (1): a miss Kiln frames as a real instantiation
/// (Kiln's own `CD<n::S>` reproducer), with a different partial
/// specialisation picked pre vs post inside that instantiation.
#[test]
fn zz_wp350_instantiation_frame_with_a_different_pick_is_refused() {
    let src = |p: &str| {
        format!(
            "struct Base {{ struct X {{ int m; }}; }};
namespace n {{ struct S : Base {{ struct X {{ int m; }}; using P = {p}; }}; }}
template <class T> struct Pick {{ static constexpr int n = 1; }};
template <class T> struct Pick<T*> {{ static constexpr int n = 2; }};
template <class T> struct CD {{ void (*(*cb)(int (*q[sizeof(typename T::X) * Pick<typename T::P>::n])(int)))(typename T::X); }};
CD<n::S> x;
"
        )
    };
    let (n, got) = tier(&src("int"), &src("int*"), &RuleTable::empty());
    eprintln!("findings {n}: {got:?}");
    assert!(n > 0);
    assert!(got.is_err(), "WRONG: tier waived a real-instantiation miss: {got:?}");
}

/// Coordinator attack (1), same source both sides: the gate refuses at R2.
#[test]
fn zz_wp350_instantiation_frame_same_pair_refused_at_r2() {
    let src = "struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; using P = int*; }; }
template <class T> struct Pick { static constexpr int n = 1; };
template <class T> struct Pick<T*> { static constexpr int n = 2; };
template <class T> struct CD { void (*(*cb)(int (*q[sizeof(typename T::X) * Pick<typename T::P>::n])(int)))(typename T::X); };
CD<n::S> x;
";
    let (n, got) = tier(src, src, &RuleTable::empty());
    eprintln!("findings {n}: {got:?}");
    assert!(n > 0, "Kiln still misses a row here");
    assert_eq!(got.map_err(|r| r.rule()).err(), Some("r2"));
}
