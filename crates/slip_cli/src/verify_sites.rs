//! Rule S of `spec/verify.md` §4.5 in the verify job (WP-291): a declared
//! change is a site. A `derived_changed` finding on a specialisation's
//! `definition` unit is accepted by outcome, with a reason naming the
//! declared site, when the pattern it was instantiated from holds the site
//! and the specialisation, compared holed at the site, is aligned.
//!
//! The sites are the edit set's in-force `changed` places
//! (`slip_model::editset::Exempt::place`) whose key the run declares
//! changed, read from the store by the overlay's edit set id and checked
//! against its content id; each is mapped to the post-image through the
//! overlay's own spans. The trees, the flat sides and the place's
//! condition come from `slip_digest::tree` (the trusted base); this module
//! pairs the two images' answers and folds the result into the tier.

use std::collections::BTreeMap;

use slip_digest::tree::{
    DeclaredSite, NoSide, PlaceRefusal, SiteSide, Verdict as TreeVerdict, site_place, site_sides,
    site_verdict,
};
use slip_exec::store::{Object, Store};
use slip_model::Digest;
use slip_model::declared::Declared;
use slip_model::editset::EditSet;
use slip_model::overlay::{Overlay, OverlayFile};
use slip_model::Counter;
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
/// post-image's coordinates, by index.
#[derive(Clone, Debug, Default)]
pub struct Sites {
    pub pre: Vec<DeclaredSite>,
    pub post: Vec<DeclaredSite>,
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

/// The run's declared sites (Rule S condition 1): none unless the rule
/// table is empty, the run declares a change, and the edit set the
/// overlay names is in `store` under its content id. A place whose key
/// the run does not declare changed, that is not in force, or that no
/// span of the overlay lies in, is no site.
pub fn sites(store: &Store, declared: &Declared, overlay: Option<&Overlay>) -> Sites {
    let mut out = Sites::default();
    let Some(overlay) = overlay else {
        return out;
    };
    if !declared.rules().is_empty() || declared.changed().is_empty() {
        return out;
    }
    let Ok(Some(bytes)) = store.read_object(Object::EditSet, &overlay.edits) else {
        return out;
    };
    if slip_model::formats::content_id(&bytes).ok() != Some(overlay.edits) {
        return out;
    }
    let Ok(set) = EditSet::from_bytes(&bytes) else {
        return out;
    };
    for c in &set.changed {
        if !c.in_force || declared.changed().binary_search(&c.key).is_err() {
            continue;
        }
        let Some(file) = usize::try_from(c.place.file).ok().and_then(|i| set.files.get(i)) else {
            continue;
        };
        let Some(of) = overlay_file(overlay, &file.path) else {
            continue;
        };
        if of.pre.content != file.content || of.pre.size != file.size {
            continue;
        }
        let Some((plo, phi)) = map_place(of, c.place.lo, c.place.hi) else {
            continue;
        };
        let (Ok(lo), Ok(hi), Ok(plo), Ok(phi)) = (
            u32::try_from(c.place.lo),
            u32::try_from(c.place.hi),
            u32::try_from(plo),
            u32::try_from(phi),
        ) else {
            continue;
        };
        let pre = DeclaredSite { file: file.path.clone(), lo, hi };
        if out.pre.contains(&pre) {
            continue;
        }
        out.pre.push(pre);
        out.post.push(DeclaredSite { file: file.path.clone(), lo: plo, hi: phi });
    }
    out
}

/// What the pre-image's parse gives Rule S: per key its side, and per site
/// its place condition and its label (`<path>:<line>:<column>`).
#[derive(Debug, Default)]
pub struct PreSites {
    pub sides: Vec<(Digest, Result<SiteSide, NoSide>)>,
    pub places: Vec<Result<(), PlaceRefusal>>,
    pub labels: Vec<String>,
}

/// The keys of the determinate `derived_changed` findings, ascending.
pub fn candidates(findings: &[Finding]) -> Vec<Digest> {
    let mut keys: Vec<Digest> = findings
        .iter()
        .filter(|f| f.kind == FindingKind::DerivedChanged)
        .filter_map(|f| f.key)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys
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
    let sides = site_sides(input, tokens, keys, sites, None);
    if sides.iter().all(|(_, s)| s.is_err()) {
        return PreSites { sides, ..PreSites::default() };
    }
    let places = sites.iter().map(|s| site_place(input, tokens, s)).collect();
    let labels = sites.iter().map(|s| label(input, s)).collect();
    PreSites { sides, places, labels }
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
    let line = upto.iter().filter(|&&b| b == b'\n').count() + 1;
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
            s.as_ref().ok().map(|s| (*k, (s.entity.base_offset, s.definition.base_offset)))
        })
        .collect();
    let back = |path: &[u8], post: u32| map_back(overlay_file(overlay, path), post);
    let sides = site_sides(input, tokens, &keys, &sites.post, Some((&back, &bases)));
    let places = sites.post.iter().map(|s| site_place(input, tokens, s)).collect();
    (sides, places)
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
    let Some((post_sides, post_places)) = post else {
        return d;
    };
    let post_of: BTreeMap<Digest, &Result<SiteSide, NoSide>> =
        post_sides.iter().map(|(k, s)| (*k, s)).collect();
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
        let place = pre_side.body.err().or(post_side.body.err()).or_else(|| {
            pre_side.held.iter().find_map(|&(i, _)| {
                let pre = pre.places.get(i).copied().unwrap_or(Err(PlaceRefusal::NoNode));
                let post = post_places.get(i).copied().unwrap_or(Err(PlaceRefusal::NoNode));
                pre.err().or(post.err())
            })
        });
        let reason = match site_verdict(pre_side, post_side) {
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
                None if d.accepted.len() >= SPECIALISATION_BUDGET => "budget".to_owned(),
                None => {
                    let held: Vec<usize> = pre_side.held.iter().map(|&(i, _)| i).collect();
                    for &i in &held {
                        let l = pre.labels.get(i).cloned().unwrap_or_default();
                        *d.by_site.entry(l).or_default() += 1;
                    }
                    *d.templates.entry(pre_side.template.clone()).or_default() += 1;
                    d.accepted.insert(*key, held);
                    continue;
                }
            },
        };
        *d.refused.entry(reason).or_default() += 1;
        d.consequences.push(*key);
    }
    d.consequences.sort_unstable();
    d
}

