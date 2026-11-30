//! Map-side namespace block dispositions, renames, refusals and pin sets
//! (`docs/design/09-namespace-migration.md` §5.1, §5.2, §5.5, §8, §9.1–§9.3,
//! §11.3; `spec/migrate.md` §8; work package WP-193 / M4-M1a).
//!
//! Under a folded migration [`BasisRoot`], [`plan_blocks`] walks every owned
//! root namespace opening under `rule.from`, queries the basis via
//! [`BasisLookup`] (recording every positive and negative lookup), and emits:
//! - **M1 / M3 rename half**: `replace` of the root's name token by
//!   `identifier(to)` for `AllMovers` and `Mixed` openings; nested openings
//!   inside a renamed block are untouched;
//! - **M2**: `keep` vote at the name token for `AllStayers` openings (§3.4);
//! - **M5 / M6**: out-of-line declarations at another scope and member
//!   directives/usings/aliases receive no block claim;
//! - **Tier 2 / refusals**: a root name token in an owned macro body votes
//!   `replace` or `keep` at the body token (`tiers::T2`, `09` §9.3 row 1);
//!   block-level basis refusals (`include_split`, `macro_body`), unrecorded
//!   openings (`include_split`), multi-component `--to` on inline/attributed
//!   openings (`nested_opening`, `pin none`), and read-only macro body /
//!   crossing tokens emit `refuse(...)` carrying their pin set in shard
//!   section 46 (`pins`).

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::attr::AttrNode;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::decl_extents::DeclExtent;
use slip_kiln::kiln::ast::ids::{AnnId, AttrId, DeclId};
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::lex::{Interner, LexOptions, Lexer, Punct, Std, TokKind};
use slip_kiln::kiln::pp::{PpRecordScope, RecordFlags};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_kiln::ranges;
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::edits::{
    Claim, Edits, InsertClaim, MacroSite, Piece, PinEntry, PinSite, Place, Reason, Role, SCHEME,
    Stance, Subject, tiers,
};
use slip_model::editset::InsertSite;
use slip_model::migrate::{
    BASIS_EXT_DESTINATION, BasisLookup, BasisPartLoader, BasisRoot, BlockDecision,
    BlockDisposition, BlockRefusalKind, Consulted, DestinationExtension, MigrateRule, policy_name,
};
use slip_model::transform::Ownership;
use slip_model::{Counter, Digest, FileRef};

use super::{
    FileCache, FriendTies, NsCache, friend_ties, is_synthetic_or_invalid, namespace_scope_unit,
    unit_key,
};

/// Result of planning one translation unit under a migration basis.
#[derive(Clone, Debug)]
pub struct MigratePlan {
    /// Section 32 (`edits`) + optional section 38 (`insertions`).
    pub edits: Edits,
    /// Section 46 (`pins`), `Some` iff `edits` carries at least one `refuse` claim.
    pub pins: Option<Vec<PinEntry>>,
    /// Section 41 (`consulted`): every basis entry queried (positive and negative).
    pub consulted: Consulted,
    /// Deterministic `m4.*` shard counters, sorted by name.
    pub counters: Vec<Counter>,
}

/// Site key in pre-indexed `FileId` space (remapped to sorted `edits.files`
/// indices on [`MigrateClaimBuilder::finish`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum RawPinSite {
    Range(FileId, u64, u64),
    Insert(FileId, u64, slip_model::edits::Side, u32),
}

#[derive(Debug)]
struct RawClaim {
    file: FileId,
    lo: u64,
    hi: u64,
    stance: Stance,
    pieces: Vec<Piece>,
    subjects: Vec<Digest>,
    reason: Reason,
    tiers: u64,
    macro_site: Option<MacroSite>,
    notes: Vec<Vec<u8>>,
}

#[derive(Debug)]
struct RawInsertClaim {
    file: FileId,
    claim: InsertClaim,
}

/// Composable builder shared across M4 map-phase claim writers (M4-M1a,
/// M4-M1b, M4-R1a, …): collects subjects, claims, insertions, pin sets and
/// counters in `FileId` space, then indexes `files` in sorted path order and
/// normalises into `(Edits, Option<Vec<PinEntry>>, Vec<Counter>)`.
#[derive(Debug)]
pub struct MigrateClaimBuilder {
    files: BTreeMap<FileId, FileRef>,
    subjects: BTreeMap<Digest, Subject>,
    claims: Vec<RawClaim>,
    insertions: Vec<RawInsertClaim>,
    pins: BTreeMap<RawPinSite, (BTreeSet<Digest>, BTreeSet<Reason>)>,
    counters: BTreeMap<String, u64>,
}

impl MigrateClaimBuilder {
    /// Creates an empty builder.
    pub fn new() -> Self {
        MigrateClaimBuilder {
            files: BTreeMap::new(),
            subjects: BTreeMap::new(),
            claims: Vec::new(),
            insertions: Vec::new(),
            pins: BTreeMap::new(),
            counters: BTreeMap::new(),
        }
    }

    /// Registers `file` using `lookup` and returns `Ok(())` if known.
    fn ensure_file(
        &mut self,
        file: FileId,
        lookup: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        if let std::collections::btree_map::Entry::Vacant(e) = self.files.entry(file) {
            let fref = lookup(file)
                .ok_or_else(|| format!("claim references file {file:?} not in shard inputs"))?;
            e.insert(fref);
        }
        Ok(())
    }

    /// Ensures mover/pin subject `id` is present in `edits.subjects` as a `Seed`.
    pub fn ensure_subject(&mut self, id: Digest, display: String) {
        self.subjects.entry(id).or_insert_with(|| Subject {
            id,
            rule: None,
            role: Role::Seed,
            of: Vec::new(),
            flags: 0,
            display,
        });
    }

    /// Records a `replace` claim at `(file, lo, hi)`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_replace(
        &mut self,
        file: FileId,
        lo: u64,
        hi: u64,
        pieces: Vec<Piece>,
        subjects: Vec<Digest>,
        tiers: u64,
        macro_site: Option<MacroSite>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        self.claims.push(RawClaim {
            file,
            lo,
            hi,
            stance: Stance::Replace,
            pieces,
            subjects,
            reason: Reason::None,
            tiers,
            macro_site,
            notes: Vec::new(),
        });
        Ok(())
    }

    /// Records a `keep` vote at `(file, lo, hi)`.
    pub fn push_keep(
        &mut self,
        file: FileId,
        lo: u64,
        hi: u64,
        tiers: u64,
        macro_site: Option<MacroSite>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        self.claims.push(RawClaim {
            file,
            lo,
            hi,
            stance: Stance::Keep,
            pieces: Vec::new(),
            subjects: Vec::new(),
            reason: Reason::None,
            tiers,
            macro_site,
            notes: Vec::new(),
        });
        Ok(())
    }

    /// Records a `refuse` claim at `(file, lo, hi)` together with its pin set
    /// (`pin_set` empty means `pin none`, `09` §11.3).
    #[allow(clippy::too_many_arguments)]
    pub fn push_refuse(
        &mut self,
        file: FileId,
        lo: u64,
        hi: u64,
        reason: Reason,
        subjects: Vec<Digest>,
        pin_set: Vec<Digest>,
        tiers: u64,
        macro_site: Option<MacroSite>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        self.claims.push(RawClaim {
            file,
            lo,
            hi,
            stance: Stance::Refuse,
            pieces: Vec::new(),
            subjects,
            reason,
            tiers,
            macro_site,
            notes: Vec::new(),
        });
        merge_pin_set(&mut self.pins, RawPinSite::Range(file, lo, hi), pin_set, [reason]);
        Ok(())
    }

    /// Records an insertion claim (and its pin set if `stance == Refuse`).
    pub fn push_insertion(
        &mut self,
        file: FileId,
        claim: InsertClaim,
        pin_set: Option<Vec<Digest>>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        if let Some(ps) = pin_set {
            merge_pin_set(
                &mut self.pins,
                RawPinSite::Insert(file, claim.at, claim.side, claim.rank),
                ps,
                [claim.reason],
            );
        }
        self.insertions.push(RawInsertClaim { file, claim });
        Ok(())
    }

    /// Increments a shard counter by `delta`.
    pub fn add_counter(&mut self, name: &str, delta: u64) {
        *self.counters.entry(name.to_owned()).or_insert(0) += delta;
    }

    /// Finalises into canonical `(Edits, Option<Vec<PinEntry>>, Vec<Counter>)`.
    pub fn finish(self, transform_id: Digest) -> (Edits, Option<Vec<PinEntry>>, Vec<Counter>) {
        // Deduplicate files by canonical real path, sorted ascending.
        let mut by_path: BTreeMap<Vec<u8>, FileRef> = BTreeMap::new();
        for fref in self.files.values() {
            by_path.entry(fref.path.clone()).or_insert_with(|| fref.clone());
        }
        let files: Vec<FileRef> = by_path.into_values().collect();
        let file_idx = |fid: FileId| -> u64 {
            let path = &self.files[&fid].path;
            files
                .binary_search_by(|f| f.path.as_slice().cmp(path.as_slice()))
                .expect("registered file must be indexed") as u64
        };

        let claims: Vec<Claim> = self
            .claims
            .into_iter()
            .map(|c| Claim {
                file: file_idx(c.file),
                lo: c.lo,
                hi: c.hi,
                stance: c.stance,
                pieces: c.pieces,
                subjects: c.subjects,
                reason: c.reason,
                tiers: c.tiers,
                macro_site: c.macro_site,
                votes: 1,
                notes: c.notes,
            })
            .collect();

        let insertions: Vec<InsertClaim> = self
            .insertions
            .into_iter()
            .map(|mut ic| {
                ic.claim.file = file_idx(ic.file);
                ic.claim
            })
            .collect();

        let subjects: Vec<Subject> = self.subjects.into_values().collect();

        // Remap pin entries to indexed `files` before moving `files` into `Edits`,
        // merging any duplicate FileIds that resolved to the same real path (with
        // empty/`pin none` absorbing per `spec/migrate.md` §8.3), and sorting
        // strictly ascending by `PinSite`.
        let mut pin_map: BTreeMap<PinSite, (BTreeSet<Digest>, BTreeSet<Reason>)> = BTreeMap::new();
        for (raw_site, (ks, rs)) in self.pins {
            let site = match raw_site {
                RawPinSite::Range(fid, lo, hi) => {
                    PinSite::Range(Place { file: file_idx(fid), lo, hi })
                }
                RawPinSite::Insert(fid, at, side, rank) => {
                    PinSite::Insert(InsertSite { file: file_idx(fid), at, side, rank })
                }
            };
            merge_pin_set(&mut pin_map, site, ks, rs);
        }
        let pins = if pin_map.is_empty() {
            None
        } else {
            Some(
                pin_map
                    .into_iter()
                    .map(|(site, (ks, rs))| PinEntry {
                        site,
                        pins: ks.into_iter().collect(),
                        reasons: rs.into_iter().collect(),
                    })
                    .collect(),
            )
        };

        let mut edits = Edits {
            scheme: SCHEME,
            transform: transform_id,
            failure: None,
            files,
            subjects,
            links: Vec::new(),
            claims,
            groups: Vec::new(),
            reports: Vec::new(),
            changed: Vec::new(),
            renamed: Vec::new(),
            instances: Vec::new(),
            insertions,
            insert_groups: Vec::new(),
        };
        edits.normalise();

        let counters: Vec<Counter> =
            self.counters.into_iter().map(|(name, value)| Counter { name, value }).collect();

        (edits, pins, counters)
    }
}

