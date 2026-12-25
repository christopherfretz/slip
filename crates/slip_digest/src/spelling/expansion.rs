//! WP-549. A function name in a replacement list can denote a different
//! overload at every invocation. Keep the observer local to this comparison.
//! No record index or encounter order is an identity between parses.

use std::collections::{BTreeMap, HashMap};

use slip_model::keys::{Key, Name, Parent};
use slip_model::overlay::Overlay;

use super::{
    Body, Check, DeclId, DeclKind, Digest, ExpIx, HeadObligation, Input, Loc, MarkableEdit,
    ReadOnly, Role, RuleTable, Spelling, Unit, WalkInputs, body_ref, def_bodies, expected_defs,
    expected_expansions, ranges, takes_part, text_is_bytes, whole_written_range, written,
};
use crate::relax_str::RelaxSide;

/// One observer's answers, owned so that the two parses need not coexist.
#[derive(Debug, Default)]
pub struct ExpansionClaims(BTreeMap<u64, Result<Selections, Spelling>>);

impl ExpansionClaims {
    /// A replacement list without a recorded answering expression contributes
    /// nothing. A recorded expression whose proof failed still participates.
    pub fn has_expansions(&self) -> bool {
        !self.0.is_empty()
    }

    /// Participating spelling indices in the overlay.
    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.0.keys().copied()
    }
}

/// The unmapped, collision-checked origins of the original calls, indexed by
/// *projected* invocation and definition anchors. Only exact replacement-list
/// function expressions participate. All other claims keep their usual check.
pub fn pre_expansion_claims(
    unit: &Unit<'_>,
    input: &Input<'_>,
    overlay: &Overlay,
    edits: &[MarkableEdit],
) -> ExpansionClaims {
    let walk = WalkInputs {
        rules: &RuleTable::empty(),
        read_only: ReadOnly::EVERY_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
    };
    image(&mut Check::new(unit, input, &walk), edits, Some(overlay))
}

/// Collect selected post-image keys in the original key space, under the
/// same declared rules and ownership as the verifier's walk.
pub fn post_expansion_selections(
    unit: &Unit<'_>,
    input: &Input<'_>,
    walk: &WalkInputs<'_>,
    edits: &[MarkableEdit],
) -> ExpansionClaims {
    image(&mut Check::new(unit, input, walk), edits, None)
}

/// The edits whose place in this post-image is, or can be, in the replacement
/// list of a macro. No other edit has an expansion to compare.
pub fn body_edits(
    unit: &Unit<'_>,
    input: &Input<'_>,
    edits: Vec<MarkableEdit>,
) -> Vec<MarkableEdit> {
    held_edits(edits, def_bodies(unit, input).as_deref())
}

/// An edit is kept if nobody can say that no body holds it: its comparison
/// then fails for want of a complete record.
fn held_edits(edits: Vec<MarkableEdit>, bodies: Option<&[Body]>) -> Vec<MarkableEdit> {
    let defs = expected_defs(bodies, &heads(edits.iter(), RelaxSide::Post));
    let held = |defs: Option<Vec<_>>| defs.is_none_or(|defs| !defs.is_empty());
    edits.into_iter().zip(defs).filter_map(|(edit, defs)| held(defs).then_some(edit)).collect()
}

fn heads<'a>(
    edits: impl Iterator<Item = &'a MarkableEdit>,
    side: RelaxSide,
) -> Vec<HeadObligation> {
    edits
        .map(|m| HeadObligation {
            file: m.file.clone(),
            hi: u32::try_from(m.range(side).1).unwrap_or_default(),
            members: vec![],
        })
        .collect()
}

/// Join both sets of answers for one reader. Every returned entry replaces
/// the spelling answer and gates both sides of the stringisation check.
/// A post-only expansion must fail even if its key equals the site's witness.
/// No expansion in either image gives no new evidence.
pub fn compare_expansion_claims(
    before: &ExpansionClaims,
    after: &ExpansionClaims,
) -> BTreeMap<u64, Spelling> {
    let mut answers = BTreeMap::new();
    for id in before.ids().chain(after.ids()) {
        answers.entry(id).or_insert_with(|| match (before.0.get(&id), after.0.get(&id)) {
            (Some(Err(e)), _) | (_, Some(Err(e))) => e.clone(),
            (a, b) => compare(a.and_then(|r| r.as_ref().ok()), b.and_then(|r| r.as_ref().ok())),
        });
    }
    answers
}

// Count multiple deliveries of an argument. If deliveries of one expansion
// select distinct keys there is no unique selection to align, even if the
// other side has the same multiset.
type Selections = BTreeMap<Expansion, (Digest, usize)>;

