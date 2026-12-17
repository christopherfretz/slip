//! WP-453. Compare actual ABI entry points, then require a consistent
//! in-world provider across commands. Semantic equality alone cannot
//! prove that an object built from the original header will link.

use slip_model::Digest;
use slip_model::abi::{GroupKey, Image};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Findings {
    pub reasons: BTreeSet<String>,
    pub pins: BTreeSet<Digest>,
    pub unassigned: bool,
    /// Observers that refused ABI verification with an empty pin set.
    pub unassigned_observers: BTreeMap<Digest, String>,
}

#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools, reason = "independent facts folded across commands")]
struct Transition {
    before: BTreeSet<String>,
    after: BTreeSet<String>,
    changed: bool,
    needs_object: bool,
    guaranteed: bool,
    invalid: Option<&'static str>,
    subjects: BTreeSet<Digest>,
    /// Some command defines or refers to the entity, or Kiln cannot show
    /// that it does neither. Only an entity that no command of the closed
    /// world defines or refers to can lose its unprovided name.
    held: bool,
}

#[derive(Default, Debug)]
pub struct Ledger {
    rows: BTreeMap<GroupKey, Transition>,
    findings: Findings,
    /// No new entry point may be excused for an existing entity in any command.
    preexisting: BTreeSet<Digest>,
    additions: BTreeMap<GroupKey, Transition>,
    independent: BTreeSet<Digest>,
}

/// One side may lack a projected key while its counterpart has full eager
/// evidence. Compare the complete actual group in the same identity space.
/// Never consume a variant of another original entity or accept a collision.
fn gather_names(image: &mut Image, keys: &BTreeSet<Digest>, pre: bool) -> bool {
    let mut exact: BTreeMap<Digest, Vec<String>> = BTreeMap::new();
    let mut valid = true;
    image.groups.retain(|(key, _, _), row| {
        if !keys.contains(key) {
            return true;
        }
        valid &= (!pre || row.original == Some(*key)) && !image.independent.contains_key(key);
        exact.entry(*key).or_default().extend(row.names.iter().cloned());
        false
    });
    for (key, mut names) in exact {
        names.sort();
        image.independent.insert(key, names);
    }
    valid
}

/// The actual symbol spellings of an unmatched group, for the witness file
/// only. They name the entity that Kiln's records failed to pair.
fn spellings(names: &BTreeSet<String>) -> String {
    names.iter().map(String::as_str).collect::<Vec<_>>().join(" ")
}

impl Ledger {
    pub fn refuse(&mut self, reason: String, pins: &BTreeSet<Digest>) {
        self.findings.reasons.insert(reason);
        self.findings.pins.extend(pins);
        self.findings.unassigned |= pins.is_empty();
    }

    /// Record a per-observer refusal. An empty pin set identifies that
    /// observer so migration can freeze it rather than halting the whole run
    /// with `pin_none`.
    pub fn refuse_observer(&mut self, observer: Digest, reason: String, pins: &BTreeSet<Digest>) {
        self.findings.reasons.insert(format!("{observer} {reason}"));
        self.findings.pins.extend(pins);
        if pins.is_empty() {
            self.findings.unassigned = true;
            self.findings.unassigned_observers.entry(observer).or_insert(reason);
        }
    }