impl Default for MigrateClaimBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Plans all M4-M1a namespace block-header claims (M1, M2, M3 rename half,
/// M5/M6 untouched, owned macro-body votes, read-only/crossing refusals with
/// pin sets) for `unit` under `basis`, appending to `builder`.
///
/// Every basis query (`block_decision` and `is_stay`, positive and negative)
/// goes through `basis` so it is recorded in shard section 41 (`consulted`).
///
/// # Errors
///
/// Returns `Err` if the rule is invalid, `unit` lacks declaration extents,
/// a basis part fails to load, or a claim references a file absent from `files`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn plan_blocks<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
) -> Result<(), String> {
    rule.validate().map_err(|e| format!("invalid migrate rule: {e}"))?;
    let ast = unit.ast();
    let sm = unit.sm();
    if !ast.decl_extents.is_on() {
        return Err("plan_blocks requires a unit parsed with ParseOptions::written".to_owned());
    }
    let main = unit.main_file().ok_or("unit has no main file")?;

    let sites = Sites::new(unit, ownership);
    let macros = MacroNames::of(unit);
    let mut ns_cache = NsCache::new(rule);
    let mut file_cache = FileCache::new(ownership, subject_path);
    let ties = friend_ties(unit, keys, &mut ns_cache, &mut file_cache);

    let old_ident = rule.from.last().ok_or("migrate rule `from` is empty")?.as_slice();
    let new_tail = if rule.from.len() == 1 {
        rule.to.as_slice()
    } else {
        let parent_len = rule.from.len() - 1;
        if rule.to.len() < rule.from.len() || rule.to[..parent_len] != rule.from[..parent_len] {
            return Err(
                "plan_blocks: multi-component `--from` with a different parent prefix than `--to` is not supported"
                    .to_owned(),
            );
        }
        &rule.to[parent_len..]
    };
    let replacement_pieces = qualified_name_pieces(new_tail);

    let mut openings_seen = 0u64;
    let mut renamed = 0u64;
    let mut kept = 0u64;
    let mut macro_votes = 0u64;
    let mut refused = 0u64;
    // The destination root extension (kind 32), read at the first opening that
    // needs rename so the lookup is recorded in `consulted` only when it matters.
    let mut destination: Option<Option<DestinationExtension>> = None;
    // SF-B2 (FR2): the root openings this unit renames, and the nested openings
    // whose basis refusals are checked against them after the loop.
    let mut renamed_roots: BTreeSet<DeclId> = BTreeSet::new();
    let mut nested_openings: Vec<DeclId> = Vec::new();
    let mut all_movers: BTreeMap<Digest, String> = BTreeMap::new();

    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        // Fast O(1) filter: skip everything outside `rule.from`.
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        // Only the root component (`path == rule.from`) is renamed (`09` §5.1 M1, §8):
        // - `namespace legacy {` -> path `["legacy"]` == `from`
        // - `namespace legacy::a::b {` -> `d` for `legacy` has path `["legacy"]` == `from`
        //   and shares `open_offset` with the innermost decl (`kiln/spec/ast.md` §19.4)
        // - nested `namespace sub {` / `namespace {` inside `legacy` -> path longer than `from` -> untouched!
        if ns_cache.path_with_anon(ast, d) != rule.from {
            // SF-B2 (FR2): a nested opening gets no claim of this package, so a basis
            // refusal the fold recorded at it (one text nested two ways, an
            // `include_split` of its members) is planned after the loop, once it is
            // known whether its root is renamed.
            nested_openings.push(d);
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let Some((open_file, open_offset)) = opening_start(sm, ext.full) else {
            continue;
        };
        if !file_cache.is_owned(open_file) {
            continue;
        }
        let Some(file_path) = file_cache.path(open_file).map(<[u8]>::to_vec) else {
            continue;
        };
        let close_offset = opening_file_span(sm, ext.full).map(|(_, _, hi)| hi);

        openings_seen += 1;

        // Consult the basis for this block's disposition (records positive & negative lookups).
        let decision = basis.block_decision(&file_path, open_offset)?;

        // Collect all mover units in this opening's subtree, consulting `basis.is_stay`
        // for EVERY unit (recording positive & negative lookups, and strictly excluding
        // every stayer so no stayer ever enters `subjects` or a pin set).
        let movers = collect_block_movers(
            ast,
            sm,
            d,
            keys,
            &mut file_cache,
            &mut ns_cache,
            rule,
            &ties,
            basis,
        )?;
        for (&k, disp) in &movers {
            builder.ensure_subject(k, disp.clone());
        }
        let mover_keys: Vec<Digest> = movers.keys().copied().collect();
        for (k, disp) in &movers {
            all_movers.entry(*k).or_insert_with(|| disp.clone());
        }

        // W3: an owned opening under `rule.from` with no basis decision (e.g. braces
        // split across `#include` files) is NEVER skipped silently (`09` §5.3): refuse
        // `include_split` pinning its subtree movers, or keep when no movers remain.
        let Some(decision) = decision else {
            if mover_keys.is_empty() {
                if let Located::At { file: name_file, lo, hi, tier, macro_site } =
                    sites.name_token(ext.name, old_ident)
                {
                    builder.push_keep(name_file, lo, hi, tier, macro_site, files)?;
                    kept += 1;
                }
            } else {
                let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                    opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
                builder.push_refuse(
                    anc_file,
                    anc_lo,
                    anc_hi,
                    Reason::IncludeSplit,
                    mover_keys.clone(),
                    mover_keys,
                    anc_tier,
                    anc_macro,
                    files,
                )?;
                refused += 1;
            }
            continue;
        };

        let needs_rename =
            matches!(decision.disposition, BlockDisposition::AllMovers | BlockDisposition::Mixed);
        let mut keep_only = false;

        // SF-B2 (FR2): this package plans a basis refusal only at the root opening of a
        // block that needs rename (`lo == open_offset`). A member-level refusal
        // (`include_split` of an `#include` at member level, `macro_body` of a member)
        // is WP-194's: until it consumes them, a root that is renamed with one in its
        // block fails the run closed rather than drop the refusal (and a user's `stay`)
        // — see `member_refusals` below. A refusal of a block that needs no rename
        // (every unit stays) is not one this package can read: fail closed too.
        if !needs_rename && let Some(rf) = decision.refusals.first() {
            return Err(unplanned_refusal(sm, open_file, &file_path, rf));
        }
        let member_refusal = decision.refusals.iter().find(|r| r.lo != open_offset);

        // W1, W2 and WB1: the refusals written at the opening's anchor when it needs
        // rename. Every one that applies is written (N-B2: a site refused for two
        // reasons says both), each with its own pin set.
        if needs_rename {
            let mut anchor_refusals: Vec<(Reason, Vec<Digest>)> = Vec::new();

            // W1: honour every block-level refusal recorded in `decision.refusals`
            // (`lo == open_offset`), with its basis pins.
            let block_refusals: Vec<_> =
                decision.refusals.iter().filter(|r| r.lo == open_offset).collect();
            // SF-B3 (FR2): a block whose refusals all have empty pin sets would get no
            // claim at all; the fold pins the root's movers instead (`09` §5.3, "a
            // refusal pins something"), so this is a broken basis: fail closed.
            if !block_refusals.is_empty() && block_refusals.iter().all(|r| r.pins.is_empty()) {
                return Err(format!(
                    "plan_blocks: every basis refusal of the opening at {} has an empty pin set; \
                     a block refusal must pin something (`09` §5.3)",
                    site_text(sm, open_file, &file_path, open_offset)
                ));
            }
            for rf in block_refusals {
                if rf.pins.is_empty() {
                    continue;
                }
                let reason = block_refusal_reason(rf.kind);
                for &k in &rf.pins {
                    let disp = movers.get(&k).cloned().unwrap_or_else(|| format!("{k}"));
                    builder.ensure_subject(k, disp);
                }
                anchor_refusals.push((reason, rf.pins.clone()));
            }

            // W2 and WB1 refuse with the block's movers as the pin set, as `macro_body`
            // does (`09` §11.3: staying them makes the opening need no edit); with no
            // local mover the opening votes `keep` (the W4 rule). `pin none` is only
            // for a refusal that no stay set cures. WB3 (FR2).
            let mut mover_refusals: Vec<Reason> = Vec::new();

            // W2: for a multi-component `--to` tail, `inline namespace a::b` and
            // `namespace [[attr]] a::b` are ill-formed in C++. WC3 (FR3): the fold
            // refuses it (`nested_opening`, kind 32's openings) with the block's movers
            // across every observer, written above by W1; one this observer sees that
            // the basis does not refuse is a broken basis: fail closed.
            if new_tail.len() > 1
                && opening_forbids_multi_component_tail(ast, sm, d, ext, open_file, open_offset)
                && !decision
                    .refusals
                    .iter()
                    .any(|r| r.lo == open_offset && r.kind == BlockRefusalKind::NestedOpening)
            {
                return Err(format!(
                    "plan_blocks: the opening at {} cannot take the multi-component `--to` \
                     tail but the basis does not refuse it (`nested_opening`, `09` §5.3)",
                    site_text(sm, open_file, &file_path, open_offset)
                ));
            }

            // Audit A1 (WP-193 FR6, FR7): an opening of the root whose text is not one
            // of the whitelisted forms of [namespace.def] (`opening_inline`: a comment,
            // splice, directive, macro, attribute, `extern` or `export` in it) does
            // not tell whether it is written `inline`: refuse rather than guess.
            if root_inline_unclear(ast, sm, &macros, d) {
                mover_refusals.push(Reason::InlineMismatch);
            }
            // SF-C1 (FR3): the root's inline-ness comes from every declaration of it in
            // this observer, read-only, kept and dependency ones included. An opening
            // written without `inline` that would be renamed while the root is inline
            // moves its members out of an inline namespace: refuse `inline_mismatch`.
            // (A longer tail at an inline root is `nested_opening` above.)
            if new_tail.len() == 1
                && !mover_refusals.contains(&Reason::InlineMismatch)
                && root_declared_inline(ast, sm, &macros, d)
                && !opening_written_inline(ast, sm, &macros, d)
            {
                mover_refusals.push(Reason::InlineMismatch);
            }
            // WD2 (FR4): the inverse. The renamed opening is written `inline` and
            // another declaration of the root in this observer is not: that one stays
            // (SF-C1 refuses every such opening that would be renamed, and one in a
            // dependency never moves), and renaming the opening that supplies the
            // inline-ness leaves it first declared non-inline, so its members leave the
            // inline namespace (or a later `inline` reopening stops compiling). Refuse,
            // pinning this opening's movers so it stays too.
            if new_tail.len() == 1
                && !mover_refusals.contains(&Reason::InlineMismatch)
                && opening_written_inline(ast, sm, &macros, d)
                && root_declared_non_inline(ast, sm, &macros, d)
            {
                mover_refusals.push(Reason::InlineMismatch);
            }

            // WB1 (FR2): the destination's inline-ness at the root (`09` §5.3,
            // `inline_mismatch`). Some observer declares a namespace the renamed
            // opening would reopen with a different inline-ness: forward, clang's
            // "non-inline namespace cannot be reopened as inline"; reverse, an inline
            // namespace reopened as non-inline, which changes lookup.
            if destination.is_none() {
                destination = Some(match basis.root_extension(BASIS_EXT_DESTINATION) {
                    None => None,
                    Some(bytes) => Some(
                        DestinationExtension::from_bytes(bytes)
                            .map_err(|e| format!("plan_blocks: destination root extension: {e}"))?,
                    ),
                });
            }
            if let Some(Some(dest)) = &destination
                && inline_mismatch(
                    dest,
                    rule,
                    new_tail.len(),
                    root_declared_inline(ast, sm, &macros, d),
                )
                && !mover_refusals.contains(&Reason::InlineMismatch)
            {
                mover_refusals.push(Reason::InlineMismatch);
            }

            if !mover_keys.is_empty() {
                for reason in mover_refusals.drain(..) {
                    anchor_refusals.push((reason, mover_keys.clone()));
                }
            }

            let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
            if !anchor_refusals.is_empty() {
                for (reason, pins) in anchor_refusals {
                    builder.push_refuse(
                        anc_file,
                        anc_lo,
                        anc_hi,
                        reason,
                        pins.clone(),
                        pins,
                        anc_tier,
                        anc_macro.clone(),
                        files,
                    )?;
                    refused += 1;
                }
                continue;
            }
            // WC3 (FR3): with no local mover the opening votes `keep` at its name
            // token (or its owned macro body token), the site another observer's
            // `replace` is at, so reduce contests the two (`09` §5.3).
            keep_only = !mover_refusals.is_empty();
        }

        // Classify the root opening's name token (`ext.name`).
        let located = sites.name_token(ext.name, old_ident);
        match located {
            // Tier 0 in an owned file: M1 / M3 rename, or M2 keep vote.
            Located::At { file: name_file, lo, hi, tier: tiers::T0, macro_site: None } => {
                if needs_rename && !keep_only {
                    if let Some(rf) = member_refusal {
                        return Err(unplanned_refusal(sm, open_file, &file_path, rf));
                    }
                    renamed_roots.insert(d);
                    builder.push_replace(
                        name_file,
                        lo,
                        hi,
                        replacement_pieces.clone(),
                        mover_keys,
                        tiers::T0,
                        None,
                        files,
                    )?;
                    renamed += 1;
                } else {
                    builder.push_keep(name_file, lo, hi, tiers::T0, None, files)?;
                    kept += 1;
                }
            }
            // Tier 1 (macro argument, e.g. `#define OPEN(N) namespace N {`, `OPEN(legacy)`):
            // Not tier 0 and not tier 2 -> refuse `crossing` when rename needed (`09` §5.1 M1),
            // or write `keep` when local `mover_keys` is empty (W4).
            Located::At { file: name_file, lo, hi, tier, macro_site } => {
                if needs_rename {
                    if mover_keys.is_empty() {
                        builder.push_keep(name_file, lo, hi, tier, macro_site, files)?;
                        kept += 1;
                    } else {
                        let (ref_file, ref_lo, ref_hi, ref_macro) = refusal_anchor(
                            unit,
                            ext.name.lo,
                            Some((name_file, lo, hi)),
                            macro_site,
                            main,
                        );
                        builder.push_refuse(
                            ref_file,
                            ref_lo,
                            ref_hi,
                            Reason::Crossing,
                            mover_keys.clone(),
                            mover_keys,
                            tier,
                            ref_macro,
                            files,
                        )?;
                        refused += 1;
                    }
                }
            }
            // Tier 2 (macro definition body): check owned vs read-only (`09` §9.3 rows 1 & 2).
            Located::Refused { reason: SiteReason::MacroBody, tier, at, macro_site } => {
                if let Some((def_file, def_lo, def_hi)) =
                    owned_macro_body_token(sm, ext.name, old_ident, &mut file_cache)
                {
                    // §9.3 row 1: owned macro body -> vote at the body token (`tiers::T2`,
                    // `spec/edits.md` §4.7); `macro_site` is set iff the invocation is in `def_file`.
                    let body_macro = invocation_macro_site(unit, ext.name.lo, def_file);
                    if needs_rename && !keep_only {
                        if let Some(rf) = member_refusal {
                            return Err(unplanned_refusal(sm, open_file, &file_path, rf));
                        }
                        renamed_roots.insert(d);
                        builder.push_replace(
                            def_file,
                            def_lo,
                            def_hi,
                            replacement_pieces.clone(),
                            mover_keys,
                            tiers::T2,
                            body_macro,
                            files,
                        )?;
                    } else {
                        builder.push_keep(
                            def_file,
                            def_lo,
                            def_hi,
                            tiers::T2,
                            body_macro,
                            files,
                        )?;
                    }
                    macro_votes += 1;
                } else if needs_rename {
                    // §9.3 row 2: read-only (or non-plain/non-file) macro body ->
                    // refuse `macro_body` anchored at the outermost macro invocation in the
                    // expanding file (`09` §11.2), pinning every mover in `B`, or write
                    // `keep` when local `mover_keys` is empty (W4).
                    let (ref_file, ref_lo, ref_hi, ref_macro) =
                        refusal_anchor(unit, ext.name.lo, at, macro_site, main);
                    if mover_keys.is_empty() {
                        builder.push_keep(ref_file, ref_lo, ref_hi, tiers::T0, None, files)?;
                        kept += 1;
                    } else {
                        builder.push_refuse(
                            ref_file,
                            ref_lo,
                            ref_hi,
                            Reason::MacroBody,
                            mover_keys.clone(),
                            mover_keys,
                            tier,
                            ref_macro,
                            files,
                        )?;
                        refused += 1;
                    }
                }
            }
            // Any other refusal (`Crossing`, `Pasted`, `NotAFile`, `Directive`, `NotOwned`, ...).
            Located::Refused { reason, tier, at, macro_site } => {
                if needs_rename {
                    let wire_reason = match reason {
                        SiteReason::NotAFile => Reason::Crossing,
                        other => other.wire(),
                    };
                    let (ref_file, ref_lo, ref_hi, ref_macro) =
                        refusal_anchor(unit, ext.name.lo, at, macro_site, main);
                    if mover_keys.is_empty() {
                        builder.push_keep(ref_file, ref_lo, ref_hi, tiers::T0, None, files)?;
                        kept += 1;
                    } else {
                        builder.push_refuse(
                            ref_file,
                            ref_lo,
                            ref_hi,
                            wire_reason,
                            mover_keys.clone(),
                            mover_keys,
                            tier,
                            ref_macro,
                            files,
                        )?;
                        refused += 1;
                    }
                }
            }
        }
    }

    // SF-B2 (FR2): a nested opening inside a root this unit renames moves with it, so a
    // basis refusal recorded at it would be dropped. One at the opening itself (its
    // views disagree, as a header read inside the root and elsewhere) is written here
    // as the root writes its own (W1): `refuse` at the opening's anchor with the basis
    // pins, the claim every observer that reads the opening as a root writes too. One
    // inside it (member level) fails the run closed (`unplanned_refusal`). Inside a
    // root that is refused or kept, nothing moves this round and the refusal waits.
    for n in nested_openings {
        let mut cur = ast.decls.get(n).ctx();
        let mut root = None;
        for _ in 0..256 {
            let Some(x) = cur else { break };
            if ast.decls.get(x).kind() == DeclKind::Namespace
                && ns_cache.path_with_anon(ast, x) == rule.from
            {
                root = Some(x);
                break;
            }
            cur = ast.decls.get(x).ctx();
        }
        if !root.is_some_and(|r| renamed_roots.contains(&r)) {
            continue;
        }
        let Some((ext, n_file, n_offset, n_path, decision)) =
            nested_opening_decision(ast, sm, n, &mut file_cache, basis)?
        else {
            continue;
        };
        if let Some(rf) = decision.refusals.iter().find(|r| r.lo != n_offset) {
            return Err(unplanned_refusal(sm, n_file, &n_path, rf));
        }
        if decision.refusals.is_empty() {
            continue;
        }
        if decision.refusals.iter().all(|r| r.pins.is_empty()) {
            return Err(format!(
                "plan_blocks: every basis refusal of the opening at {} has an empty pin set; \
                 a block refusal must pin something (`09` §5.3)",
                site_text(sm, n_file, &n_path, n_offset)
            ));
        }
        let n_close = opening_file_span(sm, ext.full).map(|(_, _, hi)| hi);
        let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
            opening_anchor(unit, ext.full.lo, n_file, n_offset, n_close);
        for rf in &decision.refusals {
            if rf.pins.is_empty() {
                continue;
            }
            for &k in &rf.pins {
                let disp = all_movers.get(&k).cloned().unwrap_or_else(|| format!("{k}"));
                builder.ensure_subject(k, disp);
            }
            builder.push_refuse(
                anc_file,
                anc_lo,
                anc_hi,
                block_refusal_reason(rf.kind),
                rf.pins.clone(),
                rf.pins.clone(),
                anc_tier,
                anc_macro.clone(),
                files,
            )?;
            refused += 1;
        }
    }

    builder.add_counter("m4.m1a.openings", openings_seen);
    builder.add_counter("m4.m1a.renamed", renamed);
    builder.add_counter("m4.m1a.kept", kept);
    builder.add_counter("m4.m1a.macro_votes", macro_votes);
    builder.add_counter("m4.m1a.refused", refused);

    Ok(())
}

