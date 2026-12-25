//! WP-299. A failed deduction attempt whose own account Kiln leaves
//! incomplete (`substitution/unaccounted`), in one image only: the walk
//! gives its unit both flags (indeterminate, bit 0; a failed attempt,
//! bit 3) and an attempt feed for its key, so the comparison decides it
//! through the selection it fed (`spec/verify.md` §4 step 3) and step 5's
//! R4 waives it when the decision holds. The images are the wrong-image
//! fixtures `wp299/a1-indeterminate-candidate-left` and
//! `wp299/w1-indeterminate-callee-changed`.

use super::*;
use slip_model::digests::Unit;
use slip_model::verdict::FindingKind;
use slip_verify::compare::{RelaxedContext, compare_groups_full};
use slip_verify::outcome::{Image, KeyFacts, Refused, by_outcome, not_waived};

/// The traits, a message whose member's base-clause Kiln leaves
/// unaccounted (as libstdc++'s `std::unique_ptr` member does), and
/// `outer::operator<<`, constrained on its stream deriving from
/// `outer::raw_ostream`: `__is_base_of` reads the message.
const HEAD: &str = "
namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T> constexpr bool is_reference_v = false;
template <class T> constexpr bool is_reference_v<T &> = true;
template <class B, class D> constexpr bool is_base_of_v = __is_base_of(B, D);
template <class T> struct del {
  constexpr del() noexcept = default;
  template <class U, class = typename enable_if<__is_convertible(U *, T *)>::type>
  del(const del<U> &) noexcept {}
};
template <class T> struct nothrow_dc : constant<bool, __is_nothrow_constructible(T)> {};
}
namespace lib {
struct message {
  int n = 0;
  message &operator<<(long v) { n += static_cast<int>(v); return *this; }
  kit::nothrow_dc<kit::del<int>> traits;
};
}
namespace outer {
struct raw_ostream {};
template <class OS, class T>
kit::enable_if_t<!kit::is_reference_v<OS> && kit::is_base_of_v<raw_ostream, OS>, OS &&>
operator<<(OS &&os, const T &) { return static_cast<OS &&>(os); }
";

/// The wrong image's non-template operator, which wins by promotion
/// while `use` is in `outer`.
const WINNER: &str =
    "inline lib::message &operator<<(lib::message &&m, int v) { m.n += 2 * v; return m; }\n";

const USE: &str = "int use(short v) { return (lib::message() << v).n; }\n";

/// `use` in `outer::legacy` (pre) or in `acme` (post), with `extra`
/// after the template.
fn image(post: bool, extra: &str) -> String {
    if post {
        format!("{HEAD}{extra}}}\nnamespace acme {{\n{USE}}}\n")
    } else {
        format!("{HEAD}{extra}namespace legacy {{\n{USE}}}\n}}\n")
    }
}

/// `acme` (post) is `outer::legacy` (pre).
fn relocate_outer() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("acme"),
        disc: None,
        to_parent: Parent::Unit(ns_key("outer")),
        to_name: ident("legacy"),
    }])
    .expect("valid rule table")
}

fn key_facts(out: &Output) -> Vec<KeyFacts> {
    out.all_causes
        .iter()
        .zip(&out.outcome_keys)
        .map(|((key, causes), o)| KeyFacts {
            key: *key,
            pending_defaults: o.pending_defaults.clone(),
            kinds: o.kinds.clone(),
            causes: causes.iter().map(ToString::to_string).collect(),
            subst_kind: o.subst_kind.to_owned(),
            template: o.template.clone(),
            choices: o.choices.clone(),
        })
        .collect()
}

/// The key of the one unit whose name starts with `prefix` and holds `part`.
fn key_of(o: &Output, prefix: &str, part: &str) -> Digest {
    let keys: Vec<Digest> = o
        .names
        .iter()
        .filter(|(_, n)| n.starts_with(prefix) && n.contains(part))
        .map(|(k, _)| *k)
        .collect();
    let [k] = keys.as_slice() else { panic!("no one unit {prefix}…{part}: {:?}", o.names) };
    *k
}

fn units_of(o: &Output, key: Digest) -> Vec<Unit> {
    o.digests
        .groups
        .iter()
        .flat_map(|g| g.units.iter().flatten())
        .filter(|u| u.key == key)
        .copied()
        .collect()
}

/// Both images walked, the comparison under a namespace rule, and the
/// tier over every group.
struct Pair {
    pre: Output,
    post: Output,
    attempt: Digest,
}

fn walk(extra: &str) -> Pair {
    let (pre, _) =
        inspect_std(&image(false, extra), "c++17", &RuleTable::empty(), &Extra::default(), |_| ());
    let (post, _) =
        inspect_std(&image(true, extra), "c++17", &relocate_outer(), &Extra::default(), |_| ());
    let attempt = key_of(&pre, "bindings in deduction of ", "outer::operator<<(");
    Pair { pre, post, attempt }
}

