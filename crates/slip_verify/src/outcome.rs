//! The `verified-by-outcome` tier (`spec/verify.md` §4 step 5; work
//! packages WP-342 and WP-350; design note `verified-by-outcome`, stages
//! 1 and 2).
//!
//! An observer whose comparison has findings is `verified-by-outcome`
//! when every finding is waived by rules R1 to R5. The tier is a second
//! claim beside `verified`, never part of it: the verdict stays
//! `mismatch`, the run's verdict and the observer's state do not change,
//! and the report counts the tier apart (§7.1). What the tier claims is
//! behaviour (every unit code generation reads compares equal, and no
//! emitted unit is on one side only); what it does not claim is the names
//! inside substitutions Kiln declares it did not record (§8).
//!
//! [`by_outcome`] is pure: it reads the comparison's findings, what each
//! image's walk says of its indeterminate keys ([`KeyFacts`]), the unit
//! lists of the groups the comparison opened, the two shards' counters
//! and how many pairs step 2r accepted, and fails closed: anything it
//! cannot read with certainty leaves the observer where §4 put it.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::digests::{Group, Unit};
use slip_model::keys::{Key, KeyKind};
use slip_model::verdict::{
    ByOutcome, ClearedNomination, Finding, FindingKind, NotWaived, Waived, WaivedTemplate,
};
use slip_model::{Counter, Digest};

/// The waivable causes W1 (§4 step 5 R3), as the walk prints them (the
/// cause's class, then its word): what Kiln declares it did not record.
/// Exact strings, so a cause of another class with the same word (an
/// `unsupported substitution/row-miss`) is not waivable.
pub const WAIVABLE: [&str; 5] = [
    "unaccounted substitution/unaccounted",
    "unaccounted substitution/diverged",
    "unaccounted substitution/delegation-unlinked",
    "unaccounted substitution/unkeyed",
    "unaccounted substitution/row-miss",
];

/// The waivable cause of an operand unit (key kind 35; stage 2, WP-350):
/// Kiln's spec-row miss in the class the walk gives it only when Kiln's
/// frame of every miss the unit owes is a discarded substitution with no
/// key made (`slip_digest` `operands::discarded`). The class word is the
/// frame's answer: the gate class (`unsupported kiln/spec-row-miss`, a
/// real instantiation, `Unknown`, a key-less frame or a repeat) is never
/// waived.
pub const WAIVABLE_OPERANDS: [&str; 1] = ["unaccounted kiln/spec-row-miss"];

/// The key kind word [`KeyFacts::subst_kind`] gives an operand unit's key.
pub const OPERANDS: &str = "operands";

/// The causes a substitution sentinel stands for (R5): its table is not
/// whole, or its keys are off. `unkeyed` is the one sentinel R3 waives.
const NOT_WHOLE: [&str; 7] = [
    "unaccounted substitution/off",
    "unaccounted substitution/prefix-keys",
    "unaccounted substitution/module-keys",
    "unaccounted substitution/module-keys-left-out",
    "unaccounted substitution/incomplete",
    "unaccounted substitution/local",
    "unaccounted substitution/kind",
];

/// The counters R5 reads on both shards; each must be present and 0.
pub const PRECONDITIONS: [&str; 2] =
    ["digest.instantiated.unheld", "digest.operands.names.unclaimed"];

/// What one image's walk says of one indeterminate key
/// (`slip_digest::Output::all_causes` and `outcome_keys`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyFacts {
    pub key: Digest,
    /// Positions of still-deferred default arguments, only for a
    /// declared function with that indeterminate cause alone.
    pub pending_defaults: Vec<u16>,
    /// The key kind of every unit of the key, ascending, each once.
    pub kinds: Vec<KeyKind>,
    /// Every cause of the key, as the walk prints them, first cause first.
    pub causes: Vec<String>,
    /// For pending defaults, `default_argument`. For a substitution,
    /// Kiln's key kind word or `sentinel`. For the
    /// key of an entity's operand unit, [`OPERANDS`]; else (`<order>`'s
    /// operand unit included) empty.
    pub subst_kind: String,
    /// For a substitution: the template substituted into; for an operand
    /// unit's key or matched defaults, the entity. Otherwise empty.
    pub template: String,
}

/// One image as the tier reads it.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    /// Every indeterminate key of the image's walk, ascending by key.
    pub keys: &'a [KeyFacts],
    /// The groups the comparison was given (§4.1 `G`), with unit lists.
    pub groups: &'a [&'a Group],
    /// The image's shard's counters.
    pub counters: &'a [Counter],
}

