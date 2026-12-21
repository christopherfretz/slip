//! WP-515. Match the original directive and uses through unchanged overlay
//! ranges. All lookup, selection and using-chain facts are Kiln's.
use slip_digest::{
    DirectiveOccurrence,
    nominations::{Source, Use},
};
use slip_model::{Digest, overlay::Overlay, verdict::DirectiveSite};
use std::collections::{BTreeMap, BTreeSet};

fn mapped(overlay: &Overlay, site: &Source) -> Option<Source> {
    let Some(at) = overlay.find(&site.file) else {
        return Some(site.clone());
    };
    let file = &overlay.files[at];
    if file.spans.is_empty() && file.pre != file.post {
        return None;
    }
    let (lo, hi) = file.kept_post_range(site.lo, site.hi)?;
    Some(Source { file: site.file.clone(), lo, hi })
}

fn inserted(overlay: &Overlay, site: &Source) -> bool {
    let Some(at) = overlay.find(&site.file) else { return false };
    overlay.files[at]
        .spans
        .iter()
        .any(|s| s.pre_lo == s.pre_hi && s.post_lo <= site.lo && site.hi <= s.post_hi)
}

fn compare(
    a: &Use,
    b: &Use,
    overlay: &Overlay,
    created: &[Digest],
) -> Result<Option<Digest>, &'static str> {
    if a.selected != b.selected
        || (a.selected.is_some() && (a.supplied != b.supplied || a.supplied.is_empty()))
    {
        return Err("supplied entity differs");
    }
    if a.selected.is_none() && (a.found.is_empty() || a.found != b.found) {
        return Err("definition candidates differ");
    }
    if a.outcome.is_empty() || a.outcome != b.outcome {
        return Err("use outcome differs");
    }
    let mut unchanged = BTreeSet::new();
    for (key, s) in &a.routes {
        unchanged.insert((*key, mapped(overlay, s).ok_or("using declaration was edited")?));
    }
    let mut alias = None;
    for (key, s) in &b.routes {
        if unchanged.remove(&(*key, s.clone())) {
            continue;
        }
        if created.binary_search(key).is_err() || !inserted(overlay, s) {
            return Err("using declaration was not created and advertised");
        }
        alias = Some(*key);
    }
    if !unchanged.is_empty() {
        return Err("using declaration disappeared");
    }
    if a.found != b.found {
        return alias.map(Some).ok_or("changed candidates without an advertised using");
    }
    Ok(None)
}

fn failure(site: &Source, reason: &str) -> String {
    format!("witness {}@{}..{} ({reason})", String::from_utf8_lossy(&site.file), site.lo, site.hi)
}

pub(super) fn unavailable(after: &[DirectiveOccurrence], reason: &str) -> String {
    if let Some(site) = after.iter().find_map(|d| d.gap.as_ref()) {
        return failure(site, reason);
    }
    let site = &after[0].site;
    format!(
        "witness at {}:{}:{} ({reason})",
        String::from_utf8_lossy(&site.file),
        site.line,
        site.column
    )
}

pub(super) fn same(
    before: &[DirectiveOccurrence],
    after: &[DirectiveOccurrence],
    overlay: &Overlay,
    created: &[Digest],
) -> Result<Vec<DirectiveSite>, String> {
    let mut matched = Vec::new();
    for (left, right) in before.iter().zip(after) {
        let (Some(a), Some(b)) = (&left.evidence, &right.evidence) else {
            return Err(unavailable(std::slice::from_ref(right), "route unavailable"));
        };
        if mapped(overlay, &a.directive).as_ref() != Some(&b.directive) {
            return Err(failure(&b.directive, "directive changed"));
        }
        let mut pending = BTreeMap::new();
        for u in a
            .uses
            .as_ref()
            .map_err(|s| failure(s.as_ref().unwrap_or(&a.directive), "inexact pre-image route"))?
        {
            let at = mapped(overlay, &u.site).ok_or_else(|| failure(&u.site, "edited use"))?;
            if pending.insert((at, u.role), u).is_some() {
                return Err(failure(&u.site, "ambiguous use"));
            }
        }
        let mut site = right.site.clone();
        for v in b
            .uses
            .as_ref()
            .map_err(|s| failure(s.as_ref().unwrap_or(&b.directive), "inexact post-image route"))?
        {
            let u = pending
                .remove(&(v.site.clone(), v.role))
                .ok_or_else(|| failure(&v.site, "post-image only"))?;
            if let Some(alias) = compare(u, v, overlay, created).map_err(|r| failure(&v.site, r))? {
                site.widened.push(alias);
            }
            site.witnesses += 1;
        }
        if let Some(u) = pending.values().next() {
            return Err(failure(&u.site, "pre-image only"));
        }
        matched.push(site);
    }
    if !matched.iter().any(|s| s.witnesses > 0) {
        return Err("witness list missing".into());
    }
    matched.sort_unstable();
    Ok(matched)
}

