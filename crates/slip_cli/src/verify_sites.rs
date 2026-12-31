//! Rule S of `spec/verify.md` §4.5 in the verify job (WP-291): a declared
//! change is a site. A `derived_changed` finding on a specialisation's
//! `definition` unit is accepted by outcome, with a reason naming the
//! declared site, when the pattern it was instantiated from holds the site
//! and the specialisation, compared holed at the site, is aligned.
//!
//! The sites are the edit set's in-force `changed` places
//! (`slip_model::editset::Exempt::place`) whose key the run declares
//! changed, read from the store by the overlay's edit set id and checked
//! against its content id. Each valid site outside a carrying write
//! maps through the overlay's own spans. The trees, flat sides and place's
//! condition come from `slip_digest::tree` (the trusted base); this module
//! pairs the two images' answers and folds the result into the tier.

mod places;

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::tree::{
    DeclaredSite, NoSide, PlaceRefusal, SiteSide, Verdict as TreeVerdict, site_place, site_sides,
    site_verdict,
};
use slip_exec::store::{Object, Store};
use slip_model::Counter;
use slip_model::Digest;
use slip_model::declared::Declared;
use slip_model::editset::EditSet;
use slip_model::overlay::{Overlay, OverlayFile};
use slip_model::verdict::{ByOutcome, Finding, FindingKind, Waived, WaivedTemplate};
use slip_verify::outcome;

/// The specialisations Rule S accepts in one observer at most
/// (`08` §9.2 "A budget per site", per observer here): past it, the
/// rest keep their findings.
pub const SPECIALISATION_BUDGET: usize = 256;

/// The cause of a by-outcome key Rule S accepted (section 49, `waived`).
pub const DECLARED_SITE: &str = "declared_site";

/// The refusal of condition 5 when the observer's derived keys differ in
/// their set (a specialisation on one side only; [`decide`]).
pub const ONE_SIDED: &str = "one_sided_specialisation";

/// The declared sites of a run: each in the pre-image's and the
/// post-image's coordinates, by index. Carried sites have only a pre-image.
#[derive(Clone, Debug, Default)]
pub struct Sites {
    pub pre: Vec<DeclaredSite>,
    pub post: Vec<DeclaredSite>,
    /// The indices of the places explicitly declared on each direct holder.
    pub owners: BTreeMap<Digest, Vec<usize>>,
    /// Reading one of these paths in either image prevents acceptance.
    pub invalid_files: BTreeSet<Vec<u8>>,
}

/// The overlay file of `path`.
fn overlay_file<'o>(overlay: &'o Overlay, path: &[u8]) -> Option<&'o OverlayFile> {
    overlay.find(path).map(|i| &overlay.files[i])
}

/// The change of length a span makes (post minus pre).
fn delta(s: &slip_model::overlay::OverlaySpan) -> i128 {
    (i128::from(s.post_hi) - i128::from(s.post_lo)) - (i128::from(s.pre_hi) - i128::from(s.pre_lo))
}

/// `[lo, hi)` of the pre-image mapped to the post-image through `file`'s
/// spans (strictly ascending and disjoint), when an edit lies inside it.
/// `None` when a span straddles either end, or no span lies inside. An
/// insertion exactly at `lo` or at `hi` stays outside the place
/// (fail-closed: its bytes are then outside the hole and the comparison
/// sees them).
pub fn map_place(file: &OverlayFile, lo: u64, hi: u64) -> Option<(u64, u64)> {
    if lo >= hi {
        return None;
    }
    let (mut before_lo, mut before_hi) = (0_i128, 0_i128);
    let mut inside = false;
    for s in &file.spans {
        let straddles = |p: u64| s.pre_lo < p && p < s.pre_hi;
        if straddles(lo) || straddles(hi) {
            return None;
        }
        let insertion_at_hi = s.pre_lo == hi && s.pre_hi == hi;
        if s.pre_hi <= lo {
            before_lo += delta(s);
        }
        if s.pre_hi <= hi && !insertion_at_hi {
            before_hi += delta(s);
        }
        let insertion_at_lo = s.pre_lo == lo && s.pre_hi == lo;
        if lo <= s.pre_lo && s.pre_hi <= hi && !insertion_at_lo && !insertion_at_hi {
            inside = true;
        }
    }
    if !inside {
        return None;
    }
    let post_lo = u64::try_from(i128::from(lo) + before_lo).ok()?;
    let post_hi = u64::try_from(i128::from(hi) + before_hi).ok()?;
    (post_lo < post_hi && post_hi <= file.post.size).then_some((post_lo, post_hi))
}