/// The kind of the nomination `f` is a difference on, if it is one
/// (WP-250): a `removed`, `added` or `changed` finding whose key is, in
/// each image that holds it, a key whose every unit is a using-directive
/// or a namespace alias (Kiln's key kinds). Counting a nomination is
/// independent of the stricter test for clearing a pair.
fn nomination(
    f: &Finding,
    pre: &[(Digest, KeyKind)],
    post: &[(Digest, KeyKind)],
) -> Option<KeyKind> {
    let key = f.key?;
    let kind = |image: &[(Digest, KeyKind)]| {
        image.binary_search_by(|(k, _)| k.cmp(&key)).ok().map(|i| image[i].1)
    };
    match f.kind {
        FindingKind::Removed => kind(pre),
        FindingKind::Added => kind(post),
        FindingKind::Changed => kind(pre).filter(|k| kind(post) == Some(*k)),
        _ => None,
    }
}

/// How many of `findings` are differences on a nomination, given each
/// image's nomination keys (`slip_digest::Output::nomination_keys`,
/// ascending by key): the counter `verify.findings.nominations`.
pub fn nominations(
    findings: &[Finding],
    pre: &[(Digest, KeyKind)],
    post: &[(Digest, KeyKind)],
) -> u64 {
    findings.iter().filter(|f| nomination(f, pre, post).is_some()).count() as u64
}

/// One image's nomination keys and directive nominees
/// (`slip_digest::Output::nomination_keys`, `Output::directive_nominees`).
pub type Nominations<'a> = (&'a [(Digest, KeyKind)], &'a [(Digest, String)]);

/// The dropped nominations of `findings` that Kiln's directive witnesses can
/// clear (WP-255), each as its post-image directive key and the number of
/// findings it stands for. `answered` says which post-image keys have a
/// reading that is not whole (`slip_digest::Output::nomination_witnesses`).
///
/// A dropped nomination is one directive, written in both images, whose
/// post-image reading names only a part of its namespace (`spec/verify.md`
/// §2.1): its key changes with its reading, so verify reports it as a
/// `removed` pre-image directive and an `added` post-image one. They are paired
/// by scope and nominee (`slip_digest::Output::directive_nominees`, by Kiln's
/// declarations), one removed directive to one added directive, and the pair
/// stands for 2 findings. A `changed` finding on a using-directive key in
/// both images stands for 1. A removed or added directive with no pair (its
/// nominee changed: `revisit7/s2-using-directive`), an added one whose reading
/// is whole, and a namespace alias are not among them.
pub fn dropped_directives(
    findings: &[Finding],
    (pre, pre_nominees): Nominations<'_>,
    (post, post_nominees): Nominations<'_>,
    answered: impl Fn(Digest) -> bool,
) -> Vec<(Digest, u64)> {
    let directive = |f: &Finding| nomination(f, pre, post) == Some(KeyKind::UsingDirective);
    let nominees = |list: &[(Digest, String)], key: Digest| -> BTreeSet<String> {
        let at = list.partition_point(|(k, _)| *k < key);
        list[at..].iter().take_while(|(k, _)| *k == key).map(|(_, n)| n.clone()).collect()
    };
    // Each removed directive's scope and nominee, as many times as removed.
    let mut removed: BTreeMap<BTreeSet<String>, u64> = BTreeMap::new();
    for f in findings.iter().filter(|f| f.kind == FindingKind::Removed && directive(f)) {
        if let Some(key) = f.key {
            *removed.entry(nominees(pre_nominees, key)).or_default() += 1;
        }
    }
    let mut out = Vec::new();
    for f in findings.iter().filter(|f| directive(f)) {
        let Some(key) = f.key.filter(|&k| answered(k)) else { continue };
        match f.kind {
            FindingKind::Changed => out.push((key, 1)),
            FindingKind::Added => {
                let names = nominees(post_nominees, key);
                if names.is_empty() {
                    continue;
                }
                if let Some(n) = removed.get_mut(&names).filter(|n| **n > 0) {
                    *n -= 1;
                    out.push((key, 2));
                }
            }
            _ => {}
        }
    }
    out
}

/// Why an observer is not `verified-by-outcome`: the first rule that
/// fails, in the order R5, R1, R2, R3, R4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The comparison has no finding: the observer is `verified`.
    NoFinding,
    /// R5: a precondition counter of an image is absent or not 0.
    Precondition { post: bool, counter: &'static str },
    /// R5: an image's substitution table is not whole or its keys are off.
    NotWhole { post: bool, cause: String },
    /// R1: a finding outside a cleared pair of another kind than `derived_indeterminate`.
    Finding(FindingKind),
    /// R1: a finding without a key.
    NoKey,
    /// R2: a waived key with a unit of another kind than `substitution`,
    /// and not an operand unit with a waivable spec-row miss.
    Kind { key: Digest },
    /// R2 (stage 2): an operand unit's spec-row miss in an observer with
    /// a pair step 2r accepted. Step 2r reads rows a miss may lack, and
    /// which pattern a miss belongs to is not compared, so none is waived
    /// beside one.
    Relaxed { key: Digest },
    /// R3: a cause of a waived key that is not in W1.
    Cause { key: Digest, post: bool, cause: String },
    /// R4: a waived key whose units differ between the images.
    Units { key: Digest },
    /// A finding's key that neither image's walk has as indeterminate,
    /// or an indeterminate key of a walk with no finding: the inputs do
    /// not belong together.
    Inconsistent { key: Digest },
}

