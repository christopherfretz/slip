//! The requalification engine (`spec/migrate.md` §11; design 195-K,
//! `docs/design/notes/195k-requalify-propose-then-judge.md`).
//!
//! Package K1 (WP-248) builds its base and writes nothing: the placement world π
//! ([`world`]), the closed row classes and P0's outcome per row ([`rows`]), and the
//! counters `m4.rq.*` ([`survey`]). [`ContestTally`] counts, across observers, the
//! sites in shared headers where observers' P0 proposals differ.

pub mod rows;
pub mod world;

use std::collections::{BTreeMap, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::source::FileId;
use slip_model::migrate::{BasisLookup, BasisPartLoader, BasisRoot, MigrateRule};
use slip_model::transform::Ownership;
use slip_model::{Counter, FileRef};

use rows::{Classifier, RowsError};
pub use rows::{Proposal, Row, RowClass, Site, Unclassified};
pub use world::{HViolation, Side, World};

use super::blocks::{MigrateClaimBuilder, plan_blocks_and_wraps};
use super::{FileCache, NsCache, namespace_scope_unit};

/// What K1 learns about one unit: its rows, the breaks of H, and the counters.
#[derive(Clone, Debug, Default)]
pub struct Survey {
    /// Every written-reference row, in `WrittenRefId` order.
    pub rows: Vec<Row>,
    /// The breaks of H (`spec/migrate.md` §11.2).
    pub h_violations: Vec<HViolation>,
    /// Kiln's token-less selections (class O, never a written name).
    pub token_less: u64,
    /// The claim sites of class D and N rows (owned, tier 0) with P0's proposal,
    /// for [`ContestTally`].
    pub sites: Vec<SiteProposal>,
    /// `m4.rq.*`, sorted by name.
    pub counters: Vec<Counter>,
}

/// P0's proposal at one claim site, as one observer sees it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SiteProposal {
    /// The file's canonical path.
    pub path: Vec<u8>,
    /// The whole written name's byte range.
    pub lo: u32,
    /// End of the range.
    pub hi: u32,
    /// The proposal, observer-independent: `keep`, `split`, `view_split`, `none`,
    /// or `spell_<side> <namespace path>`.
    pub proposal: String,
    /// Whether a declaration P0 found here breaks H in this observer (its π is
    /// not its unit's σ): a contest at such a site is a broken basis, counted as
    /// `m4.rq.contested_h`.
    pub found_breaks_h: bool,
}

/// K1 over a unit whose plan `builder` already holds (`plan_blocks`' output).
///
/// # Errors
///
/// A world that cannot be built ([`World::build`]), a basis part that fails to
/// load, or a row that fits no class (RQ-2: `unclassified row …`).
pub fn survey<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    builder: &MigrateClaimBuilder,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<Survey, String> {
    let mut world = World::build(unit, rule, ownership, builder)?;
    let mut file_cache = FileCache::new(ownership, subject_path);
    let h_violations = world.h_violations(unit, keys, basis, &mut file_cache)?;
    let mut ns_cache = NsCache::new(rule);
    let classifier = Classifier::new(unit, rule);
    let rows =
        classifier.rows(&mut world, &mut file_cache, &mut ns_cache).map_err(|e| match e {
            RowsError::Unclassified(u) => format!(
                "unclassified row (RQ-2): role `{}` at {} (row {:?})",
                u.role.spelling(),
                u.at,
                u.id
            ),
            RowsError::NoHolder { id, at } => format!(
                "requalify: row {id:?} at {at} has no holder (Kiln spec/ast.md §18.2); its \
             side_text is undefined (§11.3)"
            ),
        })?;
    let token_less = unit.ast().written_refs.token_less_selections().count() as u64;

    // σ of every unit that breaks H: a found declaration breaks H when its unit is
    // one of them and its π is not that σ (WP-248 FR1, F6).
    let h_units: HashMap<DeclId, Side> = h_violations.iter().map(|v| (v.entity, v.sigma)).collect();
    let mut sites = Vec::new();
    for row in &rows {
        let Some((file, lo, hi)) = row.site else { continue };
        let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { continue };
        let proposal = match row.proposal {
            Proposal::Spell { side, view } => {
                let p = ns_cache.path_with_anon(unit.ast(), view);
                let p: Vec<String> =
                    p.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
                format!("spell_{} {}", side.name(), p.join("::"))
            }
            Proposal::Keep | Proposal::Split | Proposal::ViewSplit | Proposal::None => {
                row.proposal.name().to_owned()
            }
        };
        let found_breaks_h = !h_units.is_empty()
            && classifier.found(row.id, unit.ast().written_refs.get(row.id)).is_some_and(|found| {
                found.iter().any(|&d| {
                    let e = namespace_scope_unit(unit.ast(), keys, d);
                    h_units.get(&e).is_some_and(|&sigma| world.side(d) != sigma)
                })
            });
        sites.push(SiteProposal { path, lo, hi, proposal, found_breaks_h });
    }

    let mut c: BTreeMap<String, u64> = BTreeMap::new();
    c.insert("m4.rq.rows".to_owned(), rows.len() as u64);
    for class in RowClass::ALL {
        c.insert(format!("m4.rq.rows.{}", class.name()), 0);
    }
    for row in &rows {
        *c.entry(format!("m4.rq.rows.{}", row.class.name())).or_default() += 1;
        *c.entry(format!("m4.rq.p0.{}.{}", row.class.name(), row.proposal.name())).or_default() +=
            1;
    }
    c.insert("m4.rq.token_less".to_owned(), token_less);
    c.insert("m4.rq.h_violation".to_owned(), h_violations.len() as u64);
    c.insert("m4.rq.sites".to_owned(), sites.len() as u64);
    // Spells whose view is undefined (WP-248 FR3, F2): WP-249 refuses or holds them.
    let view_split = rows.iter().filter(|row| row.proposal == Proposal::ViewSplit).count();
    c.insert("m4.rq.view_split".to_owned(), view_split as u64);
    // Rows naming a namespace: their side is the found opening's (design §9).
    let ast = unit.ast();
    let names_namespace = rows
        .iter()
        .filter(|row| {
            let r = ast.written_refs.get(row.id);
            r.found.or(r.entity).is_some_and(|d| {
                ast.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::Namespace
            })
        })
        .count();
    c.insert("m4.rq.names_namespace".to_owned(), names_namespace as u64);
    let counters = c.into_iter().map(|(name, value)| Counter { name, value }).collect();
    Ok(Survey { rows, h_violations, token_less, sites, counters })
}