/// Runs every migration claim writer on this branch over one parsed `Unit` under
/// `basis_root`, returning its `edits`, optional section-46 `pins`, section-41
/// `consulted`, and `m4.*` counters.
///
/// Later wave-2/3 packages (WP-194 wraps, WP-195 requalify, …) plug their claim
/// writers into this function alongside [`plan_blocks`].
///
/// # Errors
///
/// Returns `Err` if planning fails (invalid rule, missing extents, basis load
/// error, or missing file reference).
#[allow(clippy::too_many_arguments)]
pub fn plan_unit<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    transform_id: Digest,
    basis_root: &BasisRoot,
    part_loader: &L,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<MigratePlan, String> {
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path,
        inclusions: unit.inclusions(),
    };
    let mut keys = Keys::new(&input);
    let mut basis = BasisLookup::new(basis_root, part_loader);
    let mut builder = MigrateClaimBuilder::new();

    plan_blocks(unit, rule, ownership, &mut keys, &mut basis, files, subject_path, &mut builder)?;

    let (edits, pins, counters) = builder.finish(transform_id);
    let consulted = basis.into_consulted();
    Ok(MigratePlan { edits, pins, consulted, counters })
}

// ---------------------------------------------------------------------------
// Helpers

/// Whether an observer declares a prefix of `--to` that the renamed opening
/// writes with a different inline-ness (WB1, `09` §5.3 `inline_mismatch`, the
/// root form). The opening writes the components of `rule.to` past the parent
/// of `from`; the last is inline iff the root is and the tail is one component
/// (a longer tail on an inline root is `nested_opening`); the others never are.
fn inline_mismatch(
    dest: &DestinationExtension,
    rule: &MigrateRule,
    tail_len: usize,
    root_inline: bool,
) -> bool {
    let parent_len = rule.from.len() - 1;
    (parent_len + 1..=rule.to.len()).any(|depth| {
        let expected_inline = root_inline && tail_len == 1 && depth == rule.to.len();
        dest.prefix(depth as u64)
            .is_some_and(|p| if expected_inline { p.non_inline } else { p.inline })
    })
}