impl Refused {
    /// The rule that failed, as the last word of the counter
    /// `verify.outcome.refused.<rule>` (§7.2): `r1` to `r5`, or
    /// `inputs` when the inputs disagree.
    pub fn rule(&self) -> &'static str {
        match self {
            Refused::NoFinding | Refused::Inconsistent { .. } => "inputs",
            Refused::Precondition { .. } | Refused::NotWhole { .. } => "r5",
            Refused::Finding(_) | Refused::NoKey => "r1",
            Refused::Kind { .. } | Refused::Relaxed { .. } => "r2",
            Refused::Cause { .. } => "r3",
            Refused::Units { .. } => "r4",
        }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let side = |post: bool| if post { "post" } else { "pre" };
        match self {
            Refused::NoFinding => f.write_str("no finding"),
            Refused::Precondition { post, counter } => {
                write!(f, "R5: {} {counter} is absent or not 0", side(*post))
            }
            Refused::NotWhole { post, cause } => write!(f, "R5: {} {cause}", side(*post)),
            Refused::Finding(kind) => write!(f, "R1: a finding of kind {kind:?}"),
            Refused::NoKey => f.write_str("R1: a finding without a key"),
            Refused::Kind { key } => write!(f, "R2: key {key} is not only a substitution"),
            Refused::Relaxed { key } => {
                write!(f, "R2: key {key} is an operand unit's miss beside a relaxed pair")
            }
            Refused::Cause { key, post, cause } => {
                write!(f, "R3: key {key} has {cause} in the {} image", side(*post))
            }
            Refused::Units { key } => write!(f, "R4: key {key} has other units in each image"),
            Refused::Inconsistent { key } => write!(f, "key {key}: findings and walks disagree"),
        }
    }
}

/// `spec/verify.md` §4 step 5: whether an observer whose comparison
/// found `findings` (all of them, not a verdict's first `limit`) and
/// accepted `relaxed` pairs in step 2r is `verified-by-outcome`, and if
/// so the census of what was waived. `attempts` are the keys whose
/// failed attempt, on one side only and indeterminate, the comparison's
/// attempt decision holds of (`Comparison::indeterminate_attempts`,
/// ascending; WP-299): R4 waives such a key.
///
/// # Errors
///
/// The first rule that fails ([`Refused`]).
pub fn by_outcome(
    findings: &[Finding],
    pre: &Image<'_>,
    post: &Image<'_>,
    relaxed: usize,
    attempts: &[Digest],
) -> Result<ByOutcome, Refused> {
    by_outcome_with_nominations(findings, pre, post, relaxed, attempts, &[])
}

/// THROWAWAY. The first word of each waived cause of a reader that
/// [`equal_rows`] accepts.
pub const EQUAL_ROWS: &str = "equal-rows";
/// THROWAWAY. Its waived cause that counts the direct findings.
pub const EQUAL_DIRECT: &str = "equal-rows direct";

/// THROWAWAY. Its waived cause that counts the derived findings set aside,
/// by [`aside_name`].
pub const EQUAL_ASIDE: &str = "equal-rows set aside";

/// THROWAWAY. A derived finding kind as [`EQUAL_ASIDE`] counts it.
pub fn aside_name(kind: FindingKind) -> Option<&'static str> {
    match kind {
        FindingKind::DerivedChanged => Some("derived_changed"),
        FindingKind::DerivedOnlyPre => Some("derived_only_pre"),
        FindingKind::DerivedOnlyPost => Some("derived_only_post"),
        FindingKind::DerivedIndeterminate => Some("derived_indeterminate"),
        _ => None,
    }
}