/// A post-image offset of `file` mapped back to the pre-image through its
/// spans: one inside a span's post bytes maps to the span's pre-image
/// start; any other is shifted by the spans before it.
pub fn map_back(file: Option<&OverlayFile>, post: u32) -> u32 {
    let Some(file) = file else {
        return post;
    };
    let p = u64::from(post);
    let mut shift: i128 = 0;
    for s in &file.spans {
        if s.post_lo < p && p < s.post_hi {
            return u32::try_from(s.pre_lo).unwrap_or(u32::MAX);
        }
        if s.post_hi <= p {
            shift += delta(s);
        }
    }
    u32::try_from(i128::from(p) - shift).unwrap_or(u32::MAX)
}

impl Sites {
    /// Run-wide failures leave neither candidates nor invalid files.
    /// Otherwise constrain only observers of an invalid place's file.
    pub(crate) fn unmappable(
        &self,
        pre: Option<&[slip_model::FileRef]>,
        post: Option<&[slip_model::FileRef]>,
    ) -> bool {
        if self.invalid_files.is_empty() {
            return self.pre.is_empty();
        }
        // A fragment included in an expression contributes to the enclosing
        // file's group. Only the input lists cover that read on both sides.
        let (Some(pre), Some(post)) = (pre, post) else { return true };
        pre.iter().chain(post).any(|input| self.invalid_files.contains(&input.path))
    }
}

/// Rule S condition 1. Derive all places together from the overlay's
/// checked edit set. Only the matching transform request can grant
/// indivisibility. Without it, ungrouped edits remain singletons.
pub fn sites(store: &Store, declared: &Declared, overlay: Option<&Overlay>) -> Sites {
    let Some(overlay) = overlay else { return Sites::default() };
    if !declared.site_scoped() || !declared.rules().is_empty() {
        return Sites::default();
    }
    let Ok(set) = crate::transform::read_checked(
        store,
        Object::EditSet,
        &overlay.edits,
        "the edit set",
        EditSet::from_bytes,
    ) else {
        return Sites::default();
    };
    let indivisible = set.groups.is_empty()
        && set.insertions.groups.is_empty()
        && crate::transform::read_checked(
            store,
            Object::Transform,
            &set.transform,
            "the request",
            slip_model::Transform::from_bytes,
        )
        .is_ok_and(|request| request.indivisible);
    places::collect(&set, overlay, declared.changed(), indivisible)
}

/// What the pre-image's parse gives Rule S: per key its side, and per site
/// its place condition and its label (`<path>:<line>:<column>`).
#[derive(Debug, Default)]
pub struct PreSites {
    pub sides: Vec<(Digest, Result<SiteSide, NoSide>)>,
    pub places: Vec<Result<(), PlaceRefusal>>,
    pub labels: Vec<String>,
}