/// `path:line:column` of byte `offset` of `file` (1-based, columns in bytes).
fn site_text(sm: &SourceManager, file: FileId, path: &[u8], offset: u64) -> String {
    let text = sm.text(file).as_bytes();
    let end = usize::try_from(offset).unwrap_or(usize::MAX).min(text.len());
    let mut line = 1u64;
    let mut col = 1u64;
    for &b in &text[..end] {
        if b == b'\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    format!("{}:{line}:{col}", String::from_utf8_lossy(path))
}

/// The error of a basis refusal this package does not plan (SF-B2, FR2):
/// `unplanned_refusal`, its site and its original reason. WP-194 consumes it.
fn unplanned_refusal(
    sm: &SourceManager,
    file: FileId,
    path: &[u8],
    rf: &slip_model::migrate::BlockRefusal,
) -> String {
    format!(
        "unplanned_refusal: {}: refuse({}) with {} pin(s) is a basis refusal WP-193 does not plan \
         (a member-level or nested refusal, or one of a block that is not renamed: WP-194 consumes it)",
        site_text(sm, file, path, rf.lo),
        rf.kind.name(),
        rf.pins.len()
    )
}

/// SF-B2 (FR2): the basis decision recorded at the nested opening `d` (an owned
/// opening under the rule root other than the root's), with its extents, file,
/// offset and path. The inner components of a nested-form opening (`namespace
/// legacy::a::b {`) share the root's opening and have none of their own. The
/// lookup is recorded as consulted, positive or negative.
#[allow(clippy::type_complexity)]
fn nested_opening_decision<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    d: DeclId,
    file_cache: &mut FileCache<'_>,
    basis: &mut BasisLookup<'_, L>,
) -> Result<Option<(DeclExtent, FileId, u64, Vec<u8>, BlockDecision)>, String> {
    let Some(ext) = ast.decl_extents.get(d) else { return Ok(None) };
    let Some((file, offset)) = opening_start(sm, ext.full) else { return Ok(None) };
    if let Some(parent) = ast.decls.get(d).ctx()
        && ast.decls.get(parent).kind() == DeclKind::Namespace
        && let Some(pext) = ast.decl_extents.get(parent)
        && opening_start(sm, pext.full) == Some((file, offset))
    {
        return Ok(None);
    }
    if !file_cache.is_owned(file) {
        return Ok(None);
    }
    let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { return Ok(None) };
    Ok(basis.block_decision(&path, offset)?.map(|dec| (*ext, file, offset, path, dec)))
}

/// Whether some declaration of the namespace `d`'s entity in this unit is written
/// `inline` (SF-C1, FR3): read-only, kept and dependency declarations included.
pub(super) fn root_declared_inline(
    ast: &Ast,
    sm: &SourceManager,
    macros: &MacroNames<'_>,
    d: DeclId,
) -> bool {
    ast.redecls_of(d).any(|r| opening_written_inline(ast, sm, macros, r))
}

/// Whether some declaration of the namespace `d`'s entity in this unit other than
/// `d` is not written `inline` (WD2, FR4): read-only, kept and dependency
/// declarations included, and the root component of a nested-form opening
/// (`namespace legacy::x {`).
pub(super) fn root_declared_non_inline(
    ast: &Ast,
    sm: &SourceManager,
    macros: &MacroNames<'_>,
    d: DeclId,
) -> bool {
    ast.redecls_of(d).any(|r| {
        r != d && !is_synthetic_or_invalid(ast, r) && !opening_written_inline(ast, sm, macros, r)
    })
}

/// How the opening of a namespace declaration is written (`opening_inline`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WrittenInline {
    Inline,
    Plain,
    /// Not one of the whitelisted forms (audit A1, WP-193 fix rounds 6 and 7):
    /// the caller refuses rather than guesses.
    Unclear,
}

/// Whether the opening of the namespace declaration `d` is written `inline` (the
/// keyword at its start, or before its name in `namespace a::inline b`), spelled
/// in the file or in a macro body. Not the AST flag, which an extension takes from
/// the original (`kiln_sema` `check_namespace_inline_mismatch`); Kiln records no
/// `inline` keyword location or bit of the declaration's own. An `Unclear`
/// opening reads `false` here; [`root_inline_unclear`] refuses it.
pub(super) fn opening_written_inline(
    ast: &Ast,
    sm: &SourceManager,
    macros: &MacroNames<'_>,
    d: DeclId,
) -> bool {
    opening_inline(ast, sm, macros, d) == WrittenInline::Inline
}

/// Whether some declaration of the namespace `d`'s entity in this unit, `d`
/// included, has an opening whose inline-ness the text does not tell exactly
/// (audit A1, WP-193 fix round 6).
pub(super) fn root_inline_unclear(
    ast: &Ast,
    sm: &SourceManager,
    macros: &MacroNames<'_>,
    d: DeclId,
) -> bool {
    ast.redecls_of(d).any(|r| {
        !is_synthetic_or_invalid(ast, r)
            && opening_inline(ast, sm, macros, r) == WrittenInline::Unclear
    })
}

/// The names of every macro the unit defines, read from Kiln's preprocessing
/// record ([`slip_kiln::kiln::pp::PpRecord::defs`]): `#define`s in any file,
/// command-line (`-D`) and predefined ones and builtins, a definition later
/// undefined included (WP-193 fix round 8, HA1). It is Kiln's data, not a byte
/// reading. [`opening_inline`] answers `Unclear` when a word of an opening's run
/// is one of these names, without deciding whether that word is a use of the
/// macro there. `None` (every word may be a macro) when the unit has no record,
/// or the record has a gap ([`record_gap`]).
pub(super) struct MacroNames<'a>(Option<BTreeSet<&'a [u8]>>);

impl<'a> MacroNames<'a> {
    pub(super) fn of(unit: &Unit<'a>) -> MacroNames<'a> {
        let Some(pp) = unit.pp_record() else { return MacroNames(None) };
        let symbols: &'a Interner = unit.ast().symbols();
        let names = pp.defs().iter().map(|d| d.def.name().as_str(symbols).as_bytes());
        MacroNames::from_record(pp.scope(), pp.gaps(), names)
    }

    /// The names of a record of `scope` with `gaps` that defines `names`: `None`
    /// when the record has a gap ([`record_gap`]).
    fn from_record(
        scope: PpRecordScope,
        gaps: RecordFlags,
        names: impl Iterator<Item = &'a [u8]>,
    ) -> MacroNames<'a> {
        if record_gap(scope, gaps) {
            return MacroNames(None);
        }
        MacroNames(Some(names.collect()))
    }

    /// Whether `word` may name a macro of the unit.
    fn may_name(&self, word: &[u8]) -> bool {
        self.0.as_ref().is_none_or(|names| names.contains(word))
    }
}