/// THROWAWAY. The one rule of this tool: a reader that rules R1 to R5
/// refuse is accepted when every finding is an indeterminate row that is
/// equal in both images: undecided in both, the same unit kinds, the same
/// causes in the same order, and the same units (digests, flags, count).
/// Any other direct finding refuses it. A derived one does not: it is set
/// aside and counted, whatever it says. R5's counters still have to be 0.
///
/// The two sides of a pair of `nominations` are set aside first, as in R1:
/// a kept using-directive that Kiln cleared. Every pair needs both of its
/// findings, and at least one other row has to remain.
fn equal_rows(
    findings: &[Finding],
    pre: &Image<'_>,
    post: &Image<'_>,
    nominations: &[ClearedNomination],
) -> Option<ByOutcome> {
    for image in [pre, post] {
        for name in PRECONDITIONS {
            if image.counters.iter().find(|c| c.name == name).map(|c| c.value) != Some(0) {
                return None;
            }
        }
    }
    let mut sides = nomination_sides(nominations);
    if sides.len() != 2 * nominations.len() {
        return None;
    }
    let mut keys = BTreeSet::new();
    let mut census: BTreeMap<(String, String), u64> = BTreeMap::new();
    let mut templates: BTreeMap<String, u64> = BTreeMap::new();
    for f in findings {
        if let Some(key) = f.key
            && sides.remove(&(key, f.kind))
        {
            continue;
        }
        let direct = match f.kind {
            FindingKind::Indeterminate => true,
            _ if aside_name(f.kind).is_some() => false,
            _ => return None,
        };
        let new = f.key.is_some_and(|k| keys.insert(k));
        let undecided = direct || f.kind == FindingKind::DerivedIndeterminate;
        let facts = f.key.filter(|_| new && undecided).and_then(|key| {
            let (p, q) = (facts_of(pre.keys, &key)?, facts_of(post.keys, &key)?);
            let same = p.kinds == q.kinds
                && p.causes == q.causes
                && p.subst_kind == q.subst_kind
                && p.pending_defaults == q.pending_defaults;
            (same && !q.causes.is_empty() && same_units(&key, pre.groups, post.groups)).then_some(q)
        });
        let Some(q) = facts else {
            let kind = aside_name(f.kind)?;
            *census.entry((EQUAL_ASIDE.into(), kind.into())).or_insert(0) += 1;
            *templates.entry(clip(&f.name)).or_insert(0) += 1;
            continue;
        };
        let kind = if q.subst_kind.is_empty() {
            q.kinds.iter().map(|k| format!("{k:?}")).collect::<Vec<_>>().join("+")
        } else {
            q.subst_kind.clone()
        };
        let causes: BTreeSet<&String> = q.causes.iter().collect();
        for c in causes {
            let cause = clip(&format!("{EQUAL_ROWS}: {c}"));
            *census.entry((cause, clip(&kind))).or_insert(0) += 1;
        }
        if direct {
            *census.entry((EQUAL_DIRECT.into(), "indeterminate".into())).or_insert(0) += 1;
        }
        *templates.entry(clip(&q.template)).or_insert(0) += 1;
    }
    if !sides.is_empty() || census.is_empty() {
        return None;
    }
    if !nominations.is_empty() {
        census.insert(
            ("nomination/clear".into(), "using_directive".into()),
            2 * nominations.len() as u64,
        );
    }
    // Each undecided key of a walk has to be one of the findings.
    if [pre, post].iter().any(|image| image.keys.iter().any(|k| !keys.contains(&k.key))) {
        return None;
    }
    let waived = census.into_iter().map(|((cause, kind), keys)| Waived { cause, kind, keys });
    let mut top: Vec<WaivedTemplate> =
        templates.into_iter().map(|(name, keys)| WaivedTemplate { name, keys }).collect();
    top.sort_by(|a, b| b.keys.cmp(&a.keys).then_with(|| a.name.cmp(&b.name)));
    let more = top.len().saturating_sub(ByOutcome::TEMPLATES_MAX) as u64;
    top.truncate(ByOutcome::TEMPLATES_MAX);
    Some(ByOutcome {
        keys: findings.len() as u64,
        waived: waived.collect(),
        templates: top,
        templates_more: more,
        nominations: nominations.to_vec(),
    })
}

/// Rules R1 to R5, and after their refusal the throwaway [`equal_rows`].
///
/// # Errors
///
/// The first of R1 to R5 that fails ([`Refused`]).
pub fn by_outcome_with_nominations(
    findings: &[Finding],
    pre: &Image<'_>,
    post: &Image<'_>,
    relaxed: usize,
    attempts: &[Digest],
    nominations: &[ClearedNomination],
) -> Result<ByOutcome, Refused> {
    by_rules(findings, pre, post, relaxed, attempts, nominations).or_else(|why| {
        if findings.is_empty() { None } else { equal_rows(findings, pre, post, nominations) }
            .ok_or(why)
    })
}