#[cfg(test)]
mod tests {
    use super::super::{Directives, cleared_nominations};
    use super::*;
    use slip_digest::{NominationWitnesses as Witness, nominations::Evidence};
    use slip_model::{
        overlay::{Content, OverlayFile, OverlaySpan},
        verdict::{Finding, FindingKind},
    };

    fn d(b: u8) -> Digest {
        Digest([b; 32])
    }

    fn image() -> Overlay {
        Overlay {
            edits: d(1),
            files: vec![OverlayFile {
                path: b"/s/def.h".to_vec(),
                pre: Content { size: 40, content: d(2) },
                post: Content { size: 60, content: d(3) },
                spans: vec![OverlaySpan { pre_lo: 0, pre_hi: 0, post_lo: 0, post_hi: 20 }],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        }
    }

    #[test]
    fn wp515_a_created_route_must_fit_wholly_inside_an_insertion_in_its_file() {
        let mut overlay = image();
        let mut site = alias(10).1;
        let span = OverlaySpan { pre_lo: 10, pre_hi: 10, post_lo: 10, post_hi: 30 };
        overlay.files[0].spans = vec![span];
        assert!(inserted(&overlay, &site));
        site.lo -= 1;
        assert!(!inserted(&overlay, &site));
        site.lo += 1;
        site.hi = 31;
        assert!(!inserted(&overlay, &site));
        site.hi = 30;
        assert!(inserted(&overlay, &site));
        overlay.files[0].spans[0].pre_hi += 1;
        overlay.files[0].post.size -= 1;
        assert!(!inserted(&overlay, &site));
        site.file = b"/s/other.h".to_vec();
        assert!(!inserted(&overlay, &site));
    }

    #[test]
    fn wp515_unchanged_route_requires_byte_identity_without_spans() {
        // An existing using-declaration at the same offsets on both sides,
        // with no other lookup or added alias to mask this refusal.
        let mut before = use_of_choose();
        before.routes.insert(alias(10));
        let mut overlay = image();
        let file = &mut overlay.files[0];
        file.spans.clear();
        file.post = file.pre.clone();
        assert_eq!(compare(&before, &before, &overlay, &[]), Ok(None));
        overlay.files[0].post.content = d(3);
        assert_eq!(compare(&before, &before, &overlay, &[]), Err("using declaration was edited"));
    }

    fn use_of_choose() -> Use {
        Use {
            site: Source { file: b"/s/gen.inc".to_vec(), lo: 10, hi: 16 },
            role: 1,
            selected: Some(d(4)),
            supplied: BTreeSet::from([d(5)]),
            found: BTreeSet::from([d(5), d(6)]),
            outcome: vec![(d(7), d(8)), (d(9), d(10))],
            routes: BTreeSet::new(),
        }
    }

    #[test]
    fn wp515_same_spelling_and_selection_do_not_pair_a_different_supplier() {
        let a = use_of_choose();
        let mut b = a.clone();
        b.supplied = BTreeSet::from([d(6)]);
        assert_eq!(compare(&a, &b, &image(), &[]), Err("supplied entity differs"));
    }

    #[test]
    fn wp515_specialisation_and_every_use_outcome_must_agree() {
        let a = use_of_choose();
        let mut b = a.clone();
        b.selected = Some(d(11));
        assert_eq!(compare(&a, &b, &image(), &[]), Err("supplied entity differs"));
        for i in 0..a.outcome.len() {
            let mut b = a.clone();
            b.outcome[i].1 = d(12);
            assert_eq!(compare(&a, &b, &image(), &[]), Err("use outcome differs"));
        }
        b.outcome.clear();
        assert_eq!(compare(&b, &b, &image(), &[]), Err("use outcome differs"));
    }

    fn alias(lo: u64) -> (Digest, Source) {
        (d(13), Source { file: b"/s/def.h".to_vec(), lo, hi: lo + 10 })
    }

    #[test]
    fn wp515_a_new_using_needs_both_the_inserted_range_and_advertisement() {
        let a = use_of_choose();
        let mut b = a.clone();
        b.routes.insert(alias(2));
        assert!(compare(&a, &b, &image(), &[]).is_err());
        assert_eq!(compare(&a, &b, &image(), &[d(13)]), Ok(None));
        b.routes = BTreeSet::from([alias(22)]);
        assert!(compare(&a, &b, &image(), &[d(13)]).is_err());
    }

    #[test]
    fn wp515_definition_uses_require_every_candidate_in_both_directions() {
        let mut a = use_of_choose();
        a.selected = None;
        a.supplied.clear();
        let mut b = a.clone();
        b.routes.insert(alias(2));
        assert_eq!(compare(&a, &b, &image(), &[d(13)]), Ok(None));
        b.found.remove(&d(6));
        assert_eq!(compare(&a, &b, &image(), &[d(13)]), Err("definition candidates differ"));
        b.found.insert(d(6));
        b.found.insert(d(14));
        assert_eq!(compare(&a, &b, &image(), &[d(13)]), Err("definition candidates differ"));
    }

    fn occurrence(uses: Vec<Use>) -> DirectiveOccurrence {
        DirectiveOccurrence {
            whole: d(1),
            moved_parent: false,
            site: DirectiveSite {
                witnesses: 0,
                widened: vec![],
                file: b"/s/a.cpp".to_vec(),
                line: 1,
                column: 1,
            },
            gap: None,
            evidence: Some(Evidence {
                directive: Source { file: b"/s/a.cpp".to_vec(), lo: 1, hi: 22 },
                uses: Ok(uses),
            }),
        }
    }

    #[test]
    fn wp515_witnesses_pair_once_by_unchanged_use_and_role() {
        let u = use_of_choose();
        let a = [occurrence(vec![u.clone()])];
        let empty = [occurrence(vec![])];
        let check = |l: &[_], r: &[_]| same(l, r, &image(), &[]);
        assert_eq!(check(&a, &a).unwrap()[0].witnesses, 1);
        assert!(check(&a, &empty).unwrap_err().contains("pre-image only"));
        assert!(check(&empty, &a).unwrap_err().contains("post-image only"));
        assert!(check(&empty, &empty).is_err());
        let both = [occurrence(vec![u.clone(), u.clone()])];
        assert!(check(&both, &both).unwrap_err().contains("ambiguous use"));
        let mut v = u.clone();
        v.role += 1;
        assert!(check(&a, &[occurrence(vec![v])]).is_err());
        let mut v = u.clone();
        v.site.lo += 1;
        assert!(check(&a, &[occurrence(vec![v])]).is_err());
        let mut gap = occurrence(vec![]);
        gap.evidence.as_mut().unwrap().uses = Err(Some(u.site));
        assert!(check(&a, &[gap]).unwrap_err().contains("/s/gen.inc@10..16"));
    }

    #[test]
    fn wp515_inexact_or_missing_wp255_answer_cannot_use_otherwise_equal_records() {
        let finding = |kind, key| Finding {
            kind,
            key: Some(d(key)),
            file: b"/s/a.cpp".to_vec(),
            pre: None,
            post: None,
            name: String::new(),
            location: None,
        };
        let findings = [finding(FindingKind::Removed, 1), finding(FindingKind::Added, 2)];
        let side = |k| Directives::from([(d(k), Some(vec![occurrence(vec![use_of_choose()])]))]);
        let check = |answers: &[_]| {
            cleared_nominations(&findings, &side(1), &side(2), answers, Some((&image(), &[])))
                .accepted
        };
        assert_eq!(check(&[(d(2), Witness::Witnessed(1))]).len(), 1);
        assert!(check(&[(d(2), Witness::Unknown(vec![]))]).is_empty());
        assert!(check(&[]).is_empty());
    }

    #[test]
    fn wp515_matching_empty_sets_are_not_evidence_of_supply() {
        let mut u = use_of_choose();
        u.supplied.clear();
        assert_eq!(compare(&u, &u, &image(), &[]), Err("supplied entity differs"));
        u.selected = None;
        assert_eq!(compare(&u, &u, &image(), &[]), Ok(None));
        u.found.clear();
        assert_eq!(compare(&u, &u, &image(), &[]), Err("definition candidates differ"));
    }

    #[test]
    fn wp515_candidate_change_needs_a_new_using_on_this_route() {
        let mut a = use_of_choose();
        a.routes.insert(alias(2));
        let mut b = a.clone();
        // The old using is still present, shifted by the insertion.
        b.routes = BTreeSet::from([alias(22)]);
        assert_eq!(compare(&a, &b, &image(), &[]), Ok(None));
        let added = d(14);
        b.found.insert(d(15));
        assert_eq!(
            compare(&a, &b, &image(), &[added]),
            Err("changed candidates without an advertised using")
        );
        b.routes.insert((added, alias(2).1));
        assert_eq!(compare(&a, &b, &image(), &[added]), Ok(Some(added)));
        // Even the advertised introduction cannot replace an old route.
        b.routes.remove(&alias(22));
        assert_eq!(compare(&a, &b, &image(), &[added]), Err("using declaration disappeared"));
    }

    #[test]
    fn wp515_the_directive_and_use_must_both_map_through_kept_bytes() {
        let a = [occurrence(vec![use_of_choose()])];
        let mut b = a.clone();
        let mut overlay = image();
        overlay.files[0].path = a[0].site.file.clone();
        let refusal = same(&a, &b, &overlay, &[]).unwrap_err();
        assert_eq!(refusal, "witness /s/a.cpp@1..22 (directive changed)");
        let directive = &mut b[0].evidence.as_mut().unwrap().directive;
        directive.lo += 20;
        directive.hi += 20;
        assert_eq!(same(&a, &b, &overlay, &[]).unwrap()[0].witnesses, 1);

        // One replaced byte inside the token, preserving both offsets.
        let file = &mut overlay.files[0];
        file.path = b"/s/gen.inc".to_vec();
        file.post.size = file.pre.size;
        file.spans[0] = OverlaySpan { pre_lo: 12, pre_hi: 13, post_lo: 12, post_hi: 13 };
        overlay.validate().unwrap();
        assert_eq!(
            same(&a, &a, &overlay, &[]).unwrap_err(),
            "witness /s/gen.inc@10..16 (edited use)"
        );
    }

    #[test]
    fn wp515_one_missing_or_inexact_route_refuses_the_whole_pair() {
        let u = use_of_choose();
        let mut before = [occurrence(vec![u.clone()]), occurrence(vec![u.clone()])];
        let second = &mut before[1];
        second.site.line = 2;
        let directive = &mut second.evidence.as_mut().unwrap().directive;
        directive.lo += 24;
        directive.hi += 24;
        let mut after = before.clone();
        let check = |a: &[_], b: &[_]| same(a, b, &image(), &[]).unwrap_err();
        assert_eq!(same(&before, &after, &image(), &[]).unwrap().len(), 2);
        after[1].evidence = None;
        assert_eq!(check(&after, &before), "witness at /s/a.cpp:2:1 (route unavailable)");
        after[1].gap = Some(u.site.clone());
        assert_eq!(check(&before, &after), "witness /s/gen.inc@10..16 (route unavailable)");
        after = before.clone();
        after[1].evidence.as_mut().unwrap().uses = Err(Some(u.site));
        assert_eq!(check(&after, &before), "witness /s/gen.inc@10..16 (inexact pre-image route)");
        assert_eq!(check(&before, &after), "witness /s/gen.inc@10..16 (inexact post-image route)");
        // Kiln can report an inexact route without a locatable lookup.
        after[1].evidence.as_mut().unwrap().uses = Err(None);
        assert_eq!(check(&after, &before), "witness /s/a.cpp@25..46 (inexact pre-image route)");
        assert_eq!(check(&before, &after), "witness /s/a.cpp@25..46 (inexact post-image route)");
    }
}