/// Whether a preprocessing record of `scope` with `gaps` leaves the openings'
/// runs unread ([`MacroNames`] is then `None` and every opening with a run reads
/// `Unclear`):
/// - `RESTORED` (a PCH or a preprocessor-state record) and `IMPORTED` (a module
///   built from its declaration image, or a header unit's macros not seen made):
///   definitions were made where the record did not see them, so an opening can
///   hold an expansion of a definition [`PpRecord::defs`] never lists (fix round
///   8; tested in round 9, SF-1);
/// - not [`PpRecordScope::Full`]: a `Structure` record lists no definitions, so
///   the set of names would be empty (fix round 9, N2; Slip asks for `Full`
///   today, so this is defensive);
/// - `LOC_SPACE_EXHAUSTED`: an inclusion lexed in its buffer's own range shares
///   its locations with every other inclusion lexed there, so Kiln cannot tell
///   which inclusion a location is in, which [`opening_run`] asks (fix round 9,
///   the class audit of WA-I1).
///
/// [`PpRecord::defs`]: slip_kiln::kiln::pp::PpRecord::defs
fn record_gap(scope: PpRecordScope, gaps: RecordFlags) -> bool {
    !scope.is_full()
        || gaps.contains(RecordFlags::RESTORED)
        || gaps.contains(RecordFlags::IMPORTED)
        || gaps.contains(RecordFlags::LOC_SPACE_EXHAUSTED)
}

/// [`opening_written_inline`]'s reading: a whitelist that fails closed by
/// construction (audit A1; WP-193 fix rounds 7 and 8, GA1 and HA1). It is a
/// second reader, kept only until Kiln records a written-inline bit or the
/// keyword's `Loc` on a namespace declaration (ledger
/// `docs/requests/kiln-workarounds.md` row 37, Kiln WP-3840); then this reads
/// that bit and the whitelist goes.
///
/// The run is the text from the opening's first token to its name: where both
/// are spelled, in one inclusion of one file and in order, else where both
/// expand when the name begins every macro expansion it is in ([`opening_run`]).
/// The answer is `Inline` or `Plain` only when the run meets all of these, and
/// `Unclear` (the caller refuses) otherwise:
/// - (bytes) only ASCII letters, digits, `_`, `:` and blanks (space, tab, `\n`,
///   `\r`, `\v`, `\f`): no comment, directive, splice, trigraph, digraph,
///   string, attribute or other punctuation;
/// - (macros) no word of the run (`namespace`, `inline` or a written component)
///   is the name of a macro defined anywhere in the unit, by Kiln's record
///   ([`MacroNames`]): whether the word is a use of that macro here is not
///   decided. A macro named like a keyword (`#define inline`, `-Dinline=`)
///   cannot make an opening read the other way;
/// - (words) the words other than `namespace` and `inline` are the opening's own
///   written name components: the names of its lexical enclosing namespaces,
///   innermost last, as in `namespace a::b::N` (no macro, no `extern`, no
///   `export`);
/// - (form) the run is one of [namespace.def]'s forms, `namespace N`,
///   `inline namespace N`, `namespace A::B::N` or `namespace A::inline B::N`,
///   and the answer is `Inline` exactly when `inline` is written before `N`;
/// - (record) on every declaration, the answer agrees with the entity's AST
///   inline flag (`NamespaceData::INLINE`). On the first declaration the flag is
///   the declaration's own; on a later one, a plain reopening of an inline
///   namespace (which clang accepts with a warning) is `Unclear` too, and an
///   inline reopening of a non-inline one is ill-formed.
pub(super) fn opening_inline(
    ast: &Ast,
    sm: &SourceManager,
    macros: &MacroNames<'_>,
    d: DeclId,
) -> WrittenInline {
    let flag = ast.decls.namespace(d).is_some_and(NamespaceData::is_inline);
    let Some(ext) = ast.decl_extents.get(d) else {
        return if flag { WrittenInline::Inline } else { WrittenInline::Plain };
    };
    let Some(run) = opening_run(sm, ext) else { return WrittenInline::Unclear };
    // (bytes)
    if !run.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_' || c == b':' || is_blank(c)) {
        return WrittenInline::Unclear;
    }
    let toks = run_tokens(run);
    // (macros) no word of the run (`namespace`, `inline`, a written component) is
    // the name of a macro defined anywhere in the unit (fix round 8, HA1).
    if toks.iter().any(|t| matches!(t, RunTok::Word(w) if macros.may_name(w))) {
        return WrittenInline::Unclear;
    }
    let Some((reading, components)) = opening_form(&toks) else {
        return WrittenInline::Unclear;
    };
    // (words)
    if components != lexical_enclosing_names(ast, d, components.len()) {
        return WrittenInline::Unclear;
    }
    // (record) on every declaration, not only the first (fix round 8, HA1).
    if (reading == WrittenInline::Inline) != flag {
        return WrittenInline::Unclear;
    }
    reading
}

/// A blank of the opening run's whitelist: space, tab, `\n`, `\r`, `\v`, `\f`.
fn is_blank(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// The text from the opening's first token to its name ([`opening_inline`]): in
/// their spelling when both are spelled in one inclusion of one file in order,
/// else where both expand when the name begins every macro expansion it is in (a
/// name later in a macro body follows tokens of that body the expansion point
/// does not show: `#define IL inline legacy`, `namespace a::IL {`; `#define N
/// legacy`, `namespace N {` reads `namespace `). `None` otherwise.
///
/// One inclusion, not one file (fix round 9, WA-I1): a header included twice
/// has one `FileId`, so a first token spelled in a `#define` body read in one
/// inclusion and a name in the next would join text that is not the opening's
/// tokens (`X a::` / `#define X namespace a::inline` / `legacy {`, the second
/// inclusion expanding the first's `X`). Kiln says whether two locations are in
/// one buffer range ([`SourceManager::same_entry_distance`]: each inclusion has
/// its own range, clang's `isInSameSLocAddrSpace`); nothing here compares files.
fn opening_run<'a>(sm: &'a SourceManager, ext: &DeclExtent) -> Option<&'a [u8]> {
    let (lo, name) = (ext.full.lo, ext.name.lo);
    if !lo.is_valid() || !name.is_valid() {
        return None;
    }
    let run = |a: Loc, b: Loc| -> Option<&'a [u8]> {
        let len = sm.same_entry_distance(a, b).filter(|&len| len > 0)?;
        let (file, off) = sm.offset_of(a)?;
        sm.text(file).as_bytes().get(off as usize..off as usize + len as usize)
    };
    let spelled = |loc: Loc| if loc.is_macro() { sm.spelling_loc(loc) } else { loc };
    let expanded = |loc: Loc| if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    // Kiln's `file_loc_at_macro_start` (clang `isAtStartOfMacroExpansion`): the
    // name begins every expansion it is in, so no token of them precedes it.
    let name_starts = !name.is_macro() || sm.file_loc_at_macro_start(name).is_some();
    run(spelled(lo), spelled(name))
        .or_else(|| if name_starts { run(expanded(lo), expanded(name)) } else { None })
}

/// A token of an opening run that has passed the byte whitelist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunTok<'a> {
    Word(&'a [u8]),
    /// `::`.
    Scope,
    /// A `:` not part of `::`.
    Colon,
}

/// The run's words and colons; any other byte separates tokens (the byte
/// whitelist has excluded every byte but blanks).
fn run_tokens(run: &[u8]) -> Vec<RunTok<'_>> {
    let is_ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = Vec::new();
    let mut i = 0;
    while i < run.len() {
        if is_ident(run[i]) {
            let s = i;
            while i < run.len() && is_ident(run[i]) {
                i += 1;
            }
            out.push(RunTok::Word(&run[s..i]));
        } else if run[i] == b':' {
            if run.get(i + 1) == Some(&b':') {
                out.push(RunTok::Scope);
                i += 2;
            } else {
                out.push(RunTok::Colon);
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

/// The form check of [`opening_inline`]: the reading and the written name
/// components (outermost first) when `toks` is `namespace`, `inline namespace`,
/// or `namespace` then components `[inline] C ::` (the first not `inline`) and
/// an optional final `inline`; `None` for any other sequence.
fn opening_form<'a>(toks: &[RunTok<'a>]) -> Option<(WrittenInline, Vec<&'a [u8]>)> {
    let is_kw = |w: &[u8]| w == b"namespace" || w == b"inline";
    match toks {
        [RunTok::Word(b"inline"), RunTok::Word(b"namespace")] => {
            return Some((WrittenInline::Inline, Vec::new()));
        }
        [RunTok::Word(b"namespace"), ..] => {}
        _ => return None,
    }
    let mut components = Vec::new();
    let mut rest = &toks[1..];
    loop {
        let inline = matches!(rest.first(), Some(RunTok::Word(b"inline")));
        if inline {
            // `namespace inline A::N` is no form: a nested `inline` follows `::`.
            if components.is_empty() {
                return None;
            }
            rest = &rest[1..];
        }
        match rest {
            [] => {
                let reading = if inline { WrittenInline::Inline } else { WrittenInline::Plain };
                return Some((reading, components));
            }
            [RunTok::Word(c), RunTok::Scope, tail @ ..] if !is_kw(c) => {
                components.push(*c);
                rest = tail;
            }
            _ => return None,
        }
    }
}

/// The names of the `k` innermost lexical enclosing namespaces of `d`, outermost
/// first (the components a nested-form opening writes before `d`'s name); fewer
/// when a lexical context on the way is not a namespace.
fn lexical_enclosing_names(ast: &Ast, d: DeclId, k: usize) -> Vec<Vec<u8>> {
    let mut names = Vec::with_capacity(k);
    let mut cur = ast.decls.lexical_ctx(d);
    while names.len() < k {
        let Some(x) = cur else { break };
        if ast.decls.get(x).kind() != DeclKind::Namespace {
            break;
        }
        let mut s = String::new();
        ast.write_decl_name(x, false, &mut s);
        names.push(s.into_bytes());
        cur = ast.decls.lexical_ctx(x);
    }
    names.reverse();
    names
}

/// The claim reason of a basis block refusal.
fn block_refusal_reason(kind: BlockRefusalKind) -> Reason {
    match kind {
        BlockRefusalKind::IncludeSplit => Reason::IncludeSplit,
        BlockRefusalKind::MacroBody => Reason::MacroBody,
        BlockRefusalKind::UnkeyedUnit => Reason::UnkeyedUnit,
        BlockRefusalKind::NestedOpening => Reason::NestedOpening,
        BlockRefusalKind::ToAmbiguous => Reason::ToAmbiguous,
    }
}

/// Merges `pins` into `map[site]` with empty (`pin none`, incurable) absorbing
/// (`spec/migrate.md` §8.3).
fn merge_pin_set<K: Ord>(
    map: &mut BTreeMap<K, (BTreeSet<Digest>, BTreeSet<Reason>)>,
    site: K,
    pins: impl IntoIterator<Item = Digest>,
    reasons: impl IntoIterator<Item = Reason>,
) {
    let incoming: BTreeSet<Digest> = pins.into_iter().collect();
    match map.entry(site) {
        std::collections::btree_map::Entry::Vacant(e) => {
            e.insert((incoming, reasons.into_iter().collect()));
        }
        std::collections::btree_map::Entry::Occupied(mut e) => {
            let (ps, rs) = e.get_mut();
            if incoming.is_empty() || ps.is_empty() {
                ps.clear();
            } else {
                ps.extend(incoming);
            }
            rs.extend(reasons);
        }
    }
}

/// Builds a qualified namespace tail as structured `Piece`s (`Identifier`,
/// interleaved with `Literal("::")`), never string-joined code (WP-193 W2).
fn qualified_name_pieces(components: &[Vec<u8>]) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(components.len().saturating_mul(2).saturating_sub(1));
    for (i, comp) in components.iter().enumerate() {
        if i > 0 {
            pieces.push(Piece::Literal(b"::".to_vec()));
        }
        pieces.push(Piece::Identifier { text: comp.clone(), key: None });
    }
    pieces
}