/// Like [`by_outcome`], with R1's pairs matched by the digest walk and
/// cleared by Kiln in this observer's post-image.
///
/// # Errors
///
/// The first rule that fails ([`Refused`]).
fn by_rules(
    findings: &[Finding],
    pre: &Image<'_>,
    post: &Image<'_>,
    relaxed: usize,
    attempts: &[Digest],
    nominations: &[ClearedNomination],
) -> Result<ByOutcome, Refused> {
    if findings.is_empty() {
        return Err(Refused::NoFinding);
    }
    // R5: completeness preconditions, on both images.
    for (image, is_post) in [(pre, false), (post, true)] {
        for name in PRECONDITIONS {
            let value = image.counters.iter().find(|c| c.name == name).map(|c| c.value);
            if value != Some(0) {
                return Err(Refused::Precondition { post: is_post, counter: name });
            }
        }
        for k in image.keys {
            if let Some(c) = k.causes.iter().find(|c| NOT_WHOLE.contains(&c.as_str())) {
                return Err(Refused::NotWhole { post: is_post, cause: c.clone() });
            }
        }
    }
    // R1: consume both sides of each cleared pair exactly once. The rest
    // are derived indeterminacies and matched pending defaults only.
    let mut sides = nomination_sides(nominations);
    if sides.len() != 2 * nominations.len() {
        return Err(Refused::Inconsistent { key: nominations[0].removed });
    }
    let mut keys: Vec<Digest> = Vec::with_capacity(findings.len());
    for f in findings {
        if let Some(key) = f.key
            && sides.remove(&(key, f.kind))
        {
            continue;
        }
        if !admitted_kind(
            f.kind,
            f.key.as_ref().and_then(|k| facts_of(pre.keys, k)),
            f.key.as_ref().and_then(|k| facts_of(post.keys, k)),
        ) {
            return Err(Refused::Finding(f.kind));
        }
        keys.push(f.key.ok_or(Refused::NoKey)?);
    }
    if let Some(&(key, _)) = sides.first() {
        return Err(Refused::Inconsistent { key });
    }
    keys.sort_unstable();
    if let Some(w) = keys.windows(2).find(|w| w[0] == w[1]) {
        // §4 gives one finding per key; two would be a defect upstream.
        return Err(Refused::Inconsistent { key: w[0] });
    }
    // Every indeterminate key of either walk is a finding (§4 steps 1 and
    // 3), and each remaining finding's key is indeterminate in some walk.
    for image in [pre, post] {
        if let Some(k) = image.keys.iter().find(|k| keys.binary_search(&k.key).is_err()) {
            return Err(Refused::Inconsistent { key: k.key });
        }
    }
    let inherited = pending_operands(findings, pre, post);
    let mut census: BTreeMap<(String, String), u64> = BTreeMap::new();
    let mut templates: BTreeMap<String, u64> = BTreeMap::new();
    for key in &keys {
        let p = facts_of(pre.keys, key);
        let q = facts_of(post.keys, key);
        if p.is_none() && q.is_none() {
            return Err(Refused::Inconsistent { key: *key });
        }
        let owner = inherited.get(key);
        if owner.is_none() {
            key_rules(key, p, q, pre, post, relaxed, attempts)?;
        }
        let shown = q.or(p).unwrap_or_else(|| unreachable!("one of the two is present"));
        let mut causes: Vec<&str> = Vec::new();
        for k in p.iter().chain(q.iter()) {
            for c in &k.causes {
                let word = c.strip_prefix("unaccounted ").unwrap_or(c);
                if !causes.contains(&word) {
                    causes.push(word);
                }
            }
        }
        for c in causes {
            *census.entry((c.to_owned(), shown.subst_kind.clone())).or_insert(0) += 1;
        }
        *templates.entry(clip(owner.copied().unwrap_or(&shown.template))).or_insert(0) += 1;
    }
    if !nominations.is_empty() {
        census.insert(
            ("nomination/clear".into(), "using_directive".into()),
            2 * nominations.len() as u64,
        );
    }
    let waived = census.into_iter().map(|((cause, kind), keys)| Waived { cause, kind, keys });
    let mut top: Vec<WaivedTemplate> =
        templates.into_iter().map(|(name, keys)| WaivedTemplate { name, keys }).collect();
    top.sort_by(|a, b| b.keys.cmp(&a.keys).then_with(|| a.name.cmp(&b.name)));
    let more = top.len().saturating_sub(ByOutcome::TEMPLATES_MAX) as u64;
    top.truncate(ByOutcome::TEMPLATES_MAX);
    Ok(ByOutcome {
        keys: findings.len() as u64,
        waived: waived.collect(),
        templates: top,
        templates_more: more,
        nominations: nominations.to_vec(),
    })
}

fn nomination_sides(nominations: &[ClearedNomination]) -> BTreeSet<(Digest, FindingKind)> {
    nominations
        .iter()
        .flat_map(|n| [(n.removed, FindingKind::Removed), (n.added, FindingKind::Added)])
        .collect()
}

/// The census word for matching parameters without instantiated defaults.
pub const DEFAULT_PENDING: &str = "ParamData/flags-default-arg-pending";

fn only_pending(k: &KeyFacts) -> bool {
    matches!(k.causes.as_slice(), [c] if c.strip_prefix("unaccounted ") == Some(DEFAULT_PENDING))
}

/// The sole direct indeterminacy that can have no outcome. An absent
/// expression is not part of the digest's flag word, so compare the
/// actual parameter positions as well as all the ordinary units in R4.
fn paired_defaults(p: Option<&KeyFacts>, q: Option<&KeyFacts>) -> bool {
    let (Some(p), Some(q)) = (p, q) else { return false };
    let eligible = |k: &KeyFacts| {
        matches!(k.kinds.as_slice(), [KeyKind::Specialisation | KeyKind::Function])
            && k.subst_kind == "default_argument"
            && only_pending(k)
            && !k.pending_defaults.is_empty()
    };
    eligible(p) && eligible(q) && p.kinds == q.kinds && p.pending_defaults == q.pending_defaults
}