/// The counters of §7.2 for Rule S: `verify.sites.accepted` (`accepted`
/// findings) and `verify.sites.refused.<reason>`, each only when not 0.
pub fn counters(accepted: u64, decided: &Decided) -> Vec<Counter> {
    let mut v = Vec::new();
    if accepted > 0 {
        let name = slip_verify::run::SITES_ACCEPTED_COUNTER.to_owned();
        v.push(Counter { name, value: accepted });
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
        Refusal::Flat(_) => "indeterminate".to_owned(),
        Refusal::Mispaired(_) => "mispaired".to_owned(),
        Refusal::Tree(TreeError::Unaligned) => "unaligned".to_owned(),
        Refusal::Tree(TreeError::OutOfBounds) => "out_of_bounds".to_owned(),
        Refusal::Tree(TreeError::Indeterminate(_)) => "indeterminate".to_owned(),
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
        None => ByOutcome { keys: 0, waived: Vec::new(), templates: Vec::new(), templates_more: 0 },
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
        let name = clip(name);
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
        f.kind == FindingKind::DerivedChanged
            && f.key.is_some_and(|k| decided.accepted.contains_key(&k))
    };
    let n = findings.iter().filter(|f| is(f)).count() as u64;
    (n, findings.iter().filter(|f| !is(f)).cloned().collect())
}

#[cfg(test)]
mod tests {
    //! Rule S's decision at the call site in verify ([`decide`]), on
    //! parsed snippets: the pre-image and the post-image of one edit.

    use super::*;
    use slip_digest::Input;
    use slip_kiln::Tokens;