/// Direct changed holders and derived changes, ascending.
pub fn candidates(findings: &[Finding], sites: &Sites) -> Vec<Digest> {
    let mut keys: Vec<Digest> = findings
        .iter()
        .filter(|f| {
            f.kind == FindingKind::DerivedChanged
                || (f.kind == FindingKind::Changed
                    && f.key.is_some_and(|k| sites.owners.contains_key(&k)))
        })
        .filter_map(|f| f.key)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// Direct holders can use only their own declared sites. A derived
/// definition inherits the pattern's places by written extent.
pub fn restrict_direct(holders: &mut [(Digest, Result<SiteSide, NoSide>)], sites: &Sites) {
    for (key, result) in holders {
        if let Ok(side) = result
            && side.definition.is_none()
        {
            side.held.retain(|(i, _)| sites.owners.get(key).is_some_and(|v| v.contains(i)));
            if side.held.is_empty() {
                *result = Err(NoSide::NoSite);
            }
        }
    }
}

/// Rule S's answer on the pre-image (inside step 4's parse).
pub fn pre_sites(
    input: &slip_digest::Input<'_>,
    tokens: slip_kiln::Tokens<'_>,
    keys: &[Digest],
    sites: &[DeclaredSite],
) -> PreSites {
    if keys.is_empty() || sites.is_empty() {
        return PreSites::default();
    }
    let found = site_sides(input, tokens, keys, sites, None);
    if found.iter().all(|(_, s)| s.is_err()) {
        return PreSites { sides: found, ..PreSites::default() };
    }
    let places = sites.iter().map(|s| site_place(input, tokens, s)).collect();
    let labels = sites.iter().map(|s| label(input, s)).collect();
    PreSites { sides: found, places, labels }
}

/// `<path>:<line>:<column>` of `site` in `input` (1-based, by bytes).
fn label(input: &slip_digest::Input<'_>, site: &DeclaredSite) -> String {
    let path = crate::image::show_path(&site.file);
    let bytes = input
        .sm
        .file_ids()
        .find(|&f| (input.subject_path)(f) == site.file)
        .and_then(|f| input.sm.original_bytes(f));
    let Some(bytes) = bytes else {
        return path;
    };
    let upto = &bytes[..(site.lo as usize).min(bytes.len())];
    let line = upto.split(|&b| b == b'\n').count();
    let column = upto.len() - upto.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1) + 1;
    format!("{path}:{line}:{column}")
}

/// Rule S's answer on the post-image (a parse of its own, step 5).
pub fn post_sites(
    input: &slip_digest::Input<'_>,
    tokens: slip_kiln::Tokens<'_>,
    pre: &PreSites,
    sites: &Sites,
    overlay: &Overlay,
) -> PostSites {
    let keys: Vec<Digest> = pre.sides.iter().filter(|(_, s)| s.is_ok()).map(|(k, _)| *k).collect();
    let bases: BTreeMap<Digest, (u32, u32)> = pre
        .sides
        .iter()
        .filter_map(|(k, s)| {
            s.as_ref().ok().map(|s| {
                (
                    *k,
                    (
                        s.entity.base_offset,
                        s.definition.as_ref().map_or(0, |tree| tree.base_offset),
                    ),
                )
            })
        })
        .collect();
    let back = |path: &[u8], post: u32| map_back(overlay_file(overlay, path), post);
    let mut found = site_sides(input, tokens, &keys, &sites.post, Some((&back, &bases)));
    restrict_direct(&mut found, sites);
    let places = sites.post.iter().map(|s| site_place(input, tokens, s)).collect();
    (found, places)
}

/// What Rule S decided in one observer.
#[derive(Debug, Default)]
pub struct Decided {
    /// The accepted keys, each with the sites it holds.
    pub accepted: BTreeMap<Digest, Vec<usize>>,
    /// The keys whose specialisation holds a declared site on both sides
    /// with the holed half not differing, and that Rule S did not accept:
    /// the `consequence` label (§7.4), ascending.
    pub consequences: Vec<Digest>,
    /// Per reason, the keys Rule S did not accept although their
    /// specialisation holds a site (counter `verify.sites.refused.<reason>`).
    pub refused: BTreeMap<String, u64>,
    /// Paired keys refused for a pack when at least one image has
    /// an incomplete ownership walk. Each pair counts once.
    pub pack_unplaced: u64,
    /// Per site label, the accepted keys (section 49's `waived`).
    pub by_site: BTreeMap<String, u64>,
    /// Per pattern, the accepted keys (section 49's `templates`).
    pub templates: BTreeMap<String, u64>,
}