/// [`survey`] after `plan_blocks` (the plan K2 will extend): the census of one
/// unit. H is counted, not enforced ([`census_unit`] enforces it). Basis refusals
/// `plan_blocks` does not plan yet (`unplanned_refusal`, WP-194's) leave their
/// block unclaimed instead of failing ([`MigrateClaimBuilder::waive_unplanned`]),
/// counted as `m4.rq.unplanned_waived`: on `main` they would fail most units of a
/// real codebase, and a census of nothing measures nothing.
///
/// # Errors
///
/// `plan_blocks`' other errors and [`survey`]'s.
pub fn survey_unit<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    part_loader: &L,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<Survey, String> {
    plan_and_survey(unit, rule, ownership, basis_root, part_loader, files, subject_path, true)
}

#[allow(clippy::too_many_arguments)]
fn plan_and_survey<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    part_loader: &L,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    waive_unplanned: bool,
) -> Result<Survey, String> {
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path,
        inclusions: unit.inclusions(),
    };
    let mut keys = Keys::new(&input);
    let mut basis = BasisLookup::new(basis_root, part_loader);
    let mut builder = MigrateClaimBuilder::new();
    if waive_unplanned {
        builder.waive_unplanned();
    }
    plan_blocks_and_wraps(
        unit,
        rule,
        ownership,
        &mut keys,
        &mut basis,
        files,
        subject_path,
        &mut builder,
    )?;
    let mut s = survey(unit, rule, ownership, &mut keys, &mut basis, &builder, subject_path)?;
    if let Some(n) = builder.unplanned_waived() {
        s.counters.push(Counter { name: "m4.rq.unplanned_waived".to_owned(), value: n });
        s.counters.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(s)
}

/// `plan_blocks` and [`survey`] with H as a precondition (RQ-1): a unit with σ ≠ π
/// fails the map as a broken basis. Nothing is waived: an unplanned basis refusal
/// fails it as it fails `plan_unit`.
///
/// # Errors
///
/// `plan_blocks`' and [`survey`]'s, and `h_violation: …` naming every unit that
/// breaks H.
pub fn census_unit<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    part_loader: &L,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<Survey, String> {
    let s = plan_and_survey(
        unit,
        rule,
        ownership,
        basis_root,
        part_loader,
        files,
        subject_path,
        false,
    )?;
    if s.h_violations.is_empty() {
        return Ok(s);
    }
    let names: Vec<String> = s
        .h_violations
        .iter()
        .map(|v| format!("{} (π {}, σ {})", v.unit, v.pi.name(), v.sigma.name()))
        .collect();
    Err(format!("h_violation: broken basis (RQ-1): {}", names.join(", ")))
}

/// Cross-observer count of contested sites in shared headers (WP-248 scope 4):
/// a site is shared when two or more observers propose at it, and contested when
/// their proposals differ. Fed one observer at a time; order-independent.
///
/// K1 writes no claims, so reduce has nothing of this to compare; the tally sits
/// with the census tool until package K5 designs the wire form (design §2.9).
#[derive(Debug, Default)]
pub struct ContestTally {
    paths: HashMap<Vec<u8>, u32>,
    proposals: HashMap<String, u32>,
    /// (path, lo, hi) → what the observers proposed there.
    sites: HashMap<(u32, u32, u32), TallySite>,
}