    /// Join on Kiln's projected key and variant within one observer. Join
    /// across observers on the original key, so a stale provider cannot
    /// hide behind two different projections of the same declaration.
    pub fn observe(&mut self, mut pre: Image, mut post: Image) {
        if !pre.independent.is_empty() || !post.independent.is_empty() {
            let keys = pre.independent.keys().chain(post.independent.keys()).copied().collect();
            if !gather_names(&mut pre, &keys, true)
                || !gather_names(&mut post, &keys, false)
                || pre.independent != post.independent
            {
                self.refuse("inconsistent independent ABI spellings".into(), &pre.movers);
            }
            self.preexisting.extend(&keys);
            self.independent.extend(keys);
        }
        for (key, before) in pre.groups {
            self.preexisting.insert(key.0);
            let subjects = if before.subjects.is_empty() { &pre.movers } else { &before.subjects };
            let Some(original) = before.original else {
                self.refuse("missing original linkage identity".into(), subjects);
                continue;
            };
            self.preexisting.insert(original);
            let Some(after) = post.groups.remove(&key) else {
                if before.unused_on_use && !before.emission.outside && !before.emission.uncertain {
                    continue;
                }
                self.refuse(
                    format!(
                        "missing post-image ABI variant {} {} {}",
                        key.0,
                        key.2,
                        spellings(&before.names)
                    ),
                    subjects,
                );
                continue;
            };
            let row = self.rows.entry((original, key.1, key.2)).or_default();
            row.held |= !before.unreferenced_declaration || !after.unreferenced_declaration;
            let name_changed = before.names != after.names;
            let changed = name_changed || before.content_deps != after.content_deps;
            if row.before.is_empty() {
                row.before.clone_from(&before.names);
                row.after.clone_from(&after.names);
            } else if row.before != before.names || row.after != after.names {
                row.invalid = Some("inconsistent linkage-name transition");
            }
            if changed {
                row.changed = true;
                row.subjects.extend(subjects);
                if (before.c_linkage || after.c_linkage) && name_changed {
                    row.invalid = Some("changed C linkage");
                } else if before.emission.uncertain || after.emission.uncertain {
                    row.invalid = Some("unresolved provider emission");
                } else if before.emission.outside || after.emission.outside {
                    row.invalid = Some("definition outside the rebuilt world");
                } else if before.provided != before.names && !before.provided.is_empty()
                    || after.provided != after.names && !after.provided.is_empty()
                    || before.provided.is_empty() != after.provided.is_empty()
                {
                    row.invalid = Some("inconsistent provider");
                }
                // An on-use copy may satisfy this command's own uses. It
                // cannot prove that another object can resolve a reference.
                row.needs_object |= before.provided.is_empty() || after.provided.is_empty();
                row.guaranteed |= before.provided == before.names
                    && after.provided == after.names
                    && !before.emission.conditional
                    && !after.emission.conditional;
            }
        }
        for ((key, member, variant), group) in post.groups {
            if !group.created {
                if group.unused_on_use && !group.emission.outside && !group.emission.uncertain {
                    continue;
                }
                self.refuse(
                    format!(
                        "missing pre-image ABI variant {key} {variant} {}",
                        spellings(&group.names)
                    ),
                    &pre.movers,
                );
                continue;
            }
            let row = self.additions.entry((key, member, variant)).or_default();
            if row.after.is_empty() {
                row.after.clone_from(&group.names);
            }
            if row.after != group.names
                || group.emission.uncertain
                || group.emission.outside
                || (!group.provided.is_empty() && group.provided != group.names)
            {
                row.invalid = Some("inconsistent created ABI provider");
            }
            row.needs_object |= group.provided.is_empty();
            row.guaranteed |= group.provided == group.names && !group.emission.conditional;
        }
    }

    #[must_use]
    pub fn finish(self) -> Findings {
        self.finish_with_coverage(true)
    }