    /// Parses `source` as `main.cpp` and gives `f` the input and its
    /// tokens on a stack the walk can use.
    fn parsed<R: Send>(source: &str, f: impl FnOnce(&Input<'_>, Tokens<'_>) -> R + Send) -> R {
        let files = [("main.cpp", source)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
        let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            let paths: Vec<Vec<u8>> = p
                .sm
                .file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
            let (ast, sm, inclusions, tokens) = (p.ast, p.sm, p.inclusions(), p.unit().tokens());
            let r = std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(slip_digest::STACK_SIZE)
                    .spawn_scoped(scope, || {
                        let subject_path =
                            |file: slip_kiln::kiln::source::FileId| -> Vec<u8> {
                                paths.get(file.index()).cloned().unwrap_or_default()
                            };
                        let input =
                            Input { ast, sm, subject_path: &subject_path, inclusions: Some(inclusions) };
                        f(&input, tokens)
                    })
                    .expect("a thread for the walk")
                    .join()
                    .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
            });
            (r, p.errors)
        })
        .expect("the snippet parses");
        assert_eq!(errors, 0, "{source}");
        r
    }

    /// The site of `needle` (its first occurrence) in `source`.
    fn site(source: &str, needle: &str) -> DeclaredSite {
        let lo = u32::try_from(source.find(needle).expect("the needle")).unwrap();
        let hi = lo + u32::try_from(needle.len()).unwrap();
        DeclaredSite { file: b"main.cpp".to_vec(), lo, hi }
    }

    /// Every derived part key of `input`'s walk, ascending.
    fn derived_parts(input: &Input<'_>) -> Vec<Digest> {
        let rules = slip_model::keys::RuleTable::empty();
        let units = slip_digest::query::walk_units(
            input,
            &rules,
            slip_digest::ReadOnly::EVERY_FILE,
            &[],
            &[],
            &[],
        );
        let mut keys: Vec<Digest> =
            units.iter().filter(|u| u.derived && u.part).map(|u| u.key).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    /// Rule S's decision for the edit `pre` -> `post`, the declared site
    /// being `from` in `pre` and `to` in `post` (each of the same length
    /// and at the same offset, so the offset map is the identity).
    fn decided(pre: &str, from: &str, post: &str, to: &str) -> Decided {
        let (pre_site, post_site) = (site(pre, from), site(post, to));
        assert_eq!((pre_site.lo, pre_site.hi), (post_site.lo, post_site.hi), "an identity map");
        let sites = Sites { pre: vec![pre_site], post: vec![post_site] };
        let p = parsed(pre, |input, tokens| {
            pre_sites(input, tokens, &derived_parts(input), &sites.pre)
        });
        let q = parsed(post, |input, tokens| post_sides(input, tokens, &p, &sites));
        decide(&p, Some(&q), 0)
    }

    /// [`post_sites`] with the identity offset map.
    fn post_sides(input: &Input<'_>, tokens: Tokens<'_>, pre: &PreSites, sites: &Sites) -> PostSites {
        let keys: Vec<Digest> = pre.sides.iter().filter(|(_, s)| s.is_ok()).map(|(k, _)| *k).collect();
        let bases: BTreeMap<Digest, (u32, u32)> = pre
            .sides
            .iter()
            .filter_map(|(k, s)| {
                s.as_ref().ok().map(|s| (*k, (s.entity.base_offset, s.definition.base_offset)))
            })
            .collect();
        let back = |_: &[u8], p: u32| p;
        let sides = site_sides(input, tokens, &keys, &sites.post, Some((&back, &bases)));
        let places = sites.post.iter().map(|s| site_place(input, tokens, s)).collect();
        (sides, places)
    }

    const LAMBDA: &str = "int foo(int a, int b);\nint bar(int a, int b);\n\
                          template <class T> int each(T x) {\n  \
                          return [](int a, int b) { return foo(a, b); }(1, 2) + int(x);\n}\n\
                          int ua() { return each(2); }\n";

    /// The control: the swap in a lambda of a function template is
    /// accepted for the one specialisation.
    #[test]
    fn rule_s_accepts_a_specialisation_that_differs_only_at_the_site() {
        let post = LAMBDA.replace("foo(a, b)", "bar(b, a)");
        let d = decided(LAMBDA, "foo(a, b)", &post, "bar(b, a)");
        assert_eq!(d.accepted.len(), 1, "{d:?}");
        assert_eq!(d.consequences, Vec::<Digest>::new());
    }

    /// Condition 5: the same pair, in an observer whose derived keys
    /// differ in their set (a specialisation on one side only), is not
    /// accepted, and not labelled.
    #[test]
    fn rule_s_refuses_while_a_specialisation_is_on_one_side_only() {
        let post = LAMBDA.replace("foo(a, b)", "bar(b, a)");
        let (pre_site, post_site) = (site(LAMBDA, "foo(a, b)"), site(&post, "bar(b, a)"));
        let sites = Sites { pre: vec![pre_site], post: vec![post_site] };
        let p = parsed(LAMBDA, |input, tokens| {
            pre_sites(input, tokens, &derived_parts(input), &sites.pre)
        });
        let q = parsed(&post, |input, tokens| post_sides(input, tokens, &p, &sites));
        let d = decide(&p, Some(&q), 1);
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.get(ONE_SIDED), Some(&1), "{d:?}");
        assert_eq!(d.consequences, Vec::<Digest>::new());
    }

    /// Mutant "accept Mispaired": the post side is the pre-image's own
    /// side (one image on both sides). Refused, `mispaired`.
    #[test]
    fn rule_s_refuses_a_side_paired_with_itself() {
        let sites = Sites { pre: vec![site(LAMBDA, "foo(a, b)")], post: vec![site(LAMBDA, "foo(a, b)")] };
        let p = parsed(LAMBDA, |input, tokens| {
            pre_sites(input, tokens, &derived_parts(input), &sites.pre)
        });
        let q = parsed(LAMBDA, |input, tokens| post_sides(input, tokens, &p, &sites));
        let d = decide(&p, Some(&q), 0);
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.get("mispaired"), Some(&1), "{d:?}");
    }

    /// A difference outside the hole: refused, `holed_differs`, no label.
    #[test]
    fn rule_s_refuses_a_difference_outside_the_hole() {
        let post = LAMBDA.replace("foo(a, b)", "bar(b, a)").replace("(1, 2)", "(1, 3)");
        let d = decided(LAMBDA, "foo(a, b)", &post, "bar(b, a)");
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.get("holed_differs"), Some(&1), "{d:?}");
        assert!(d.consequences.is_empty(), "{d:?}");
    }

    /// Mutant "drop condition 4": a site under a dependent expression is
    /// aligned, but its place refuses; labelled, never accepted.
    #[test]
    fn rule_s_refuses_a_site_under_a_dependent_expression() {
        let pre = "int foo(int a, int b);\nint bar(int a, int b);\n\
                   template <class T> int g(T, int) { return 0; }\n\
                   template <class T> int each(T t) { return g(t, foo(1, 2)); }\n\
                   int ua() { return each(2); }\n";
        let post = pre.replace("foo(1, 2)", "bar(2, 1)");
        let d = decided(pre, "foo(1, 2)", &post, "bar(2, 1)");
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.get("under_dependent"), Some(&1), "{d:?}");
        assert_eq!(d.consequences.len(), 1, "{d:?}");
    }

    /// Mutant "drop condition 3", its indeterminate half: a lambda in a
    /// generic lambda's requires-clause beside the site makes the
    /// specialisation's units `undeclared_local` (SF-E1), so its side is
    /// indeterminate. In a run such a finding is `derived_indeterminate`
    /// and never a candidate; here the side is given to [`decide`]
    /// directly. Refused, never labelled.
    #[test]
    fn rule_s_refuses_an_indeterminate_specialisation() {
        let pre = "int foo(int a, int b);\nint bar(int a, int b);\n\
                   template <class T> int each(T x) {\n  \
                   return []<class U>(U a) requires ([] { return sizeof(U) > 0; }()) \
                   { return a; }(1) + [](int a, int b) { return foo(a, b); }(1, 2) + int(x);\n}\n\
                   int ua() { return each(2); }\n";
        let post = pre.replace("foo(a, b)", "bar(b, a)");
        let d = decided(pre, "foo(a, b)", &post, "bar(b, a)");
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.get("indeterminate"), Some(&1), "{d:?}");
        assert!(d.consequences.is_empty(), "{d:?}");
    }

    /// Mutants "drop condition 3" and "accept DerivedDiffers": an
    /// undeclared edit adds `make(int)` (in place of `mak2(int)`, so every
    /// offset stays), and `decltype(make(1))` outside the site now names
    /// it. The type is `int` either way, so both trees are equal; only the
    /// operand unit under the specialisation's definition differs.
    /// Refused, `derived_differs`, never labelled.
    #[test]
    fn rule_s_refuses_a_derived_unit_that_differs_outside_the_tree() {
        let pre = "int foo(int a, int b);\nint bar(int a, int b);\n\
                   int make(long);\nint mak2(int);\n\
                   template <class T> int each(T x) {\n  \
                   decltype(make(1)) y = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
                   return y + int(x);\n}\n\
                   int ua() { return each(2); }\n";
        let post = pre.replace("foo(a, b)", "bar(b, a)").replace("mak2(int)", "make(int)");
        let d = decided(pre, "foo(a, b)", &post, "bar(b, a)");
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.get("derived_differs"), Some(&1), "{d:?}");
        assert!(d.consequences.is_empty(), "{d:?}");
    }

    /// Variant: the site is an unevaluated operand (`decltype`). The
    /// definition tree has no node of the site's extent: refused,
    /// `unaligned`.
    #[test]
    fn rule_s_refuses_a_site_in_an_unevaluated_operand() {
        let pre = "int foo(int a, int b);\nint bar(int a, int b);\n\
                   template <class T> int each(T x) {\n  \
                   decltype(foo(1, 2)) y = int(x);\n  return y;\n}\n\
                   int ua() { return each(2); }\n";
        let post = pre.replace("foo(1, 2)", "bar(2, 1)");
        let d = decided(pre, "foo(1, 2)", &post, "bar(2, 1)");
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.get("unaligned"), Some(&1), "{d:?}");
        assert!(d.consequences.is_empty(), "{d:?}");
    }

    /// Mutant "drop condition 5": the specialisation that holds the site
    /// exists on the pre-image only (the caller now instantiates
    /// `each<long>`). Refused.
    #[test]
    fn rule_s_refuses_a_specialisation_on_one_side_only() {
        let post = LAMBDA.replace("foo(a, b)", "bar(b, a)").replace("each(2)", "each(2L)");
        let d = decided(LAMBDA, "foo(a, b)", &post, "bar(b, a)");
        assert!(d.accepted.is_empty(), "{d:?}");
        assert_eq!(d.refused.get("not_definition"), Some(&1), "{d:?}");
    }
}
