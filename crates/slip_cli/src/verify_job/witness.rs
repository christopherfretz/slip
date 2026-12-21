//! WP-515. Match the original directive and uses through unchanged overlay
//! ranges. All lookup, selection and using-chain facts are Kiln's.
use slip_digest::{
    DirectiveOccurrence,
    nominations::{Source, Use},
};
use slip_model::{Digest, overlay::Overlay, verdict::DirectiveSite};
use std::collections::{BTreeMap, BTreeSet};

fn mapped(overlay: &Overlay, site: &Source) -> Option<Source> {
    let Ok(at) = overlay.files.binary_search_by(|f| f.path.cmp(&site.file)) else {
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
    let Ok(at) = overlay.files.binary_search_by(|f| f.path.cmp(&site.file)) else { return false };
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
    if a.selected != b.selected || a.supplied != b.supplied || a.supplied.is_empty() {
        return Err("supplied entity differs");
    }
    if a.selected.is_none() && a.found != b.found {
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

pub(super) fn same(
    before: &[DirectiveOccurrence],
    after: &[DirectiveOccurrence],
    overlay: &Overlay,
    created: &[Digest],
) -> Result<Vec<DirectiveSite>, String> {
    let mut matched = Vec::new();
    for (left, right) in before.iter().zip(after) {
        let (Some(a), Some(b)) = (&left.evidence, &right.evidence) else {
            return Err("witness route unavailable".into());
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