/// Start `(file, open_offset)` of a namespace opening's `ext.full`, independent
/// of whether `ext.full.hi` resides in the same file (W3).
pub(super) fn opening_start(sm: &SourceManager, span: Span) -> Option<(FileId, u64)> {
    if !span.lo.is_valid() {
        return None;
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let (f, lo) = sm.offset_of(lo_loc)?;
    Some((f, u64::from(lo)))
}

/// Refusal anchor `(file, lo, hi, tier, macro_site)` for a block-level refusal
/// at opening `open_loc` (`09` §11.2): outermost macro invocation when expanded
/// from a macro, otherwise the opening's first token in `open_file`.
fn opening_anchor(
    unit: &Unit<'_>,
    open_loc: Loc,
    open_file: FileId,
    open_offset: u64,
    close_offset: Option<u64>,
) -> (FileId, u64, u64, u64, Option<MacroSite>) {
    if let Some((inv_file, inv_lo, inv_hi)) = invocation_range(unit, open_loc) {
        let ms = invocation_macro_site(unit, open_loc, inv_file);
        return (inv_file, inv_lo, inv_hi, tiers::T2, ms);
    }
    if let Some(r) = ranges::file_range(unit, open_loc, open_loc)
        && r.file == open_file
    {
        return (open_file, u64::from(r.lo), u64::from(r.hi), tiers::T0, None);
    }
    (open_file, open_offset, close_offset.unwrap_or(open_offset), tiers::T0, None)
}

/// Returns `true` when namespace opening `d` is `inline` or carries written
/// attributes (`[[...]]`, GNU `__attribute__`, etc.) that make a multi-component
/// `--to` tail ill-formed in C++ (`inline namespace a::b` / `namespace [[attr]] a::b`).
///
/// WD3 (WP-193 fix round 4): an attribute spelled through a macro that sema drops
/// (`[[]]`, an unknown or ignored attribute) leaves nothing in the AST and only the
/// macro's name in the text. So any token of the header (from its start to the `{`)
/// other than `inline`, `namespace`, `::` and the names of the namespaces this
/// opening declares forbids the tail: a macro (`ATTR`, `LLVM_LIBRARY_VISIBILITY`,
/// one that expands to nothing), `_Pragma`, an attribute or anything else. A header
/// that is not one run of text (its name or its `{` from a macro, or its start from
/// a macro the rest is not in) forbids it too; one written wholly in a macro body is
/// read in that body. Conservative: it reads no expansion.
pub(super) fn opening_forbids_multi_component_tail(
    ast: &Ast,
    sm: &SourceManager,
    d: DeclId,
    ext: &DeclExtent,
    open_file: FileId,
    open_offset: u64,
) -> bool {
    if ast.decls.namespace(d).is_some_and(NamespaceData::is_inline) {
        return true;
    }
    let body = ext.body;
    let header_end = if body.lo.is_valid() {
        let b_loc = if body.lo.is_macro() { sm.expansion_span(body.lo).lo } else { body.lo };
        sm.offset_of(b_loc)
            .filter(|&(f, off)| f == open_file && u64::from(off) > open_offset)
            .map(|(_, off)| u64::from(off))
    } else {
        None
    };

    // Check AST written attributes and annotations attached to `d` within this
    // opening's header (ignoring pragma-attached or inherited attributes outside it).
    for a in ast.lists.iter::<AttrId>(ast.attrs.of_decl(d)) {
        let node = ast.attrs.get(a);
        if node.flags & (AttrNode::IMPLICIT | AttrNode::INHERITED) == 0
            && loc_in_header(sm, node.loc, open_file, open_offset, header_end)
        {
            return true;
        }
    }
    for a in ast.lists.iter::<AnnId>(ast.annots.of_decl(d)) {
        let ann = ast.annots.get(a);
        if loc_in_header(sm, ann.loc, open_file, open_offset, header_end) {
            return true;
        }
    }

    // WD3: the header's text, as one run, holds nothing but `inline`, `namespace`,
    // `::` and the names this opening declares.
    match header_text(sm, ext, open_file, open_offset) {
        Some(slice) => {
            header_has_foreign_tokens(slice, &opening_names(ast, sm, d, open_file, open_offset))
        }
        None => true,
    }
}

/// The header of the opening `ext` (from its first token to its `{`) as one run of
/// text: in `open_file` when none of its start, name and `{` comes from a macro;
/// in a macro body when all three come from one expansion and are spelled in
/// order in one file. `None` otherwise (WD3).
fn header_text<'a>(
    sm: &'a SourceManager,
    ext: &DeclExtent,
    open_file: FileId,
    open_offset: u64,
) -> Option<&'a str> {
    let (lo, name, brace) = (ext.full.lo, ext.name.lo, ext.body.lo);
    if !lo.is_valid() || !brace.is_valid() {
        return None;
    }
    let name = if name.is_valid() { name } else { lo };
    if !lo.is_macro() && !name.is_macro() && !brace.is_macro() {
        let (f, end) = sm.offset_of(brace)?;
        let end = u64::from(end);
        if f != open_file || end <= open_offset {
            return None;
        }
        return sm.text(open_file).get(open_offset as usize..end as usize);
    }
    if lo.is_macro() && name.is_macro() && brace.is_macro() {
        let exp = sm.expansion_loc(lo);
        if sm.expansion_loc(name) != exp || sm.expansion_loc(brace) != exp {
            return None;
        }
        let (f1, a) = sm.offset_of(sm.spelling_loc(lo))?;
        let (f2, b) = sm.offset_of(sm.spelling_loc(brace))?;
        if f1 != f2 || a >= b {
            return None;
        }
        return sm.text(f1).get(a as usize..b as usize);
    }
    None
}

/// The names the opening of `d` spells: `d`'s, its enclosing namespaces' (the
/// leading components of a nested-form opening) and those of the namespaces
/// nested in it that share its opening (`namespace legacy::a::b {`).
fn opening_names(
    ast: &Ast,
    sm: &SourceManager,
    d: DeclId,
    open_file: FileId,
    open_offset: u64,
) -> Vec<Vec<u8>> {
    let name_of = |x: DeclId| {
        let mut s = String::new();
        ast.write_decl_name(x, false, &mut s);
        s.into_bytes()
    };
    let mut names = Vec::new();
    let mut cur = Some(d);
    for _ in 0..256 {
        let Some(x) = cur else { break };
        if ast.decls.get(x).kind() != DeclKind::Namespace {
            break;
        }
        names.push(name_of(x));
        cur = ast.decls.get(x).ctx();
    }
    let mut stack = vec![d];
    while let Some(x) = stack.pop() {
        for m in ast.decls.members(x) {
            if ast.decls.get(m).kind() == DeclKind::Namespace
                && ast.decl_extents.get(m).and_then(|e| opening_start(sm, e.full))
                    == Some((open_file, open_offset))
            {
                names.push(name_of(m));
                stack.push(m);
            }
        }
    }
    names
}

fn loc_in_header(
    sm: &SourceManager,
    loc: Loc,
    open_file: FileId,
    open_offset: u64,
    header_end: Option<u64>,
) -> bool {
    if !loc.is_valid() {
        return false;
    }
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    let Some((f, off)) = sm.offset_of(exp) else {
        return false;
    };
    let off = u64::from(off);
    f == open_file && off >= open_offset && header_end.is_none_or(|end| off < end)
}

/// Whether the header text `slice` holds a token other than `inline`,
/// `namespace`, `::` and one of `names` (WD3): an attribute (`[[`, a GNU
/// `__attribute__`, `__declspec`, `alignas`), a macro's name, `_Pragma`, a
/// directive. Comments are not tokens.
fn header_has_foreign_tokens(slice: &str, names: &[Vec<u8>]) -> bool {
    let sm = SourceManager::new();
    let Ok(file) = sm.add_virtual("<ns-header>", slice.to_owned()) else {
        return true;
    };
    let interner = Interner::new();
    let mut allowed = vec![interner.intern("namespace"), interner.intern("inline")];
    for n in names {
        if let Ok(n) = std::str::from_utf8(n) {
            allowed.push(interner.intern(n));
        }
    }
    let opts = LexOptions::new(Std::Cxx26);
    let base = sm.loc(file, 0);
    let mut lx = Lexer::new(&sm, &interner, file, base, opts);
    loop {
        let tok = lx.next();
        match tok.kind {
            TokKind::Eof => return false,
            TokKind::Punct(Punct::ColonColon) => {}
            TokKind::Identifier(sym) if allowed.contains(&sym) => {}
            _ => return true,
        }
    }
}