/// What the post-image's parse gives Rule S ([`post_sites`]).
pub type PostSites = (Vec<(Digest, Result<SiteSide, NoSide>)>, Vec<Result<(), PlaceRefusal>>);

/// Rule S's decision per key from both images' answers. A key is
/// accepted when both images give it a side holding the same sites, every
/// site's place holds condition 4 on both images, and the verdict of
/// [`site_verdict`] is aligned, within [`SPECIALISATION_BUDGET`]. A key
/// whose holed comparison is aligned and that is not accepted (a place
/// that fails condition 4, or past the budget) is the `consequence` label
/// (§7.4): its only difference is inside a declared site, though Rule S
/// cannot vouch for what the site's new content does there. A difference
/// outside the hole, or a refused comparison, is never labelled.
///
/// `one_sided` is the observer's count of derived keys on one side only
/// (§4 step 3, `verify.derived.only_pre` plus `only_post`): condition 5.
/// An edit that makes the observer instantiate a specialisation it did
/// not, or stop instantiating one, is no finding of step 3 unless the
/// unit is emitted, and no hole excuses it (08 §9.2), so while it is not
/// 0 nothing is accepted (`one_sided_specialisation`, never labelled).
pub fn decide(pre: &PreSites, post: Option<&PostSites>, one_sided: u64) -> Decided {
    let mut d = Decided::default();
    // When every maximal site was carried, no post parse is needed.
    for (_, side) in &pre.sides {
        if let Err(e @ NoSide::CarriedPlace) = side {
            *d.refused.entry(e.name().to_owned()).or_default() += 1;
        }
    }
    let Some((post_sides, post_places)) = post else {
        return d;
    };
    let post_of: BTreeMap<Digest, &Result<SiteSide, NoSide>> =
        post_sides.iter().map(|(k, s)| (*k, s)).collect();
    let mut specialisations = 0;
    for (key, side) in &pre.sides {
        let Ok(pre_side) = side else {
            continue;
        };
        let post_side = match post_of.get(key) {
            Some(Ok(s)) => s,
            Some(Err(e)) => {
                *d.refused.entry(e.name().to_owned()).or_default() += 1;
                continue;
            }
            None => {
                *d.refused.entry("one_side".to_owned()).or_default() += 1;
                continue;
            }
        };
        let direct = pre_side.definition.is_none();
        d.pack_unplaced += u64::from(pre_side.pack_unplaced || post_side.pack_unplaced);
        let place = pre_side.body.err().or(post_side.body.err()).or_else(|| {
            pre_side.held.iter().find_map(|&(i, _)| {
                let pre = pre.places.get(i).copied().unwrap_or(Err(PlaceRefusal::NoNode));
                let post = post_places.get(i).copied().unwrap_or(Err(PlaceRefusal::NoNode));
                pre.err().or(post.err())
            })
        });
        let verdict = site_verdict(pre_side, post_side);
        // A repeated extent in a fold can also be unaligned. Prefer the
        // definition-wide reason, keeping the consequence label exclusive
        // to aligned comparisons.
        if place == Some(PlaceRefusal::Pack) && !matches!(verdict, TreeVerdict::Aligned) {
            *d.refused.entry(PlaceRefusal::Pack.name().to_owned()).or_default() += 1;
            continue;
        }
        let reason = match verdict {
            // A difference outside the hole, or nothing compared: no label.
            TreeVerdict::HoledDiffers => {
                *d.refused.entry("holed_differs".to_owned()).or_default() += 1;
                continue;
            }
            TreeVerdict::DerivedDiffers => {
                *d.refused.entry("derived_differs".to_owned()).or_default() += 1;
                continue;
            }
            TreeVerdict::Refused(r) => {
                *d.refused.entry(refusal_name(r)).or_default() += 1;
                continue;
            }
            TreeVerdict::Aligned => match place {
                Some(p) => p.name().to_owned(),
                None if one_sided > 0 => {
                    *d.refused.entry(ONE_SIDED.to_owned()).or_default() += 1;
                    continue;
                }
                None if !direct && specialisations >= SPECIALISATION_BUDGET => "budget".to_owned(),
                None => {
                    let held: Vec<usize> = pre_side.held.iter().map(|&(i, _)| i).collect();
                    for &i in &held {
                        let l = pre.labels.get(i).cloned().unwrap_or_default();
                        *d.by_site.entry(l).or_default() += 1;
                    }
                    *d.templates.entry(pre_side.template.clone()).or_default() += 1;
                    if !direct {
                        specialisations += 1;
                    }
                    d.accepted.insert(*key, held);
                    continue;
                }
            },
        };
        *d.refused.entry(reason).or_default() += 1;
        if !direct {
            d.consequences.push(*key);
        }
    }
    d.consequences.sort_unstable();
    d
}