/// WP-508. The walk always passes the parent's causes to its operand
/// unit, whose key no rule maps independently. Start at a matched direct
/// finding and follow exactly that edge. The name is only for the census.
/// Check both R4 multisets here, so a failed condition falls through to
/// the existing rules (including the original R2 refusal and its count).
fn pending_operands<'a>(
    findings: &[Finding],
    pre: &Image<'_>,
    post: &Image<'a>,
) -> BTreeMap<Digest, &'a str> {
    let mut inherited = BTreeMap::new();
    for f in findings.iter().filter(|f| f.kind == FindingKind::Indeterminate) {
        let Some(owner) = f.key else { continue };
        let Some(q) = facts_of(post.keys, &owner) else { continue };
        if !paired_defaults(facts_of(pre.keys, &owner), Some(q)) {
            continue;
        }
        let key = Key::operands_of(owner).id();
        let operand = |k: &KeyFacts| {
            k.kinds == [KeyKind::Operands] && k.subst_kind == OPERANDS && only_pending(k)
        };
        if facts_of(pre.keys, &key).is_some_and(operand)
            && facts_of(post.keys, &key).is_some_and(operand)
            && same_units(&owner, pre.groups, post.groups)
            && same_units(&key, pre.groups, post.groups)
        {
            inherited.insert(key, q.template.as_str());
        }
    }
    inherited
}

fn admitted_kind(kind: FindingKind, p: Option<&KeyFacts>, q: Option<&KeyFacts>) -> bool {
    if paired_defaults(p, q) {
        kind == FindingKind::Indeterminate
    } else {
        kind == FindingKind::DerivedIndeterminate
    }
}

/// R2, R3 and R4 on one key whose facts are `p` in the pre-image and `q`
/// in the post-image (at least one present), in that order: the first
/// that fails. `attempts` as [`by_outcome`] takes it.
fn key_rules(
    key: &Digest,
    p: Option<&KeyFacts>,
    q: Option<&KeyFacts>,
    pre: &Image<'_>,
    post: &Image<'_>,
    relaxed: usize,
    attempts: &[Digest],
) -> Result<(), Refused> {
    if paired_defaults(p, q) {
        // No one-sided attempt exception. The complete, error-free
        // parses and matching deferred slots excuse only this cause.
        return if same_units(key, pre.groups, post.groups) {
            Ok(())
        } else {
            Err(Refused::Units { key: *key })
        };
    }
    // R2: kind 34 alone, or (stage 2) an operand unit alone that owes
    // a waivable spec-row miss, in each image that has the key
    // indeterminate.
    for k in p.iter().chain(q.iter()) {
        match waivable_set(k) {
            Some(_) if k.kinds == [KeyKind::Operands] && relaxed > 0 => {
                return Err(Refused::Relaxed { key: *key });
            }
            Some(_) => {}
            None => return Err(Refused::Kind { key: *key }),
        }
    }
    // R3: every cause waivable for its kind (W1 for a substitution),
    // in each image.
    for (k, is_post) in [(p, false), (q, true)] {
        let Some(k) = k else { continue };
        let set = waivable_set(k).unwrap_or_else(|| unreachable!("R2 held"));
        if let Some(c) = k.causes.iter().find(|c| !set.contains(&c.as_str())) {
            return Err(Refused::Cause { key: *key, post: is_post, cause: c.clone() });
        }
    }
    // R4: the same units, digest and flags, in both images; or (WP-299)
    // a failed attempt in one image only that the comparison's attempt
    // decision proves.
    if !(same_units(key, pre.groups, post.groups)
        || (attempts.binary_search(key).is_ok() && lost_attempt(key, pre.groups, post.groups)))
    {
        return Err(Refused::Units { key: *key });
    }
    Ok(())
}

/// The facts of `key` in `keys` (ascending by key), if the walk has it
/// indeterminate.
fn facts_of<'a>(keys: &'a [KeyFacts], key: &Digest) -> Option<&'a KeyFacts> {
    keys.binary_search_by(|k| k.key.cmp(key)).ok().map(|i| &keys[i])
}

/// §4 step 5 "Causes" (WP-279): the cause of an indeterminate finding on
/// `key`, given each image's [`KeyFacts`] (ascending by key): the first
/// cause the post-image's walk records for the key when it has the key
/// indeterminate, else the pre-image's; `None` when neither walk has it
/// (inputs that disagree). The first cause is the one the walk met first
/// (`digest.md` §10 "Every cause is kept").
pub fn finding_cause<'a>(
    key: &Digest,
    pre: &'a [KeyFacts],
    post: &'a [KeyFacts],
) -> Option<&'a str> {
    facts_of(post, key).or_else(|| facts_of(pre, key))?.causes.first().map(String::as_str)
}