/// File span `(file, open_offset, close_offset)` of a namespace opening's `ext.full`,
/// matching `members.rs`'s `file_span_offsets`.
fn opening_file_span(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    if let Some((f, lo, hi)) = sm.editable_file_range(span)
        && lo < hi
    {
        return Some((f, u64::from(lo), u64::from(hi)));
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let hi_loc = if span.hi.is_macro() { sm.expansion_span(span.hi).hi } else { span.hi };
    let (f1, lo) = sm.offset_of(lo_loc)?;
    let (f2, hi) = sm.offset_of(hi_loc)?;
    (f1 == f2 && lo < hi).then_some((f1, u64::from(lo), u64::from(hi)))
}

/// If `name` is spelled as a plain token matching `old_ident` inside a clean,
/// owned macro definition file, returns `Some((def_file, lo, hi))`.
fn owned_macro_body_token(
    sm: &SourceManager,
    name: Span,
    old_ident: &[u8],
    file_cache: &mut FileCache<'_>,
) -> Option<(FileId, u64, u64)> {
    let (def_file, lo, hi) = ranges::spelled_range(sm, name)?;
    if !file_cache.is_owned(def_file) || !sm.load_report(def_file).is_clean() {
        return None;
    }
    let bytes = sm.text(def_file).as_bytes().get(lo as usize..hi as usize)?;
    if bytes != old_ident {
        return None;
    }
    Some((def_file, u64::from(lo), u64::from(hi)))
}

/// Range of the outermost macro invocation's name token for `loc`, when `loc` is
/// a macro location expanding in a clean real file.
fn invocation_range(unit: &Unit<'_>, loc: Loc) -> Option<(FileId, u64, u64)> {
    if !loc.is_macro() {
        return None;
    }
    let sm = unit.sm();
    let exp = sm.expansion_loc(loc);
    let r = ranges::file_range(unit, exp, exp)?;
    if unit.real_path(r.file).is_none() || !sm.load_report(r.file).is_clean() {
        return None;
    }
    Some((r.file, u64::from(r.lo), u64::from(r.hi)))
}

/// Builds a `MacroSite` for `loc`'s outermost invocation iff that invocation
/// resides in `claim_file`.
fn invocation_macro_site(unit: &Unit<'_>, loc: Loc, claim_file: FileId) -> Option<MacroSite> {
    let (f, lo, hi) = invocation_range(unit, loc)?;
    if f != claim_file {
        return None;
    }
    let name = unit.sm().text(f).as_bytes().get(lo as usize..hi as usize)?;
    Some(MacroSite { name_start: lo, name: name.to_vec() })
}

/// Computes the refusal anchor `(file, lo, hi, macro_site)` per `09` §11.2:
/// for a site in a macro expansion, prefers the outermost macro invocation in
/// the expanding file; otherwise uses `fallback_at`, falling back to `(main, 0, 0)`.
fn refusal_anchor(
    unit: &Unit<'_>,
    name_lo: Loc,
    fallback_at: Option<(FileId, u64, u64)>,
    fallback_macro: Option<MacroSite>,
    main: FileId,
) -> (FileId, u64, u64, Option<MacroSite>) {
    if let Some((inv_file, inv_lo, inv_hi)) = invocation_range(unit, name_lo) {
        let ms = invocation_macro_site(unit, name_lo, inv_file);
        return (inv_file, inv_lo, inv_hi, ms);
    }
    if let Some((f, lo, hi)) = fallback_at {
        return (f, lo, hi, fallback_macro);
    }
    (main, 0, 0, None)
}

/// Recursively collects every **mover** unit inside namespace opening `ns_decl`
/// (including nested namespaces, unnamed namespaces, and `extern "C"` linkage
/// blocks), consulting `basis.is_stay(&k)` for every unit so both positive and
/// negative lookups are recorded and no stayer is ever returned.
#[allow(clippy::too_many_arguments)]
fn collect_block_movers<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    ns_decl: DeclId,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    ns_cache: &mut NsCache,
    rule: &MigrateRule,
    ties: &FriendTies,
    basis: &mut BasisLookup<'_, L>,
) -> Result<BTreeMap<Digest, String>, String> {
    let mut movers: BTreeMap<Digest, String> = BTreeMap::new();
    let mut seen_units: BTreeSet<Digest> = BTreeSet::new();
    let mut stack: Vec<DeclId> = vec![ns_decl];

    while let Some(container) = stack.pop() {
        for member in ast.decls.members(container) {
            if is_synthetic_or_invalid(ast, member) {
                continue;
            }
            match ast.decls.get(member).kind() {
                DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                    stack.push(member);
                    continue;
                }
                // M6: directives, static_asserts, etc. are not units. SF-D1 (FR4): a
                // using-declaration or a namespace alias with a unit key is one, as the
                // members fact (§2.2 kind 3) and so the fold's pin sets have it: the movers
                // here are the same set, or a block holding only one votes `keep` where the
                // fold moves it (`unit_key` below drops the keyless ones).
                DeclKind::UsingDirective
                | DeclKind::UsingShadow
                | DeclKind::StaticAssert
                | DeclKind::AccessSpec
                | DeclKind::Empty => continue,
                _ => {}
            }

            let unit_ent = namespace_scope_unit(ast, keys, member);
            let Some(k) = unit_key(ast, sm, keys, file_cache, unit_ent) else {
                continue;
            };
            if seen_units.insert(k) && !basis.is_stay(&k)? {
                let mut disp = slip_digest::display_name(ast, unit_ent);
                if disp.is_empty() {
                    disp = format!("{k}");
                } else {
                    // N-B1 (FR2): the subject displays by the name a `stay` names it by,
                    // with the namespace path the ownership fact records.
                    let ns = ns_cache
                        .canonical_path(ast, unit_ent)
                        .unwrap_or_else(|| ns_cache.path_with_anon(ast, unit_ent));
                    let ns = if ns.is_empty() { rule.from.clone() } else { ns };
                    disp = policy_name(&disp, &ns);
                }
                movers.insert(k, disp);
            }
            // Include any friend-first entity tied to `unit_ent` (WB4 / U4) if it moves.
            if let Some(friends) = ties.by_class.get(&k) {
                for &fk in friends {
                    if seen_units.insert(fk) && !basis.is_stay(&fk)? {
                        movers.entry(fk).or_insert_with(|| format!("{fk}"));
                    }
                }
            }
        }
    }

    Ok(movers)
}

#[cfg(test)]
mod tests {
    use slip_kiln::ParseOptions;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::ast::types::TypeNames;
    use slip_kiln::tree::Tree;

    use super::{MacroNames, PpRecordScope, RecordFlags, WrittenInline, opening_inline};

    /// The reading of every namespace opening of `src`, in source order (by name).
    fn readings(tag: &str, src: &str, args: &[&str]) -> Vec<(String, WrittenInline)> {
        readings_with(tag, src, args, true, Names::Unit)
    }

    /// Which macro names [`opening_inline`] is given.
    #[derive(Clone, Copy)]
    enum Names {
        /// The unit's ([`MacroNames::of`]).
        Unit,
        /// None, as if Kiln's record had missed every definition: the other
        /// conditions then decide alone.
        Empty,
        /// The unit's record's names, read as if the record had this scope and
        /// these gaps ([`MacroNames::from_record`]).
        Record(PpRecordScope, RecordFlags),
    }

    /// [`readings`], with or without Kiln's preprocessing record, and with the
    /// macro names `names`.
    fn readings_with(
        tag: &str,
        src: &str,
        args: &[&str],
        pp_record: bool,
        names: Names,
    ) -> Vec<(String, WrittenInline)> {
        readings_in(tag, &[("main.cpp", src)], args, pp_record, names)
    }