/// The counters of §7.2 for Rule S: `verify.sites.accepted` (`accepted`
/// findings), `verify.sites.pack_unplaced` and `verify.sites.refused.<reason>`,
/// each only when nonzero.
pub fn counters(accepted: u64, decided: &Decided) -> Vec<Counter> {
    let mut v = Vec::new();
    if accepted > 0 {
        let name = slip_verify::run::SITES_ACCEPTED_COUNTER.to_owned();
        v.push(Counter { name, value: accepted });
    }
    if decided.pack_unplaced > 0 {
        v.push(Counter {
            name: "verify.sites.pack_unplaced".to_owned(),
            value: decided.pack_unplaced,
        });
    }
    for (reason, &value) in &decided.refused {
        let name = format!("{}{reason}", slip_verify::run::SITES_REFUSED_PREFIX);
        v.push(Counter { name, value });
    }
    v
}

/// The name of a tree verdict's refusal in a counter.
fn refusal_name(r: slip_digest::tree::Refusal) -> String {
    use slip_digest::tree::{Refusal, TreeError};
    match r {
        Refusal::Flat(_) | Refusal::Tree(TreeError::Indeterminate(_)) => "indeterminate".to_owned(),
        Refusal::Mispaired(_) => "mispaired".to_owned(),
        Refusal::Tree(TreeError::Unaligned) => "unaligned".to_owned(),
        Refusal::Tree(TreeError::OutOfBounds) => "out_of_bounds".to_owned(),
        Refusal::Tree(_) => "tree".to_owned(),
    }
}

/// The tier of §4 step 5 with Rule S: the findings Rule S accepted are
/// waived by outcome under [`DECLARED_SITE`], one entry per site, and
/// `rest` (the others) go through the tier as before (`tier`, `None` when
/// there is none). Without an accepted finding, `tier(findings)`.
pub fn tier_with_sites(
    findings: &[Finding],
    decided: &Decided,
    tier: impl FnOnce(&[Finding]) -> Option<Result<ByOutcome, outcome::Refused>>,
) -> Option<Result<ByOutcome, outcome::Refused>> {
    let (accepted, rest) = split(findings, decided);
    if accepted == 0 {
        return tier(findings);
    }
    let mut b = match tier(&rest) {
        None => ByOutcome {
            keys: 0,
            waived: Vec::new(),
            templates: Vec::new(),
            templates_more: 0,
            nominations: Vec::new(),
        },
        Some(Ok(b)) => b,
        Some(Err(r)) => return Some(Err(r)),
    };
    b.keys += accepted;
    let clip = |s: &str| slip_model::formats::clip_message(s).to_owned();
    for (site, &n) in &decided.by_site {
        let (cause, kind) = (DECLARED_SITE.to_owned(), clip(site));
        match b.waived.iter_mut().find(|w| w.cause == cause && w.kind == kind) {
            Some(w) => w.keys += n,
            None => b.waived.push(Waived { cause, kind, keys: n }),
        }
    }
    b.waived.sort_by(|x, y| (&x.cause, &x.kind).cmp(&(&y.cause, &y.kind)));
    for (name, &n) in &decided.templates {
        let name = outcome::clip_template(name);
        match b.templates.iter_mut().find(|t| t.name == name) {
            Some(t) => t.keys += n,
            None => b.templates.push(WaivedTemplate { name, keys: n }),
        }
    }
    b.templates.sort_by(|x, y| y.keys.cmp(&x.keys).then_with(|| x.name.cmp(&y.name)));
    let max = ByOutcome::TEMPLATES_MAX;
    if b.templates.len() > max {
        b.templates_more += (b.templates.len() - max) as u64;
        b.templates.truncate(max);
    }
    Some(Ok(b))
}