/// The fixed words [`not_waived`] gives where no walk cause stands (§4
/// step 5 "What was not waived"): a finding without a key (`r1`).
pub const NO_KEY: &str = "no_key";
/// A finding's key that another finding has (`inputs`).
pub const DUPLICATE_KEY: &str = "duplicate_key";
/// A `derived_indeterminate` finding's key neither walk has indeterminate
/// (`inputs`).
pub const NO_WALK: &str = "no_walk";
/// A key a walk has indeterminate that no finding has (`inputs`).
pub const NO_FINDING: &str = "no_finding";
/// A key whose walk records no cause, or a cause or kind with no text:
/// never in a consistent run (`digest.md` §10 gives every indeterminate
/// unit a cause), and named so that it cannot hide.
pub const NO_CAUSE: &str = "no_cause";
/// A key with no unit kind (see [`NO_CAUSE`]).
pub const NO_KIND: &str = "no_kind";
/// R2's kind for an operand unit's miss beside a pair step 2r accepted.
pub const BESIDE_RELAXED: &str = "operands_beside_relaxed";

/// §4 step 5 "What was not waived" (WP-279): for an observer [`by_outcome`]
/// refuses, what each rule did not waive, as `(rule, cause, kind)` with
/// the number of findings (or keys) it holds back, strictly ascending.
/// Every rule is read, not only the first that fails, so the census says
/// what would still refuse once one rule is lifted:
///
/// - `r5`, once per failing precondition: `cause` the counter or the
///   sentinel cause, `kind` the image (`pre`, `post`), `keys` every
///   finding;
/// - each finding then counts under the first of R1, the inputs
///   check and R2 to R4 that it fails, in [`by_outcome`]'s order: `r1`
///   for a finding of another kind (`cause` its key's walk cause, else
///   the finding kind; `kind` the finding kind) or without a key
///   ([`NO_KEY`]); `inputs` for a repeated key ([`DUPLICATE_KEY`]) or one
///   neither walk has ([`NO_WALK`]); `r2` with the first cause of the
///   image whose key kinds R2 refuses and those kinds joined by `+`, or
///   [`BESIDE_RELAXED`]; `r3` once under each cause of the key, in
///   either image, that R3 does not waive, with Kiln's key kind word (the
///   only rule under which a finding can count more than once); `r4` with
///   the key's first cause and Kiln's key kind word;
/// - `inputs`, per image, the keys its walk has indeterminate that no
///   finding has ([`NO_FINDING`], `kind` the image).
///
/// Empty exactly when [`by_outcome`] waives `findings` or there is none.
/// Pure, like [`by_outcome`], and it changes no verdict.
pub fn not_waived(
    findings: &[Finding],
    pre: &Image<'_>,
    post: &Image<'_>,
    relaxed: usize,
    attempts: &[Digest],
) -> Vec<NotWaived> {
    not_waived_with_nominations(findings, pre, post, relaxed, attempts, &[])
}

/// Like [`not_waived`], with R1's pairs matched by the digest walk and
/// cleared by Kiln in this observer's post-image.
pub fn not_waived_with_nominations(
    findings: &[Finding],
    pre: &Image<'_>,
    post: &Image<'_>,
    relaxed: usize,
    attempts: &[Digest],
    nominations: &[ClearedNomination],
) -> Vec<NotWaived> {
    let mut out: BTreeMap<(&'static str, String, String), u64> = BTreeMap::new();
    let mut add = |rule: &'static str, cause: &str, kind: &str, n: u64| {
        let cause = if cause.is_empty() { NO_CAUSE } else { cause };
        let kind = if kind.is_empty() { NO_KIND } else { kind };
        *out.entry((rule, clip(cause), clip(kind))).or_insert(0) += n;
    };
    if findings.is_empty() {
        return Vec::new();
    }
    let total = findings.len() as u64;
    for (image, side) in [(pre, "pre"), (post, "post")] {
        for name in PRECONDITIONS {
            if image.counters.iter().find(|c| c.name == name).map(|c| c.value) != Some(0) {
                add("r5", name, side, total);
            }
        }
        let sentinels: BTreeSet<&str> = image
            .keys
            .iter()
            .flat_map(|k| &k.causes)
            .map(String::as_str)
            .filter(|c| NOT_WHOLE.contains(c))
            .collect();
        for c in sentinels {
            add("r5", c, side, total);
        }
    }
    let inherited = pending_operands(findings, pre, post);
    let mut keys: BTreeSet<Digest> = BTreeSet::new();
    let mut sides = nomination_sides(nominations);
    for f in findings {
        if let Some(key) = f.key
            && sides.remove(&(key, f.kind))
        {
            continue;
        }
        let kind = crate::run::kind_name(f.kind);
        let Some(key) = f.key else {
            add("r1", NO_KEY, kind, 1);
            continue;
        };
        let fresh = keys.insert(key);
        let (p, q) = (facts_of(pre.keys, &key), facts_of(post.keys, &key));
        if !admitted_kind(f.kind, p, q) {
            add("r1", finding_cause(&key, pre.keys, post.keys).unwrap_or(kind), kind, 1);
        } else if !fresh {
            add("inputs", DUPLICATE_KEY, kind, 1);
        } else if p.is_none() && q.is_none() {
            add("inputs", NO_WALK, kind, 1);
        } else if !inherited.contains_key(&key)
            && let Err(r) = key_rules(&key, p, q, pre, post, relaxed, attempts)
        {
            let first = |k: &KeyFacts| k.causes.first().cloned().unwrap_or_default();
            let shown = q.or(p).unwrap_or_else(|| unreachable!("one of the two is present"));
            if let Refused::Cause { .. } = r {
                // R3: every cause of the key R3 does not waive, in either
                // image, the key once under each.
                let mut causes: BTreeSet<(&str, &str)> = BTreeSet::new();
                for k in p.into_iter().chain(q) {
                    let set = waivable_set(k).unwrap_or_else(|| unreachable!("R2 held"));
                    for c in k.causes.iter().filter(|c| !set.contains(&c.as_str())) {
                        causes.insert((c, &k.subst_kind));
                    }
                }
                for (cause, kind) in causes {
                    add("r3", cause, kind, 1);
                }
                continue;
            }
            let (cause, kind) = match &r {
                Refused::Kind { .. } => {
                    let k = p
                        .into_iter()
                        .chain(q)
                        .find(|k| waivable_set(k).is_none())
                        .unwrap_or_else(|| unreachable!("R2 refused a side"));
                    let kinds: Vec<&str> = k.kinds.iter().map(|k| k.name()).collect();
                    (first(k), kinds.join("+"))
                }
                Refused::Relaxed { .. } => {
                    let k = p.into_iter().chain(q).find(|k| k.kinds == [KeyKind::Operands]);
                    (first(k.unwrap_or(shown)), BESIDE_RELAXED.to_owned())
                }
                _ => (first(shown), shown.subst_kind.clone()),
            };
            add(r.rule(), &cause, &kind, 1);
        }
    }
    for (image, side) in [(pre, "pre"), (post, "post")] {
        let unfound = image.keys.iter().filter(|k| !keys.contains(&k.key)).count() as u64;
        if unfound > 0 {
            add("inputs", NO_FINDING, side, unfound);
        }
    }
    out.into_iter()
        .map(|((rule, cause, kind), keys)| NotWaived { rule: rule.to_owned(), cause, kind, keys })
        .collect()
}