    /// [`readings_with`] of `main.cpp` among `files` (headers it includes).
    fn readings_in(
        tag: &str,
        files: &[(&str, &str)],
        args: &[&str],
        pp_record: bool,
        names: Names,
    ) -> Vec<(String, WrittenInline)> {
        let exe = std::env::current_exe().unwrap();
        let files: Vec<(&str, &[u8])> = files.iter().map(|(p, t)| (*p, t.as_bytes())).collect();
        let tree = Tree::new(exe.parent().unwrap(), tag, &files).unwrap();
        let obs = tree.observer("main.cpp", "c++20", args);
        let mut o = ParseOptions::default();
        o.pp_record = pp_record;
        o.written = true;
        let (_, r) = tree
            .parse(&obs, &o, |unit| {
                let ast = unit.ast();
                let macros = match names {
                    Names::Unit => MacroNames::of(unit),
                    Names::Empty => MacroNames(Some(std::collections::BTreeSet::new())),
                    Names::Record(scope, gaps) => {
                        let symbols = unit.ast().symbols();
                        let pp = unit.pp_record().unwrap();
                        let names =
                            pp.defs().iter().map(|d| d.def.name().as_str(symbols).as_bytes());
                        MacroNames::from_record(scope, gaps, names)
                    }
                };
                let mut out = Vec::new();
                let mut stack = vec![ast.tu];
                while let Some(x) = stack.pop() {
                    let members: Vec<_> = ast.decls.members(x).collect();
                    for m in members.into_iter().rev() {
                        match ast.decls.get(m).kind() {
                            DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                                stack.push(m);
                            }
                            _ => {}
                        }
                    }
                    if ast.decls.get(x).kind() == DeclKind::Namespace {
                        let mut name = String::new();
                        ast.write_decl_name(x, false, &mut name);
                        out.push((name, opening_inline(ast, unit.sm(), &macros, x)));
                    }
                }
                out
            })
            .unwrap();
        r.unwrap()
    }

    /// WP-193 fix round 7 (GA1): `opening_inline` answers only for the whitelisted
    /// forms, read directly. Each condition of the whitelist has a row it alone
    /// decides; the `relocate_refusals` tests check the refusals they lead to.
    /// One case: its label, its source, its compiler arguments and the readings expected
    /// by namespace name, in order.
    type Case<'a> = (&'a str, &'a str, &'a [&'a str], &'a [(&'a str, WrittenInline)]);

    #[test]
    fn fr7_opening_inline_reads_only_the_whitelisted_forms() {
        use WrittenInline::{Inline, Plain, Unclear};
        let cases: &[Case<'_>] = &[
            (
                "forms",
                "namespace p {}\ninline namespace q {}\n",
                &[],
                &[("p", Plain), ("q", Inline)],
            ),
            (
                "nested",
                "namespace a::inline b::c {}\n",
                &[],
                &[("a", Plain), ("b", Inline), ("c", Plain)],
            ),
            (
                "blanks",
                "namespace\t\x0b\x0c a \r\n:: inline\r\nb {}\n",
                &[],
                &[("a", Plain), ("b", Inline)],
            ),
            // (bytes) a comment, a splice, an attribute, a string.
            ("comment", "namespace /**/ p {}\n", &[], &[("p", Unclear)]),
            ("splice", "inl\\\r\nine namespace p {}\n", &[], &[("p", Unclear)]),
            ("attr", "namespace [[deprecated]] p {}\n", &[], &[("p", Unclear)]),
            ("extern", "extern \"C++\" namespace p {}\n", &[], &[("p", Unclear)]),
            // (words) a macro spelling a component.
            (
                "component-macro",
                "#define A a\nnamespace A::p {}\n",
                &[],
                &[("a", Plain), ("p", Unclear)],
            ),
            // (form, macros) `inline` before the first component, from a keyword
            // macro, on a declaration that is not the first; the first, written
            // `inline` before the macro is defined, is `Unclear` too (fix round 8:
            // a macro defined anywhere in the unit).
            (
                "keyword-macro-form",
                "inline namespace p {}\n#define inline\nnamespace inline p {}\n",
                &[],
                &[("p", Unclear), ("p", Unclear)],
            ),
            // (macros, record) the same text as a first declaration written plain.
            (
                "keyword-macro-record",
                "namespace a {}\n#define inline\nnamespace a::inline p {}\n",
                &[],
                &[("a", Plain), ("a", Plain), ("p", Unclear)],
            ),
            // (the run) a name later in a macro body has no run, here on a
            // declaration that is not the first (the record check does not apply);
            // a name that begins its expansion reads the expanded run.
            (
                "name-in-macro-body",
                "namespace a { inline namespace p {} }\n#define IP inline p\nnamespace a::IP {}\n",
                &[],
                &[("a", Plain), ("p", Inline), ("a", Plain), ("p", Unclear)],
            ),
            ("name-begins-macro", "#define N p\nnamespace N {}\n", &[], &[("p", Plain)]),
            // Fix round 8 (HA1). (macros) a later declaration of an inline namespace
            // in nested form with `#define inline`: the form, the words and the flag
            // all say `Inline`; only the macro check refuses it.
            (
                "fr8-keyword-macro-later",
                "namespace a { inline namespace p {} }\n#define inline\nnamespace a::inline p {}\n",
                &[],
                &[("a", Plain), ("p", Unclear), ("a", Plain), ("p", Unclear)],
            ),
            // (macros) defined, then undefined, after the opening: still `Unclear`.
            (
                "fr8-macro-defined-after",
                "inline namespace p {}\n#define inline\n#undef inline\nnamespace q {}\n",
                &[],
                &[("p", Unclear), ("q", Plain)],
            ),
            // (macros) a command-line definition (`-D`), here of a component.
            (
                "fr8-macro-command-line",
                "namespace a::inline p {}\n",
                &["-Da=a"],
                &[("a", Plain), ("p", Unclear)],
            ),
            // (macros) a macro named `namespace`, undefined before the opening.
            (
                "fr8-macro-namespace",
                "#define namespace namespace\n#undef namespace\nnamespace p {}\n",
                &[],
                &[("p", Unclear)],
            ),
            // (record) a later declaration that reads the other way from the
            // entity's flag, with no macro: a plain reopening of an inline namespace.
            (
                "fr8-record-later",
                "inline namespace p {}\nnamespace p {}\n",
                &[],
                &[("p", Inline), ("p", Unclear)],
            ),
        ];
        for (tag, src, args, want) in cases {
            let got = readings(&format!("fr7-unit-{tag}"), src, args);
            let want: Vec<(String, WrittenInline)> =
                want.iter().map(|(n, r)| ((*n).to_owned(), *r)).collect();
            assert_eq!(got, want, "{tag}");
        }
    }

    /// Fix round 8: with no preprocessing record, every word may name a macro,
    /// so no opening with a run answers.
    #[test]
    fn fr8_no_record_reads_unclear() {
        use WrittenInline::Unclear;
        let got = readings_with("fr8-no-record", "namespace p {}\n", &[], false, Names::Unit);
        assert_eq!(got, vec![("p".to_owned(), Unclear)]);
    }

    /// Fix round 8: with the macro check, a macro in the run is `Unclear` before
    /// the words, form and run conditions are read. Those stay as defense in depth
    /// behind it (a definition Kiln's record missed): with no macro names known,
    /// each still answers `Unclear` alone on its row.
    #[test]
    fn fr8_each_condition_alone_without_the_macro_check() {
        use WrittenInline::{Inline, Plain, Unclear};
        let cases: &[Case<'_>] = &[
            // (words) a macro spelling a component.
            (
                "component-macro",
                "#define A a\nnamespace A::p {}\n",
                &[],
                &[("a", Plain), ("p", Unclear)],
            ),
            // (form) `inline` before the first component, from a keyword macro.
            (
                "keyword-macro-form",
                "inline namespace p {}\n#define inline\nnamespace inline p {}\n",
                &[],
                &[("p", Inline), ("p", Unclear)],
            ),
            // (the run) a name later in a macro body: the `inline` before `IP` is
            // the inner `q`'s, and `p`'s opening is written plain. Read from where
            // `IP` expands, `p` would be `namespace q::inline`, `Inline`, and agree
            // with its flag.
            (
                "name-later-in-macro-body",
                "namespace q { inline namespace q { inline namespace p {} } }\n#define IP q::p\nnamespace q::inline IP {}\n",
                &[],
                &[
                    ("q", Plain),
                    ("q", Inline),
                    ("p", Inline),
                    ("q", Plain),
                    ("q", Inline),
                    ("p", Unclear),
                ],
            ),
        ];
        for (tag, src, args, want) in cases {
            let got = readings_with(&format!("fr8-alone-{tag}"), src, args, true, Names::Empty);
            let want: Vec<(String, WrittenInline)> =
                want.iter().map(|(n, r)| ((*n).to_owned(), *r)).collect();
            assert_eq!(got, want, "{tag}");
        }
    }

    /// Fix round 9 (WA-I1): a run whose first token is spelled in a `#define` body
    /// read in one inclusion of a header and whose name is in the next inclusion
    /// of it is no run: both have the header's one `FileId`, and the bytes between
    /// (the rest of the `#define` line) are not the opening's tokens. Re-check i's
    /// `i1f` shape: the second inclusion's `X a::` expands the `X` the first
    /// inclusion defined, so the opening is `namespace a::inline a::legacy`, with
    /// `legacy` written plain; read across the two inclusions it was `namespace
    /// a::inline` before `legacy`, `Inline` with the component `a`. Now the
    /// spelled run is refused and the expanded run holds the `#define`: `Unclear`.
    /// (The inner `a`, written after the expansion of `X`, has `X` in its run.)
    #[test]
    fn fr9_a_run_across_two_inclusions_of_one_header_reads_unclear() {
        use WrittenInline::{Inline, Plain, Unclear};
        let b = "X a::\n#define X namespace a::inline\nlegacy {}\n";
        let main = "namespace a { inline namespace a { inline namespace legacy {} } }\nnamespace other { struct a { struct legacy {}; };\n#define X struct S :\n#include \"b.h\"\n; }\n#include \"b.h\"\n";
        let got = readings_in(
            "fr9-two-inclusions",
            &[("b.h", b), ("main.cpp", main)],
            &[],
            true,
            Names::Unit,
        );
        let want = [
            ("a", Plain),
            ("a", Inline),
            ("legacy", Inline),
            ("other", Plain),
            ("a", Plain),
            ("a", Unclear),
            ("legacy", Unclear),
        ];
        let want: Vec<(String, WrittenInline)> =
            want.iter().map(|(n, r)| ((*n).to_owned(), *r)).collect();
        assert_eq!(got, want);
        // The same with no macro names known: the inclusion check alone decides
        // (the words, form and record conditions all pass the cross-inclusion run).
        let got = readings_in(
            "fr9-two-inclusions-alone",
            &[("b.h", b), ("main.cpp", main)],
            &[],
            true,
            Names::Empty,
        );
        assert_eq!(got, want);
    }

    /// Fix round 9 (SF-1, N2 and the class audit): a record with a gap leaves the
    /// runs unread, so every opening with a run reads `Unclear` ([`record_gap`]).
    /// The record's names are the unit's own; only its scope and gaps are given,
    /// as [`MacroNames::of`] passes them to [`MacroNames::from_record`]. No test
    /// here reaches these gaps end to end at this pin: Kiln's `PpRecord` cannot be
    /// made or flagged outside Kiln (`PpRecord::new` and `set_flag` are
    /// crate-private); Slip refuses a PCH (`RESTORED`) and
    /// `-fkiln-pp-record=structure` before it parses; a header unit Kiln builds in
    /// the same parse is recorded (`import "b.h";` leaves the gaps empty, probed),
    /// so `IMPORTED` needs a module file or image; and running out of location
    /// space (`LOC_SPACE_EXHAUSTED`) needs 4 GiB of text.
    #[test]
    fn fr9_a_record_gap_leaves_every_run_unread() {
        use WrittenInline::{Inline, Plain, Unclear};
        let src = "namespace p {}\ninline namespace q {}\n";
        let full = PpRecordScope::Full;
        let rows = [
            ("none", Names::Record(full, RecordFlags::empty()), [Plain, Inline]),
            (
                "n2-structure",
                Names::Record(PpRecordScope::Structure, RecordFlags::empty()),
                [Unclear, Unclear],
            ),
            ("restored", Names::Record(full, RecordFlags::RESTORED), [Unclear, Unclear]),
            ("sf1-imported", Names::Record(full, RecordFlags::IMPORTED), [Unclear, Unclear]),
            (
                "loc-space",
                Names::Record(full, RecordFlags::LOC_SPACE_EXHAUSTED),
                [Unclear, Unclear],
            ),
            ("truncated", Names::Record(full, RecordFlags::TRUNCATED), [Plain, Inline]),
        ];
        for (tag, names, want) in rows {
            let got = readings_with(&format!("fr9-gap-{tag}"), src, &[], true, names);
            let want = vec![("p".to_owned(), want[0]), ("q".to_owned(), want[1])];
            assert_eq!(got, want, "{tag}");
        }
    }
}