/// One site of a [`ContestTally`].
#[derive(Debug)]
struct TallySite {
    /// The first proposal seen.
    proposal: u32,
    /// Observers that proposed here.
    observers: u32,
    /// Two proposals differ here.
    contested: bool,
    /// Some observer's found declaration here breaks H.
    breaks_h: bool,
}

impl TallySite {
    fn new(proposal: u32) -> TallySite {
        TallySite { proposal, observers: 0, contested: false, breaks_h: false }
    }
}

impl ContestTally {
    /// Adds one observer's sites.
    pub fn add(&mut self, sites: &[SiteProposal]) {
        let mut mine: HashMap<(u32, u32, u32), u32> = HashMap::new();
        for s in sites {
            let n = self.paths.len() as u32;
            let p = *self.paths.entry(s.path.clone()).or_insert(n);
            let n = self.proposals.len() as u32;
            let q = *self.proposals.entry(s.proposal.clone()).or_insert(n);
            let key = (p, s.lo, s.hi);
            if s.found_breaks_h {
                self.sites.entry(key).or_insert_with(|| TallySite::new(q)).breaks_h = true;
            }
            match mine.get(&key) {
                // One observer, two proposals at one site: contested on its own.
                Some(&prev) if prev != q => {
                    if let Some(e) = self.sites.get_mut(&key) {
                        e.contested = true;
                    }
                    continue;
                }
                Some(_) => continue,
                None => {
                    mine.insert(key, q);
                }
            }
            let e = self.sites.entry(key).or_insert_with(|| TallySite::new(q));
            e.observers += 1;
            if e.proposal != q {
                e.contested = true;
            }
        }
    }

    /// Sites two or more observers proposed at.
    pub fn shared(&self) -> u64 {
        self.sites.values().filter(|e| e.observers >= 2).count() as u64
    }

    /// Shared sites where the observers' proposals differ.
    pub fn contested(&self) -> u64 {
        self.sites.values().filter(|e| e.observers >= 2 && e.contested).count() as u64
    }

    /// Contested sites where some observer's found declaration breaks H (the
    /// contest is a broken basis, not a requalification question).
    pub fn contested_h(&self) -> u64 {
        self.sites.values().filter(|e| e.observers >= 2 && e.contested && e.breaks_h).count() as u64
    }

    /// `m4.rq.contested`, `m4.rq.contested_h` and `m4.rq.shared_sites`.
    pub fn counters(&self) -> Vec<Counter> {
        vec![
            Counter { name: "m4.rq.contested".to_owned(), value: self.contested() },
            Counter { name: "m4.rq.contested_h".to_owned(), value: self.contested_h() },
            Counter { name: "m4.rq.shared_sites".to_owned(), value: self.shared() },
        ]
    }
}

#[cfg(test)]
mod tests {
    //! [`ContestTally`]'s rules (§11.3 counters) on hand-built sites.

    use super::{ContestTally, SiteProposal};

    fn site(lo: u32, proposal: &str, found_breaks_h: bool) -> SiteProposal {
        SiteProposal {
            path: b"/h.h".to_vec(),
            lo,
            hi: lo + 1,
            proposal: proposal.to_owned(),
            found_breaks_h,
        }
    }

    fn counts(observers: &[&[SiteProposal]]) -> (u64, u64, u64) {
        let mut t = ContestTally::default();
        for o in observers {
            t.add(o);
        }
        (t.shared(), t.contested(), t.contested_h())
    }

    /// One observer with two proposals at one site counts once at it, and is a
    /// contest there as soon as the site is shared, in every observer order; a site
    /// only one observer proposes at is never shared or contested (WP-248 FR4).
    #[test]
    fn rq_tally_one_observer_two_proposals() {
        let two = [site(0, "keep", false), site(0, "spell_m legacy", false)];
        let one = [site(0, "keep", false)];
        assert_eq!(counts(&[&two]), (0, 0, 0));
        assert_eq!(counts(&[&two, &one]), (1, 1, 0));
        assert_eq!(counts(&[&one, &two]), (1, 1, 0));
        let again = [site(0, "keep", false), site(0, "keep", false)];
        assert_eq!(counts(&[&again, &one]), (1, 0, 0));
        // `contested_h` needs some observer's H break at a contested shared site.
        let broken = [site(0, "spell_m legacy", true)];
        assert_eq!(counts(&[&one, &broken]), (1, 1, 1));
        assert_eq!(counts(&[&broken, &one]), (1, 1, 1));
        assert_eq!(counts(&[&broken, &broken]), (1, 0, 0));
    }
}