/// R2: the causes R3 may waive on key `k`, by the kind of its units: W1
/// for a substitution alone; [`WAIVABLE_OPERANDS`] for an operand unit
/// alone that owes Kiln's spec-row miss in the waivable class (stage 2,
/// WP-350); `None` for any other key, which R2 refuses.
fn waivable_set(k: &KeyFacts) -> Option<&'static [&'static str]> {
    if k.kinds == [KeyKind::Substitution] && !k.subst_kind.is_empty() && k.subst_kind != OPERANDS {
        return Some(&WAIVABLE);
    }
    let owes = k.causes.iter().any(|c| WAIVABLE_OPERANDS.contains(&c.as_str()));
    (k.kinds == [KeyKind::Operands] && k.subst_kind == OPERANDS && owes)
        .then_some(&WAIVABLE_OPERANDS)
}

/// The units of `key` over `groups`, as a sorted multiset of
/// `(digest, flags)`; `None` when a group has no unit list.
fn key_units(key: &Digest, groups: &[&Group]) -> Option<Vec<(Digest, u64)>> {
    let mut out = Vec::new();
    for g in groups {
        let list: &[Unit] = g.units.as_deref()?;
        let start = list.partition_point(|u| u.key < *key);
        out.extend(list[start..].iter().take_while(|u| u.key == *key).map(|u| (u.digest, u.flags)));
    }
    out.sort_unstable();
    Some(out)
}

/// R4: the units of `key` in `pre` and in `post`, as multisets of
/// `(digest, flags)`, are equal and not empty. Groups outside `G` hold
/// the same units in both images (§4.1), so the groups of `G` decide.
fn same_units(key: &Digest, pre: &[&Group], post: &[&Group]) -> bool {
    match (key_units(key, pre), key_units(key, post)) {
        (Some(p), Some(q)) => !p.is_empty() && p == q,
        _ => false,
    }
}

/// R4 (WP-299): `key` has units in exactly one image, and each is a failed
/// substitution attempt (Kiln's outcome, flag bit 3 the walk writes). A key
/// in both images, or with a unit that is no attempt, is not one.
fn lost_attempt(key: &Digest, pre: &[&Group], post: &[&Group]) -> bool {
    let attempt = |units: &[(Digest, u64)]| {
        !units.is_empty() && units.iter().all(|&(_, f)| f & Unit::SUBSTITUTION_ATTEMPT != 0)
    };
    match (key_units(key, pre), key_units(key, post)) {
        (Some(p), Some(q)) => (p.is_empty() && attempt(&q)) || (q.is_empty() && attempt(&p)),
        _ => false,
    }
}

/// A template's name, at most 4096 bytes, cut at a character boundary.
fn clip(name: &str) -> String {
    slip_model::formats::clip_message(name).to_owned()
}