fn compare(before: Option<&Selections>, after: Option<&Selections>) -> Spelling {
    // An answer that is `Ok` is never empty (`selections`), so `before` is
    // empty only without an answer, and then `after` has one that fails here.
    let empty = Selections::new();
    let before = before.unwrap_or(&empty);
    let after = after.unwrap_or(&empty);
    for (exp, want) in before {
        let Some(got) = after.get(exp) else {
            return exp.failure("missing after edit", None);
        };
        if got != want {
            let why = if got.0 == want.0 { "different count" } else { "different selected entity" };
            return exp.failure(why, Some(got.0));
        }
    }
    if let Some(exp) = after.keys().find(|exp| !before.contains_key(exp)) {
        return exp.failure("missing before edit", None);
    }
    if before.is_empty() { Spelling::NotSeen } else { Spelling::Holds }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Anchor {
    path: Vec<u8>,
    lo: u64,
    hi: u64,
}

// Inner to outer. Each frame records the invocation and definition token,
// each with its own include chain, so a second read of an .inc file and
// repeated uses of a wrapper in one definition remain distinguishable.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Expansion(Vec<(Vec<Anchor>, Vec<Anchor>)>);

impl Expansion {
    fn failure(&self, why: &str, found: Option<Digest>) -> Spelling {
        let at = self
            .0
            .iter()
            .map(|(name, _)| {
                name.iter()
                    .map(|a| format!("{}:{}", String::from_utf8_lossy(&a.path), a.lo))
                    .collect::<Vec<_>>()
                    .join(" included from ")
            })
            .collect::<Vec<_>>()
            .join(" via ");
        Spelling::Fails { found, found_name: format!("expansion at {at}: {why}") }
    }
}

fn anchors(
    unit: &Unit<'_>,
    input: &Input<'_>,
    overlay: Option<&Overlay>,
    mut at: Loc,
) -> Option<Vec<Anchor>> {
    let sm = unit.sm();
    let mut chain = Vec::new();
    for _ in 0..super::MAX_BODY_HOPS {
        let spelling = sm.spelling_loc(at);
        let (file, start) = sm.offset_of(spelling)?;
        let (end_file, end) = sm.offset_of(unit.token_end(spelling)?)?;
        let path = (input.subject_path)(file);
        // Kiln ends a token in the file it starts in and after its start, so
        // the first two refuse only a location that names no token. A file
        // without a path fails the whole walk of a job (`map::with_input`).
        if end_file != file
            || start >= end
            || !text_is_bytes(sm, file)
            || sm.is_written_in_scratch_space(spelling)
            || path.is_empty()
        {
            return None;
        }
        let (mut lo, mut hi) = (u64::from(start), u64::from(end));
        if let Some(overlay) = overlay
            && let Some(i) = overlay.find(&path)
        {
            let f = &overlay.files[i];
            if f.spans.is_empty() && f.pre != f.post {
                return None;
            }
            (lo, hi) = f.kept_post_range(lo, hi)?;
        }
        chain.push(Anchor { path, lo, hi });
        at = sm.include_loc(spelling);
        if !at.is_valid() {
            return Some(chain);
        }
    }
    None
}

fn identity(check: &Check<'_, '_>, overlay: Option<&Overlay>, mut exp: ExpIx) -> Option<Expansion> {
    let unit = check.unit;
    let pp = unit.pp_record()?;
    let mut chain = Vec::new();
    for _ in 0..super::MAX_BODY_HOPS {
        let e = pp.exp(exp);
        chain.push((
            anchors(unit, check.input, overlay, e.name)?,
            anchors(unit, check.input, overlay, pp.def(e.def).hash)?,
        ));
        let Some(parent) = pp.parent(exp) else { return Some(Expansion(chain)) };
        exp = parent;
    }
    None
}

#[derive(Default)]
struct Answers {
    participates: bool,
    invalid: bool,
    rows: HashMap<ExpIx, Vec<DeclId>>,
}

fn image(
    check: &mut Check<'_, '_>,
    edits: &[MarkableEdit],
    overlay: Option<&Overlay>,
) -> ExpansionClaims {
    let unit = check.unit;
    let input = check.input;
    // Without an edit there is nothing to look for. The jobs parse with both
    // records if a body has an edit. Without them there are no names to read,
    // and no call answers. `map::with_input` makes the input from this unit, so
    // the tree and the source manager are the same.
    if edits.is_empty()
        || !written::recorded(unit)
        || !std::ptr::eq(unit.ast(), input.ast)
        || !std::ptr::eq(unit.sm(), input.sm)
    {
        return ExpansionClaims::default();
    }
    let side = if overlay.is_some() { RelaxSide::Pre } else { RelaxSide::Post };
    let mut by_end = HashMap::<_, Vec<_>>::new();
    for m in edits {
        let (lo, hi) = m.range(side);
        by_end.entry((m.file.as_slice(), hi)).or_default().push((lo, m));
    }
    let mut paths = HashMap::new();
    let mut answers = HashMap::new();
    let mut observe = |span, role, reference: Option<&written::WrittenRef>| {
        // `slip_kiln` leaves out the two roles that do not take part. Rule 1
        // asks all the same, so that a new role is decided in one place.
        if !takes_part(role) {
            return;
        }
        let Ok(fr) = ranges::file_range_or_why_in(&unit.tokens(), span) else { return };
        let path = paths.entry(fr.file).or_insert_with(|| (input.subject_path)(fr.file));
        let Some(matches) = by_end.get(&(path.as_slice(), u64::from(fr.hi))) else { return };
        for &(lo, m) in matches {
            if u64::from(fr.lo) < lo {
                continue;
            }
            let answer: &mut Answers = answers.entry(m.claim_id).or_default();
            let Some(r) = reference else {
                // In plain text the call has no expansion to compare. The jobs
                // keep only the edits of a body (`body_edits`).
                answer.invalid = true;
                answer.participates |= role == Role::Expr && fr.tier == ranges::Tier::MacroBody;
                continue;
            };
            let origin = written::origin(unit, r.referent);
            // Kiln gives a range the tier of a body only if both its ends are
            // written in one replacement list. The last token of the whole
            // name is `span`, so the file and the end then agree. A name
            // written in two definitions has another tier or no range.
            if role != Role::Expr
                || !matches!(
                    input.ast.decls.get(origin).kind(),
                    DeclKind::Function | DeclKind::FunctionTemplate
                )
                || !whole_written_range(unit, r, false).is_some_and(|whole| {
                    whole.tier == ranges::Tier::MacroBody
                        && whole.file == fr.file
                        && u64::from(whole.lo) == lo
                        && whole.hi == fr.hi
                })
            {
                answer.invalid = true;
                continue;
            }
            answer.participates = true;
            // Kiln names an expansion for a token of a body. Without one the
            // record is broken, and the call must not get lost.
            if let Some(exp) = body_ref(unit, r, false).and_then(|b| b.exp) {
                answer.rows.entry(exp).or_default().push(origin);
            } else {
                answer.invalid = true;
            }
        }
    };
    for r in written::written_refs(unit) {
        observe(r.name, r.role, Some(&r));
    }
    for d in written::dependent_names(unit) {
        observe(d.name, d.role, None);
    }
    let active: Vec<_> = edits
        .iter()
        .filter_map(|m| {
            let a = answers.remove(&m.claim_id)?;
            a.participates.then_some((m, a))
        })
        .collect();
    if active.is_empty() {
        return ExpansionClaims::default();
    }
    let heads = heads(active.iter().map(|(m, _)| *m), side);
    let expected = expected_expansions(unit, input, &heads);
    ExpansionClaims(
        active
            .into_iter()
            .zip(expected)
            .map(|((m, a), exps)| (m.claim_id, selections(check, m, a, exps, overlay)))
            .collect(),
    )
}

// A reader may call only a sibling overload of the sampled witness. Prove
// that witness is a real declaration of the same name and owner in this
// parse. Never infer membership from a spelling or the selected key alone.
// The callers have asked for the kind of the declaration. An explicit
// specialisation has the kind of a function too, and another kind of key. The
// owner of its key is its template, and no family has such an owner:
// `written::origin` gives the template for a call. So the comparison of the
// owners refuses it.
fn function(key: &Key) -> bool {
    matches!(key.name, Name::Identifier(_)) && matches!(key.parent, Parent::Root | Parent::Unit(_))
}

fn witness(check: &mut Check<'_, '_>, origin: DeclId, family: &Key, want: Digest) -> bool {
    let decls = &check.input.ast.decls;
    let name = decls.get(origin).name();
    decls.ids().any(|d| {
        let decl = decls.get(d);
        // A type can have the name and the owner of the function that hides it.
        // The name is asked here to save keys. The key has the same name, and
        // with the name and the owner of the family it passes `function` as the
        // family did.
        matches!(decl.kind(), DeclKind::Function | DeclKind::FunctionTemplate)
            && decl.name() == name
            && check
                .keys
                .key(d)
                .is_ok_and(|k| function(&k) && k.parent == family.parent && k.name == family.name)
            && check.key(d) == Some(want)
    })
}

fn selections(
    check: &mut Check<'_, '_>,
    m: &MarkableEdit,
    mut answers: Answers,
    expected: Option<Vec<ExpIx>>,
    overlay: Option<&Overlay>,
) -> Result<Selections, Spelling> {
    let failure = |why: &str| Spelling::Fails {
        found: None,
        found_name: format!(
            "expansion of {}:{}: {why}",
            String::from_utf8_lossy(&m.file),
            if overlay.is_some() { m.pre_lo } else { m.post_lo }
        ),
    };
    let expected = expected.ok_or_else(|| failure("incomplete preprocessing record"))?;
    let mut out = Selections::new();
    let mut family: Option<(Key, DeclId)> = None;
    let mut sampled = false;
    for exp in expected {
        let at = identity(check, overlay, exp).ok_or_else(|| {
            let pp = check.unit.pp_record().expect("recorded expansion");
            let loc = check.input.sm.expansion_loc(pp.exp(exp).name);
            let Some((file, pos)) = check.input.sm.offset_of(loc) else {
                return failure("unaligned invocation");
            };
            let path = (check.input.subject_path)(file);
            failure(&format!("unaligned invocation at {}:{pos}", String::from_utf8_lossy(&path)))
        })?;
        let Some(rows) = answers.rows.remove(&exp) else {
            return Err(at.failure("missing or unresolved selection", None));
        };
        let mut selected = None;
        for &origin in &rows {
            let key = check.key(origin).ok_or_else(|| at.failure("indeterminate key", None))?;
            if selected.replace(key).is_some_and(|prev| prev != key) {
                return Err(at.failure("ambiguous deliveries", Some(key)));
            }
            if overlay.is_some() {
                let k = check.keys.key(origin).map_err(|_| at.failure("unknown family", None))?;
                // The calls end at the same bytes, so their names are equal.
                // A family is a name and an owner, and both are asked.
                if !function(&k)
                    || family
                        .as_ref()
                        .is_some_and(|(f, _)| k.parent != f.parent || k.name != f.name)
                {
                    let name = check.name(Some(&key), origin);
                    return Err(
                        at.failure(&format!("different overload family: {name}"), Some(key))
                    );
                }
                family.get_or_insert((k, origin));
                // Saves the search of `witness`, which would find this one.
                sampled |= key == m.key;
            }
        }
        if out.contains_key(&at) {
            return Err(at.failure("ambiguous anchor", None));
        }
        out.insert(at, (selected.ok_or_else(|| failure("no selection"))?, rows.len()));
    }
    // Nothing reaches the last two. A row is a call from a body that holds the
    // place, `expected_defs` gives every such definition, and an answer that
    // participates has a row or is invalid. They stay because a call that is
    // left out here would be a call that nobody compared.
    if answers.invalid || !answers.rows.is_empty() || out.is_empty() {
        return Err(failure("incomplete or unresolved answers"));
    }
    if let Some((family, origin)) = family
        && !sampled
        && !witness(check, origin, &family, m.key)
    {
        return Err(failure("witness outside overload family"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kiln gives bytes for every definition of a file today. One without
    /// them may hold the edit, and so may any of a record that is not whole.
    #[test]
    fn wp610_an_edit_that_an_unknown_body_can_hold_is_kept() {
        let edit = |file: &[u8]| MarkableEdit {
            file: file.to_vec(),
            key: Digest([1; 32]),
            claim_id: 1,
            pre_lo: 4,
            pre_hi: 8,
            post_lo: 14,
            post_hi: 18,
        };
        let bytes = |lo, hi| Body::Bytes { path: b"t.h".to_vec(), lo, hi };
        let unknown = |path: Option<&[u8]>| Body::Unknown(path.map(<[u8]>::to_vec));
        for (bodies, kept) in [
            (None, true),
            (Some(vec![]), false),
            (Some(vec![bytes(10, 18)]), true),
            (Some(vec![bytes(4, 8), Body::Nowhere]), false),
            (Some(vec![unknown(None)]), true),
            (Some(vec![unknown(Some(b"t.h"))]), true),
            (Some(vec![unknown(Some(b"b.h"))]), false),
        ] {
            let edits = held_edits(vec![edit(b"t.h")], bodies.as_deref());
            assert_eq!(edits.len(), usize::from(kept), "{bodies:?}");
        }
    }
}