    #[must_use]
    pub fn finish_with_coverage(mut self, complete: bool) -> Findings {
        for ((key, _, variant), row) in std::mem::take(&mut self.rows) {
            if !row.changed {
                continue;
            }
            // No object of a complete closed world defines or refers to a
            // declaration that every command saw unreferenced and undefined.
            // Its changed name binds nothing that can be linked here.
            let released = complete && !row.held;
            let missing = row.needs_object && !row.guaranteed && !released;
            if let Some(reason) = row
                .invalid
                .or(self
                    .independent
                    .contains(&key)
                    .then_some("inconsistent independent observation"))
                .or(missing.then_some("no definition in closed world"))
                .or((!complete).then_some("incomplete observer selection"))
            {
                self.refuse(format!("{key} {variant}: {reason}"), &row.subjects);
            }
        }
        for ((key, _, variant), row) in std::mem::take(&mut self.additions) {
            if !complete
                || self.preexisting.contains(&key)
                || row.invalid.is_some()
                || row.after.is_empty()
                || (row.needs_object && !row.guaranteed)
            {
                self.refuse(
                    format!("{key} {variant}: unproved created ABI provider"),
                    &BTreeSet::new(),
                );
            }
        }
        self.findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::abi::Group;
    const TYPE: Digest = Digest([11; 32]);
    const OTHER: Digest = Digest([12; 32]);

    fn image(variant: &str, name: &str, provider: bool, c: bool) -> Image {
        let mut out = Image::default();
        out.movers.extend([TYPE, OTHER]);
        let mut row = Group { original: Some(Digest([1; 32])), c_linkage: c, ..Group::default() };
        row.subjects.insert(TYPE);
        row.names.insert(name.into());
        if provider {
            row.provided.insert(name.into());
        }
        out.groups.insert((Digest([2; 32]), None, variant.into()), row);
        out
    }

    #[test]
    fn wp453_missing_or_stale_definitions_pin_only_the_signature_dependency() {
        for variant in
            ["Ordinary", "VTable", "TypeInfo", "TlsWrapper", "Guard", "Thunk", "D0", "C1"]
        {
            for stale in [false, true] {
                let mut ledger = Ledger::default();
                if stale {
                    ledger.observe(
                        image(variant, "old", true, false),
                        image(variant, "old", true, false),
                    );
                    ledger.observe(
                        image(variant, "old", true, false),
                        image(variant, "new", true, false),
                    );
                }
                ledger.observe(
                    image(variant, "old", false, false),
                    image(variant, "new", false, false),
                );
                let findings = ledger.finish();
                assert_eq!(findings.pins, BTreeSet::from([TYPE]));
                assert!(!findings.unassigned);
            }
        }
    }

    fn unreferenced(name: &str) -> Image {
        let mut out = image("Ordinary", name, false, false);
        out.groups.values_mut().next().unwrap().unreferenced_declaration = true;
        out
    }

    /// WP-453 release rule: no command of a complete closed world defines or
    /// refers to the declaration, so its changed name binds no object here.
    #[test]
    fn wp453_unreferenced_declaration_without_definition_is_released() {
        let mut ledger = Ledger::default();
        ledger.observe(unreferenced("old"), unreferenced("new"));
        ledger.observe(unreferenced("old"), unreferenced("new"));
        let found = ledger.finish();
        assert!(found.reasons.is_empty(), "{found:?}");
        assert!(found.pins.is_empty(), "{found:?}");
    }

    /// The release needs every command. A partial selection cannot show
    /// that no other command refers to the declaration.
    #[test]
    fn wp453_release_requires_the_complete_closed_world() {
        let mut ledger = Ledger::default();
        ledger.observe(unreferenced("old"), unreferenced("new"));
        let found = ledger.finish_with_coverage(false);
        assert!(found.reasons.iter().any(|r| r.contains("no definition in closed world")));
        assert_eq!(found.pins, BTreeSet::from([TYPE]));
    }

    /// A single referring command (either image) holds the declaration: its
    /// object needs the name from a provider outside the closed world.
    #[test]
    fn wp453_one_reference_anywhere_keeps_the_missing_definition_refusal() {
        for (pre_ref, post_ref) in [(true, false), (false, true), (true, true)] {
            let mut ledger = Ledger::default();
            ledger.observe(unreferenced("old"), unreferenced("new"));
            let mut pre = unreferenced("old");
            let mut post = unreferenced("new");
            pre.groups.values_mut().next().unwrap().unreferenced_declaration = !pre_ref;
            post.groups.values_mut().next().unwrap().unreferenced_declaration = !post_ref;
            ledger.observe(pre, post);
            let found = ledger.finish();
            assert!(found.reasons.iter().any(|r| r.contains("no definition in closed world")));
            assert_eq!(found.pins, BTreeSet::from([TYPE]));
        }
    }

    /// The release replaces only the missing-definition reason. A changed C
    /// name or an inconsistent transition still refuses.
    #[test]
    fn wp453_release_never_excuses_an_invalid_transition() {
        let mut c = unreferenced("old");
        c.groups.values_mut().next().unwrap().c_linkage = true;
        let mut ledger = Ledger::default();
        ledger.observe(c, unreferenced("new"));
        assert!(ledger.finish().reasons.iter().any(|r| r.contains("changed C linkage")));
        let mut ledger = Ledger::default();
        ledger.observe(unreferenced("old"), unreferenced("new"));
        ledger.observe(unreferenced("old"), unreferenced("other"));
        let found = ledger.finish();
        assert!(found.reasons.iter().any(|r| r.contains("inconsistent linkage-name transition")));
    }

    #[test]
    fn wp453_providers_must_agree_and_their_definitions_must_be_rebuilt() {
        for outside in [false, true] {
            let mut ledger = Ledger::default();
            let mut pre = image("Ordinary", "old", true, false);
            pre.groups.values_mut().next().unwrap().emission.outside = outside;
            ledger.observe(pre, image("Ordinary", "new", true, false));
            ledger.observe(
                image("Ordinary", "old", false, false),
                image("Ordinary", "new", false, false),
            );
            assert_eq!(ledger.finish().reasons.is_empty(), !outside);
        }
    }

    #[test]
    fn wp453_refuse_observer_records_unassigned_observer_only_when_pins_empty() {
        let mut ledger = Ledger::default();
        let obs_a = Digest([1; 32]);
        let obs_b = Digest([2; 32]);
        ledger.refuse_observer(obs_a, "scoped failure".into(), &BTreeSet::from([TYPE]));
        ledger.refuse_observer(obs_b, "empty pin failure".into(), &BTreeSet::new());
        let findings = ledger.finish();
        assert!(findings.unassigned);
        assert_eq!(findings.pins, BTreeSet::from([TYPE]));
        assert_eq!(findings.unassigned_observers.len(), 1);
        assert_eq!(
            findings.unassigned_observers.get(&obs_b).map(String::as_str),
            Some("empty pin failure")
        );
    }

    #[test]
    fn wp453_partial_world_cannot_certify_a_changed_provider() {
        for (name, accepted) in [("old", true), ("new", false)] {
            let mut ledger = Ledger::default();
            ledger.observe(
                image("Ordinary", "old", true, false),
                image("Ordinary", name, true, false),
            );
            assert_eq!(ledger.finish_with_coverage(false).reasons.is_empty(), accepted);
        }
    }

    #[test]
    fn wp453_unrelated_unknown_emission_does_not_poison_a_proven_change() {
        for (name, accepted) in [("stable", true), ("changed", false)] {
            let mut ledger = Ledger::default();
            let mut uncertain = image("Variable", "stable", false, false);
            uncertain.groups.values_mut().next().unwrap().emission.uncertain = true;
            ledger.observe(uncertain, image("Variable", name, false, false));
            ledger.observe(
                image("Ordinary", "old", true, false),
                image("Ordinary", "new", true, false),
            );
            let result = ledger.finish();
            assert_eq!(result.reasons.is_empty(), accepted);
            if !accepted {
                assert!(result.reasons.iter().any(|s| s.contains("unresolved provider emission")));
            }
        }
    }

    #[test]
    fn wp453_conditional_provider_covers_its_own_uses_only() {
        for other_client in [false, true] {
            let mut ledger = Ledger::default();
            let local = |name| {
                let mut result = image("Ordinary", name, true, false);
                result.groups.values_mut().next().unwrap().emission.conditional = true;
                result
            };
            ledger.observe(local("old"), local("new"));
            if other_client {
                ledger.observe(
                    image("Ordinary", "old", false, false),
                    image("Ordinary", "new", false, false),
                );
            }
            assert_eq!(ledger.finish().reasons.is_empty(), !other_client);
        }
    }

    #[test]
    fn wp453_unchanged_configuration_specific_names_need_no_provider() {
        let mut ledger = Ledger::default();
        for name in ["first", "second"] {
            ledger.observe(
                image("Ordinary", name, false, false),
                image("Ordinary", name, false, false),
            );
        }
        assert!(ledger.finish().reasons.is_empty());
    }

    #[test]
    fn wp453_independence_never_suppresses_exact_name_differences() {
        let mut certified = Image::default();
        let key = Digest([2; 32]);
        certified.independent.insert(key, vec!["old".into()]);
        let mut exact = image("Ordinary", "old", false, false);
        exact.groups.values_mut().next().unwrap().original = Some(key);
        for reverse in [false, true] {
            let mut ledger = Ledger::default();
            let (before, after) = if reverse {
                (exact.clone(), certified.clone())
            } else {
                (certified.clone(), exact.clone())
            };
            ledger.observe(before, after);
            assert!(ledger.finish().reasons.is_empty());
        }
        for changed in [image("Ordinary", "new", true, false), Image::default()] {
            let mut ledger = Ledger::default();
            ledger.observe(certified.clone(), changed);
            assert!(!ledger.finish().reasons.is_empty());
        }
        // A sibling exact set still needs its provider. Sharing an observer
        // with a disjoint certificate cannot turn a missing definition into one.
        let mut pre = certified.clone();
        let mut post = exact.clone();
        for (image, name) in [(&mut pre, "before"), (&mut post, "after")] {
            let mut row = Group { original: Some(OTHER), ..Group::default() };
            row.names.insert(name.into());
            row.subjects.insert(TYPE);
            image.groups.insert((OTHER, None, "Ordinary".into()), row);
        }
        let mut ledger = Ledger::default();
        ledger.observe(pre, post);
        let found = ledger.finish();
        assert_eq!(found.pins, BTreeSet::from([TYPE]));
        assert!(found.reasons.iter().any(|s| s.contains("no definition")));
        // An unchanged command cannot discharge or hide a second command's
        // inconsistent transition, even with a provider in that second one.
        let mut ledger = Ledger::default();
        ledger.observe(certified, exact.clone());
        let mut provider = image("Ordinary", "old", true, false);
        provider.groups.values_mut().next().unwrap().original = Some(key);
        ledger.observe(provider, image("Ordinary", "new", true, false));
        assert!(!ledger.finish().reasons.is_empty());
    }

    #[test]
    fn wp453_created_requires_an_exact_new_entity_and_a_rebuilt_definition() {
        for (declared, provider, existing, passes) in [
            (true, true, false, true),
            (false, true, false, false),
            (true, false, false, false),
            (true, true, true, false),
        ] {
            let mut ledger = Ledger::default();
            let mut post = image("Ordinary", "new", provider, false);
            post.groups.values_mut().next().unwrap().created = declared;
            ledger.observe(Image::default(), post);
            if existing {
                // A different command witnessed this entity with a different
                // entry point. It cannot gain a variant via DECL.created.
                ledger.observe(
                    image("Guard", "old", true, false),
                    image("Guard", "old", true, false),
                );
            }
            assert_eq!(ledger.finish().reasons.is_empty(), passes);
        }
        let mut ledger = Ledger::default();
        let mut post = image("Guard", "new", true, false);
        post.groups.values_mut().next().unwrap().created = true;
        ledger.observe(image("Ordinary", "old", true, false), post);
        assert!(ledger.finish().reasons.iter().any(|s| s.contains("missing post-image")));
    }

    #[test]
    fn wp453_c_linkage_cannot_change_even_with_a_provider() {
        for name in ["old", "new"] {
            let mut ledger = Ledger::default();
            ledger
                .observe(image("Ordinary", "old", true, true), image("Ordinary", name, true, true));
            assert_eq!(ledger.finish().reasons.is_empty(), name == "old");
        }
    }

    #[test]
    fn wp453_no_dependency_receipt_still_needs_exact_names() {
        let mut before = image("Variable", "old", false, false);
        before.groups.values_mut().next().unwrap().subjects.clear();
        for (after, accepted) in [
            (image("Variable", "old", false, false), true),
            (image("Variable", "new", false, false), false),
            (Image::default(), false),
        ] {
            let mut ledger = Ledger::default();
            ledger.observe(before.clone(), after);
            let findings = ledger.finish();
            assert_eq!(findings.reasons.is_empty(), accepted);
            if !accepted {
                assert_eq!(findings.pins, before.movers);
            }
        }
    }

    #[test]
    fn wp453_member_keys_separate_nested_members_in_same_variant() {
        let mut pre = Image::default();
        let mut post = Image::default();
        pre.movers.insert(TYPE);
        post.movers.insert(TYPE);
        let entity = Digest([2; 32]);
        let orig = Digest([1; 32]);
        let m1 = Some(Digest([3; 32]));
        let m2 = Some(Digest([4; 32]));
        for (img, n1, n2) in
            [(&mut pre, "old_ctor_a", "old_ctor_b"), (&mut post, "new_ctor_a", "new_ctor_b")]
        {
            let mut g1 = Group { original: Some(orig), ..Group::default() };
            g1.names.insert(n1.into());
            g1.provided.insert(n1.into());
            g1.subjects.insert(TYPE);
            img.groups.insert((entity, m1, "C1".into()), g1);

            let mut g2 = Group { original: Some(orig), ..Group::default() };
            g2.names.insert(n2.into());
            g2.subjects.insert(TYPE);
            img.groups.insert((entity, m2, "C1".into()), g2);
        }
        // Member m1 is provided while m2 is unprovided: kept separate by member_key,
        // so m2 reports `no definition in closed world` rather than `inconsistent provider`.
        let mut ledger = Ledger::default();
        ledger.observe(pre, post);
        let found = ledger.finish();
        assert!(found.reasons.iter().any(|r| r.contains("no definition")), "{found:?}");
        assert!(found.reasons.iter().all(|r| !r.contains("inconsistent provider")), "{found:?}");
    }

    #[test]
    fn wp453_changed_content_dep_requires_rebuilt_provider_and_pins_subject() {
        let base_subject = Digest([7; 32]);
        let shape = Digest([8; 32]);
        let orig = Digest([9; 32]);
        let make = |dep: &str, provided: bool| {
            let mut img = Image::default();
            img.movers.insert(base_subject);
            let mut g = Group { original: Some(orig), ..Group::default() };
            g.names.insert("_ZTIN6legacy5ShapeE".into());
            g.content_deps.insert(dep.into());
            g.subjects.insert(base_subject);
            if provided {
                g.provided.insert("_ZTIN6legacy5ShapeE".into());
            }
            img.groups.insert((shape, None, "TypeInfo".into()), g);
            img
        };

        // Without an in-world rebuilt provider for Shape's TypeInfo, moving Base pins Base.
        let mut unseen = Ledger::default();
        unseen.observe(make("_ZTIN6legacy4BaseE", false), make("_ZTIN4acme4BaseE", false));
        let found = unseen.finish();
        assert!(!found.reasons.is_empty(), "unseen derived TypeInfo must refuse");
        assert_eq!(found.pins, BTreeSet::from([base_subject]));

        // With an in-world rebuilt provider for Shape's TypeInfo, Base may move cleanly.
        let mut rebuilt = Ledger::default();
        rebuilt.observe(make("_ZTIN6legacy4BaseE", true), make("_ZTIN4acme4BaseE", true));
        assert!(rebuilt.finish().reasons.is_empty());
    }
}