/// How many findings Rule S accepted, and the others.
pub fn split(findings: &[Finding], decided: &Decided) -> (u64, Vec<Finding>) {
    let is = |f: &Finding| {
        matches!(f.kind, FindingKind::DerivedChanged | FindingKind::Changed)
            && f.key.is_some_and(|k| decided.accepted.contains_key(&k))
    };
    let n = findings.iter().filter(|f| is(f)).count() as u64;
    (n, findings.iter().filter(|f| !is(f)).cloned().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::FileRef;

    /// The rows of the tier and those of the declared sites have one form of a long
    /// name (`spec/model.md` §8, section 49): one name is one row, two names are two.
    #[test]
    fn wp1042_long_templates_of_the_tier_and_of_the_sites_have_one_form() {
        let long = "H".repeat(4200);
        let [a, b] = ["_a", "_b"].map(|end| format!("{long}{end}"));
        let finding = |key| Finding {
            kind: FindingKind::DerivedChanged,
            key: Some(Digest([key; 32])),
            file: Vec::new(),
            pre: None,
            post: None,
            name: String::new(),
            location: None,
        };
        let decided = Decided {
            accepted: [1, 2].map(|key| (Digest([key; 32]), vec![0])).into(),
            by_site: [("site".to_owned(), 2)].into(),
            templates: [(a.clone(), 1), (b.clone(), 1)].into(),
            ..Decided::default()
        };
        let row = |name: &str, keys| WaivedTemplate { name: outcome::clip_template(name), keys };
        let tier = |rest: &[Finding]| {
            assert_eq!(rest.len(), 1);
            Some(Ok(ByOutcome {
                keys: 1,
                waived: Vec::new(),
                templates: vec![row(&a, 1)],
                templates_more: 0,
                nominations: Vec::new(),
            }))
        };
        let got = tier_with_sites(&[1, 2, 3].map(finding), &decided, tier).unwrap().unwrap();
        assert_eq!((got.keys, got.templates), (3, vec![row(&a, 2), row(&b, 1)]));
    }

    #[test]
    fn wp478_scope_includes_a_fragment_read_in_either_image() {
        let inputs =
            |path: &[u8]| [FileRef { path: path.to_vec(), size: 23, content: Digest([1; 32]) }];
        let (a, b) = (inputs(b"/frag.inc"), inputs(b"/other.cpp"));
        let mut sites = Sites::default();
        assert!(sites.unmappable(Some(&b), Some(&b)));
        sites.invalid_files.insert(b"/frag.inc".to_vec());
        assert!(sites.unmappable(Some(&a), Some(&b)));
        assert!(sites.unmappable(Some(&b), Some(&a)));
        assert!(!sites.unmappable(Some(&b), Some(&b)));
        assert!(sites.unmappable(None, Some(&b)));
        assert!(sites.unmappable(Some(&b), None));
    }
}