impl Pair {
    fn compare(&self) -> slip_verify::compare::Comparison {
        let (pg, qg) = (
            self.pre.digests.groups.iter().collect::<Vec<_>>(),
            self.post.digests.groups.iter().collect::<Vec<_>>(),
        );
        let cx = RelaxedContext {
            sites: [&[], &[]],
            pre: &self.pre.relaxed,
            post: &self.post.relaxed,
            pre_alternates: &[],
            has_namespace_rule: true,
            namespace_rule_used: true,
            closed_world: None,
            claim_holds: &|_| false,
            pre_attempts: &self.pre.attempts,
            post_attempts: &self.post.attempts,
        };
        compare_groups_full(&pg, &qg, &[], &Exemptions::default(), Some(&cx)).expect("comparison")
    }

    fn tier(
        &self,
        c: &slip_verify::compare::Comparison,
        attempts: &[Digest],
    ) -> (Result<slip_model::verdict::ByOutcome, Refused>, Vec<slip_model::verdict::NotWaived>)
    {
        let (pg, qg) = (
            self.pre.digests.groups.iter().collect::<Vec<_>>(),
            self.post.digests.groups.iter().collect::<Vec<_>>(),
        );
        let (pk, qk) = (key_facts(&self.pre), key_facts(&self.post));
        let pre = Image { keys: &pk, groups: &pg, counters: &self.pre.counters };
        let post = Image { keys: &qk, groups: &qg, counters: &self.post.counters };
        (
            by_outcome(&c.findings, &pre, &post, c.accepted.len(), attempts),
            not_waived(&c.findings, &pre, &post, c.accepted.len(), attempts),
        )
    }
}

/// Step 0 of WP-299: the walk's facts for the lost attempt. Its unit is
/// in the pre-image only, indeterminate and a failed attempt, of Kiln's
/// incomplete account; the walk gives a feed for it whose places prove,
/// held by `use`.
#[test]
fn wp299_a_lost_indeterminate_attempt_has_its_flag_and_its_feed() {
    let p = walk("");
    let [u] = units_of(&p.pre, p.attempt)[..] else { panic!("one unit") };
    assert_eq!(
        u.flags & (Unit::INDETERMINATE | Unit::SUBSTITUTION_ATTEMPT),
        Unit::INDETERMINATE | Unit::SUBSTITUTION_ATTEMPT
    );
    assert!(units_of(&p.post, p.attempt).is_empty());
    let causes = &p.pre.all_causes.iter().find(|(k, _)| *k == p.attempt).expect("causes").1;
    assert_eq!(causes.as_slice(), [Cause::Unaccounted("substitution/unaccounted")]);
    let feeds: Vec<_> = p.pre.attempts.iter().filter(|f| f.key == p.attempt).collect();
    let [f] = feeds.as_slice() else { panic!("one feed: {:?}", p.pre.attempts) };
    assert_eq!(f.digest, u.digest);
    let holder = key_of(&p.pre, "outer::legacy::use(", "");
    assert_eq!(f.holders.as_deref(), Ok(&[holder][..]));
}

/// The right image: the attempt keeps its `derived_indeterminate` finding
/// and is no accepted attempt (the strict count does not move); the
/// decision holds, so the comparison lists it, and R4 waives it. Without
/// the list R4 refuses it, as before WP-299.
#[test]
fn wp299_the_lost_attempt_is_decided_and_waived_at_r4() {
    let p = walk("");
    let c = p.compare();
    assert!(
        c.findings
            .iter()
            .any(|f| f.kind == FindingKind::DerivedIndeterminate && f.key == Some(p.attempt)),
        "{:?}",
        c.findings
    );
    assert!(
        c.findings.iter().all(|f| f.kind == FindingKind::DerivedIndeterminate),
        "{:?}",
        c.findings
    );
    assert_eq!(c.indeterminate_attempts, [p.attempt]);
    let (tier, nw) = p.tier(&c, &c.indeterminate_attempts);
    assert!(tier.is_ok(), "{tier:?}");
    assert!(nw.is_empty(), "{nw:?}");
    let (tier, _) = p.tier(&c, &[]);
    assert_eq!(tier, Err(Refused::Units { key: p.attempt }));
}

/// The wrong image: `outer`'s non-template operator wins in the
/// pre-image, the member in the post-image. The attempt is lost alike,
/// but its holder `use` differs: it is not listed, and R4 still refuses it.
#[test]
fn wp299_a_lost_attempt_whose_holder_differs_is_not_waived() {
    let p = walk(WINNER);
    let [u] = units_of(&p.pre, p.attempt)[..] else { panic!("one unit") };
    assert_ne!(u.flags & Unit::INDETERMINATE, 0);
    let c = p.compare();
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
    let (tier, nw) = p.tier(&c, &c.indeterminate_attempts);
    assert!(tier.is_err());
    assert!(nw.iter().any(|n| n.rule == "r4" && n.kind == "deduction"), "{nw:?}");
}
