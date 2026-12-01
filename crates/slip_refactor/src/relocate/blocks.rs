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
use slip_kiln::kiln::ast::ids::{AnnId, AttrId, DeclId};
use slip_kiln::kiln::lex::{Interner, LexOptions, Lexer, Punct, Std, TokKind};
use slip_kiln::kiln::source::{ExpansionKind, FileId, Loc, SourceManager, Span};
use slip_kiln::ranges;
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::edits::{
    Claim, Edits, GroupMember, InsertClaim, MacroSite, Piece, PinEntry, PinSite, Place, Reason,
    Role, SCHEME, Stance, Subject, tiers,
};
use slip_model::editset::InsertSite;
use slip_model::migrate::{
    BASIS_EXT_NS_WRAP_META, BasisLookup, BasisPartLoader, BasisRoot, BlockDisposition,
    BlockRefusalKind, Consulted, MigrateRule, NsWrapMetaBasis,
};
use slip_model::transform::Ownership;
use slip_model::{Counter, Digest, FileRef};

use super::opening::{
    OpeningWriter, header_copyable, macro_header_note, opening_writer, owned_macro_header,
};
use super::{
    FileCache, FriendTies, MultiRead, NsCache, friend_ties, is_synthetic_or_invalid,
    namespace_scope_unit, unit_key,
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
    insert_groups: Vec<Vec<GroupMember>>,
    pins: BTreeMap<RawPinSite, BTreeSet<Digest>>,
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
            insert_groups: Vec::new(),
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
    ///
    /// Invariant (`09` §5.3, "a refusal pins something"; WP-194 fix round 1,
    /// ruling 3): `pin_set` is empty only for a reason no pin can cure
    /// ([`Reason::NestedOpening`]); a caller with no mover to pin keeps the
    /// opening whole instead.
    ///
    /// # Errors
    ///
    /// Returns `Err` if `file` is unknown to `files`, or the invariant fails.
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
        if pin_set.is_empty() && !refusal_uncurable(reason) {
            debug_assert!(false, "refusal {reason:?} at {file:?}:{lo}..{hi} pins nothing");
            return Err(format!(
                "refusal {reason:?} at {file:?}:{lo}..{hi} pins nothing (09 §5.3)"
            ));
        }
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
        merge_pin_set(&mut self.pins, RawPinSite::Range(file, lo, hi), pin_set);
        Ok(())
    }

    /// Records a `refuse` claim that no pin can cure (`pin none`), with `note`
    /// naming the action the user takes to cure it (WP-194 fix round 3, ruling 3:
    /// never one the user cannot take).
    ///
    /// The claim must be global, decided from the basis and never from this
    /// unit's parse alone: the join absorbs every other observer's pins into an
    /// empty set (`spec/migrate.md` §8.3), so a per-observer "no pin" would make
    /// a curable refusal incurable (WP-194 fix round 4, MF-D1).
    ///
    /// # Errors
    ///
    /// Returns `Err` if `file` is unknown to `files`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_refuse_no_pin(
        &mut self,
        file: FileId,
        lo: u64,
        hi: u64,
        reason: Reason,
        tiers: u64,
        macro_site: Option<MacroSite>,
        note: Vec<u8>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<(), String> {
        self.ensure_file(file, files)?;
        self.claims.push(RawClaim {
            file,
            lo,
            hi,
            stance: Stance::Refuse,
            pieces: Vec::new(),
            subjects: Vec::new(),
            reason,
            tiers,
            macro_site,
            notes: vec![note],
        });
        merge_pin_set(&mut self.pins, RawPinSite::Range(file, lo, hi), Vec::new());
        Ok(())
    }

    /// Adds `note` to the last claim pushed (a refusal's detail), keeping the
    /// notes sorted and distinct.
    pub fn note_last_claim(&mut self, note: Vec<u8>) {
        if let Some(c) = self.claims.last_mut()
            && let Err(i) = c.notes.binary_search(&note)
        {
            c.notes.insert(i, note);
        }
    }

    /// Records an insertion claim (and its pin set if `stance == Refuse`),
    /// returning its pre-normalise index for [`Self::push_insert_group`].
    ///
    /// Any `Piece::Copy` inside `claim.pieces` is remapped to `file` on [`Self::finish`].
    pub fn push_insertion(
        &mut self,
        file: FileId,
        claim: InsertClaim,
        pin_set: Option<Vec<Digest>>,
        files: &dyn Fn(FileId) -> Option<FileRef>,
    ) -> Result<u64, String> {
        self.ensure_file(file, files)?;
        if let Some(ps) = pin_set {
            merge_pin_set(
                &mut self.pins,
                RawPinSite::Insert(file, claim.at, claim.side, claim.rank),
                ps,
            );
        }
        let idx = self.insertions.len() as u64;
        self.insertions.push(RawInsertClaim { file, claim });
        Ok(idx)
    }

    /// Records an atomic insertion group of two or more claim members (carried
    /// through [`Edits::normalise`]).
    pub fn push_insert_group(&mut self, members: Vec<GroupMember>) {
        if members.len() >= 2 {
            self.insert_groups.push(members);
        }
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
                let idx = file_idx(ic.file);
                ic.claim.file = idx;
                for p in &mut ic.claim.pieces {
                    if let Piece::Copy(place) = p {
                        place.file = idx;
                    }
                }
                ic.claim
            })
            .collect();

        let subjects: Vec<Subject> = self.subjects.into_values().collect();

        // Remap pin entries to indexed `files` before moving `files` into `Edits`,
        // merging any duplicate FileIds that resolved to the same real path (with
        // empty/`pin none` absorbing per `spec/migrate.md` §8.3), and sorting
        // strictly ascending by `PinSite`.
        let mut pin_map: BTreeMap<PinSite, BTreeSet<Digest>> = BTreeMap::new();
        for (raw_site, ks) in self.pins {
            let site = match raw_site {
                RawPinSite::Range(fid, lo, hi) => {
                    PinSite::Range(Place { file: file_idx(fid), lo, hi })
                }
                RawPinSite::Insert(fid, at, side, rank) => {
                    PinSite::Insert(InsertSite { file: file_idx(fid), at, side, rank })
                }
            };
            merge_pin_set(&mut pin_map, site, ks);
        }
        let pins = if pin_map.is_empty() {
            None
        } else {
            Some(
                pin_map
                    .into_iter()
                    .map(|(site, ks)| PinEntry { site, pins: ks.into_iter().collect() })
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
            insert_groups: self.insert_groups,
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
    let mut ns_cache = NsCache::new(rule);
    let mut file_cache = FileCache::new(ownership, subject_path);
    let ties = friend_ties(unit, keys, &mut ns_cache, &mut file_cache);

    let old_ident = rule.from.last().ok_or("migrate rule `from` is empty")?.as_slice();
    let new_tail = rule_new_tail(rule)?;
    let replacement_pieces = qualified_name_pieces(new_tail);

    let meta_basis = match basis.root_extension(BASIS_EXT_NS_WRAP_META) {
        Some(bytes) => NsWrapMetaBasis::from_bytes(bytes)
            .map_err(|e| format!("decode root extension kind 40 (ns_wrap_meta): {e}"))?,
        None => NsWrapMetaBasis::default(),
    };
    let mut cond_maps: BTreeMap<FileId, super::wrap::FileCondMap> = BTreeMap::new();
    let multi_read = MultiRead::of(unit);

    let mut openings_seen = 0u64;
    let mut renamed = 0u64;
    let mut kept = 0u64;
    let mut macro_votes = 0u64;
    let mut refused = 0u64;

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
        let movers = collect_block_movers(ast, sm, d, keys, &mut file_cache, &ties, basis)?;
        for (&k, disp) in &movers {
            builder.ensure_subject(k, disp.clone());
        }
        let mover_keys: Vec<Digest> = movers.keys().copied().collect();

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

        // W1: when the opening needs rename, honour every block-level refusal recorded in
        // `decision.refusals` (`lo == open_offset`), writing `refuse` with its basis pins
        // at the opening's anchor.
        if needs_rename {
            let block_refusals: Vec<_> =
                decision.refusals.iter().filter(|r| r.lo == open_offset).collect();
            if !block_refusals.is_empty() {
                let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                    opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
                // WP-194 fix round 5 (N-E3): the fold infers macro-written braces
                // from body bounds a byte peek made (`members.rs`); where every
                // token of the header and braces is a file token, no macro wrote
                // them: the bytes are not the plain `{`/`}` (a digraph), so the
                // refusal is `not_plain`, cause `kiln/opening-header-tokens`.
                let file_written = opening_writer(sm, ast.decls.get(d).loc(), ext, &mut file_cache)
                    == OpeningWriter::File;
                for rf in block_refusals {
                    if rf.pins.is_empty() {
                        continue;
                    }
                    let reason = match rf.kind {
                        BlockRefusalKind::IncludeSplit => Reason::IncludeSplit,
                        BlockRefusalKind::MacroBody if file_written => Reason::NotPlain,
                        BlockRefusalKind::MacroBody => Reason::MacroBody,
                        BlockRefusalKind::UnkeyedUnit => Reason::UnkeyedUnit,
                    };
                    for &k in &rf.pins {
                        let disp = movers.get(&k).cloned().unwrap_or_else(|| format!("{k}"));
                        builder.ensure_subject(k, disp);
                    }
                    builder.push_refuse(
                        anc_file,
                        anc_lo,
                        anc_hi,
                        reason,
                        rf.pins.clone(),
                        rf.pins.clone(),
                        anc_tier,
                        anc_macro.clone(),
                        files,
                    )?;
                    if reason == Reason::NotPlain {
                        builder.note_last_claim(super::wrap::opening_header_tokens_note(
                            super::wrap::OPENING_HEADER_TOKENS_QUERY,
                        ));
                    }
                    // The detail of an owned macro's inexact header (ruling 4).
                    if reason == Reason::MacroBody
                        && opening_writer(sm, ast.decls.get(d).loc(), ext, &mut file_cache)
                            .is_owned_macro()
                        && owned_macro_header(sm, ast, ext, Some(d)).is_none()
                        && !header_copyable(sm, ext, open_file, open_offset)
                        && let Some(note) = macro_header_note(sm, ext)
                    {
                        builder.note_last_claim(note);
                    }
                    refused += 1;
                }
                continue;
            }

            // W2: for a multi-component `--to` tail, `inline namespace a::b` and
            // `namespace [[attr]] a::b` are ill-formed in C++; refuse with a named
            // reason. WP-194 fix round 5 (ruling 4, SF-E2, reversing WP-193 fix round
            // 1 ruling 3): pinning the root's movers keeps the root whole, which
            // cures it, so a refusal whose pins cure lists them: this unit's movers
            // with the root's over every observer (kind 41). `pin none` only when
            // the basis lists none.
            if new_tail.len() > 1
                && opening_forbids_multi_component_tail(
                    ast,
                    sm,
                    d,
                    ext.body,
                    open_file,
                    open_offset,
                )
            {
                let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                    opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
                let mut pins: BTreeSet<Digest> = mover_keys.iter().copied().collect();
                for k in super::wrap::basis_root_movers(basis, &file_path, open_offset)? {
                    if pins.insert(k) {
                        builder.ensure_subject(k, format!("{k}"));
                    }
                }
                let pins: Vec<Digest> = pins.into_iter().collect();
                builder.push_refuse(
                    anc_file,
                    anc_lo,
                    anc_hi,
                    Reason::NestedOpening,
                    pins.clone(),
                    pins,
                    anc_tier,
                    anc_macro,
                    files,
                )?;
                refused += 1;
                continue;
            }
        }

        // Who writes the opening: the one predicate `plan_wraps` also asks (WP-194 fix
        // round 1, ruling 1). An opening some token of which a macro outside the owned
        // files writes (`INL namespace legacy {` with a read-only `INL`) is `09` §9.3
        // row 2: refuse `macro_body` pinning the movers, or keep it when none (W4).
        let writer = opening_writer(sm, ast.decls.get(d).loc(), ext, &mut file_cache);

        // WP-194 fix round 5 (ruling 2, i1h): an edit in a file this unit reads more
        // than once is made from one inclusion's reading; Kiln does not record how
        // the others read those bytes (one spelled `legacy` the namespace in one
        // inclusion and a base class in another). Refuse `include_split` (cause
        // `kiln/per-inclusion-reading`) pinning the root's movers over every
        // observer, so the root stays whole and nothing in the file is edited.
        let owned_def = if writer.is_owned_macro() {
            owned_macro_body_token(sm, ext.name, old_ident, &mut file_cache)
        } else {
            None
        };
        let macro_movers: Vec<Digest> = owned_def
            .and_then(|(df, dlo, dhi)| {
                file_cache.path(df).and_then(|p| meta_basis.renaming_macro(p, dlo, dhi))
            })
            .map(|m| m.movers.clone())
            .unwrap_or_default();
        if (needs_rename || !macro_movers.is_empty())
            && (multi_read.contains(open_file)
                || owned_def.is_some_and(|(df, _, _)| multi_read.contains(df)))
        {
            let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
            let mut pins: BTreeSet<Digest> = mover_keys.iter().copied().collect();
            pins.extend(super::wrap::basis_root_movers(basis, &file_path, open_offset)?);
            pins.extend(macro_movers);
            if pins.is_empty() {
                builder.push_refuse_no_pin(
                    anc_file,
                    anc_lo,
                    anc_hi,
                    Reason::IncludeSplit,
                    anc_tier,
                    anc_macro,
                    MultiRead::note(),
                    files,
                )?;
            } else {
                for &k in &pins {
                    let disp = movers.get(&k).cloned().unwrap_or_else(|| format!("{k}"));
                    builder.ensure_subject(k, disp);
                }
                let pins: Vec<Digest> = pins.into_iter().collect();
                builder.push_refuse(
                    anc_file,
                    anc_lo,
                    anc_hi,
                    Reason::IncludeSplit,
                    pins.clone(),
                    pins,
                    anc_tier,
                    anc_macro,
                    files,
                )?;
                builder.note_last_claim(MultiRead::note());
            }
            refused += 1;
            continue;
        }

        // Only a `Mixed` root needs the header respelled (`AllMovers` renames the
        // name where it is written), and a macro-written name is classified below
        // at its own site (`macro_body` for a read-only `NSNAME`, `crossing` for an
        // argument).
        if needs_rename
            && writer == OpeningWriter::OtherMacro
            && decision.disposition == BlockDisposition::Mixed
            && !ext.name.lo.is_macro()
        {
            let (anc_file, anc_lo, anc_hi, anc_tier, anc_macro) =
                opening_anchor(unit, ext.full.lo, open_file, open_offset, close_offset);
            if mover_keys.is_empty() {
                builder.push_keep(anc_file, anc_lo, anc_hi, anc_tier, anc_macro, files)?;
                kept += 1;
            } else {
                builder.push_refuse(
                    anc_file,
                    anc_lo,
                    anc_hi,
                    Reason::MacroBody,
                    mover_keys.clone(),
                    mover_keys,
                    anc_tier,
                    anc_macro,
                    files,
                )?;
                refused += 1;
            }
            continue;
        }

        // `09` §5.1 M4: if a Mixed root opening whose header is the file's bytes begins
        // directly with a stayer run (nothing but whitespace/comments after `{`), the
        // root opening keeps its name (`legacy`) and only the trailing half is inserted
        // by M4-M1b.
        let m4_keeps_root = if needs_rename && decision.disposition == BlockDisposition::Mixed {
            let cond_map = cond_maps
                .entry(open_file)
                .or_insert_with(|| super::wrap::FileCondMap::build(unit, open_file));
            super::wrap::m4_leading_omitted_for_root(
                sm.text(open_file).as_bytes(),
                &decision,
                writer,
                cond_map,
            )
        } else {
            false
        };

        // Classify the root opening's name token (`ext.name`).
        let located = sites.name_token(ext.name, old_ident);
        match located {
            // Tier 0 in an owned file: M1 / M3 rename, or M2 / M4 keep vote.
            Located::At { file: name_file, lo, hi, tier: tiers::T0, macro_site: None } => {
                if needs_rename && !m4_keeps_root {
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
                // WP-194 FR2 (ruling 1): the body is an owned rename point only when the
                // one writer predicate says an owned macro writes the opening; a
                // read-only `RO_BEGIN` expanding an owned `OWN_BEGIN` is row 2.
                let owned_body = owned_macro_body_token(sm, ext.name, old_ident, &mut file_cache);
                if let Some((def_file, def_lo, def_hi)) = owned_body
                    && writer.is_owned_macro()
                {
                    // §9.3 row 1: owned macro body -> vote at the body token (`tiers::T2`,
                    // `spec/edits.md` §4.7); `macro_site` is set iff the invocation is in `def_file`.
                    // If some other expansion of this owned macro renames, an `AllStayers`
                    // expansion wraps its stayers whole (in `plan_wraps`) and votes `replace`
                    // so the macro definition edit is unanimous.
                    let macro_renames_elsewhere = file_cache
                        .path(def_file)
                        .is_some_and(|p| meta_basis.is_renaming_macro(p, def_lo, def_hi));
                    let body_macro = invocation_macro_site(unit, ext.name.lo, def_file);
                    if needs_rename || macro_renames_elsewhere {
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
                } else if let Some((def_file, def_lo, def_hi)) = owned_body {
                    // Row 2 over an owned body that is not renamed here: a `keep` vote at
                    // the body token, so that no other expansion renames it unseen.
                    let body_macro = invocation_macro_site(unit, ext.name.lo, def_file);
                    builder.push_keep(def_file, def_lo, def_hi, tiers::T2, body_macro, files)?;
                    macro_votes += 1;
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

    // Both writers read whether a root is renamed from the basis alone (WP-194 fix
    // round 2, ruling 3).
    super::wrap::plan_wraps(
        unit,
        rule,
        ownership,
        &mut keys,
        &mut basis,
        files,
        subject_path,
        &mut builder,
    )?;
    plan_blocks(unit, rule, ownership, &mut keys, &mut basis, files, subject_path, &mut builder)?;

    let (edits, pins, counters) = builder.finish(transform_id);
    let consulted = basis.into_consulted();
    Ok(MigratePlan { edits, pins, consulted, counters })
}

// ---------------------------------------------------------------------------
// Helpers

/// `true` iff no pin cures a refusal for `reason`, so it may pin nothing: a
/// multi-component `--to` tail on an opening that cannot take it (`09` §5.3).
fn refusal_uncurable(reason: Reason) -> bool {
    matches!(reason, Reason::NestedOpening)
}

/// Merges `pins` into `map[site]` with empty (`pin none`, incurable) absorbing
/// (`spec/migrate.md` §8.3).
fn merge_pin_set<K: Ord>(
    map: &mut BTreeMap<K, BTreeSet<Digest>>,
    site: K,
    pins: impl IntoIterator<Item = Digest>,
) {
    let incoming: BTreeSet<Digest> = pins.into_iter().collect();
    match map.entry(site) {
        std::collections::btree_map::Entry::Vacant(e) => {
            e.insert(incoming);
        }
        std::collections::btree_map::Entry::Occupied(mut e) => {
            if incoming.is_empty() || e.get().is_empty() {
                e.get_mut().clear();
            } else {
                e.get_mut().extend(incoming);
            }
        }
    }
}

/// Returns the replaced destination tail components for `rule`.
pub(super) fn rule_new_tail(rule: &MigrateRule) -> Result<&[Vec<u8>], String> {
    if rule.from.len() == 1 {
        Ok(rule.to.as_slice())
    } else {
        let parent_len = rule.from.len() - 1;
        if rule.to.len() < rule.from.len() || rule.to[..parent_len] != rule.from[..parent_len] {
            return Err(
                "plan_blocks: multi-component `--from` with a different parent prefix than `--to` is not supported"
                    .to_owned(),
            );
        }
        Ok(&rule.to[parent_len..])
    }
}

/// Builds a qualified namespace tail as structured `Piece`s (`Identifier`,
/// interleaved with `Literal("::")`), never string-joined code (WP-193 W2).
pub(super) fn qualified_name_pieces(components: &[Vec<u8>]) -> Vec<Piece> {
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
pub(super) fn opening_anchor(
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
pub(super) fn opening_forbids_multi_component_tail(
    ast: &Ast,
    sm: &SourceManager,
    d: DeclId,
    body: Span,
    open_file: FileId,
    open_offset: u64,
) -> bool {
    if ast.decls.namespace(d).is_some_and(NamespaceData::is_inline) {
        return true;
    }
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

    // Also lex the opening header slice so empty `[[]]`, unknown `[[vendor::x]]`,
    // and GNU `__attribute__((...))` attributes (even when dropped by sema or
    // attached to the innermost nested component) are caught without false positives
    // inside comments.
    if let Some(end) = header_end
        && let Some(slice) = sm.text(open_file).get(open_offset as usize..end as usize)
        && header_has_attribute_tokens(slice)
    {
        return true;
    }
    false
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

fn header_has_attribute_tokens(slice: &str) -> bool {
    let sm = SourceManager::new();
    let Ok(file) = sm.add_virtual("<ns-header>", slice.to_owned()) else {
        return false;
    };
    let interner = Interner::new();
    let attr_gnu = interner.intern("__attribute__");
    let attr_gnu_short = interner.intern("__attribute");
    let attr_declspec = interner.intern("__declspec");
    let opts = LexOptions::new(Std::Cxx26);
    let base = sm.loc(file, 0);
    let mut lx = Lexer::new(&sm, &interner, file, base, opts);
    loop {
        let tok = lx.next();
        match tok.kind {
            TokKind::Eof => return false,
            TokKind::Punct(Punct::LSquare) => return true,
            TokKind::Identifier(sym)
                if sym == attr_gnu || sym == attr_gnu_short || sym == attr_declspec =>
            {
                return true;
            }
            _ => {}
        }
    }
}

/// File span `(file, open_offset, close_offset)` of a namespace opening's `ext.full`,
/// matching `members.rs`'s `file_span_offsets`.
pub(super) fn opening_file_span(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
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
/// owned macro definition file, returns `Some((def_file, lo, hi))`. `None` for a
/// name that is a file token (`INL namespace legacy {` with an owned `INL`): its
/// opening is owned-macro written, but its name is not in a macro body (WP-194
/// fix round 1).
pub(super) fn owned_macro_body_token(
    sm: &SourceManager,
    name: Span,
    old_ident: &[u8],
    file_cache: &mut FileCache<'_>,
) -> Option<(FileId, u64, u64)> {
    // A macro body's token: not a file token, and not a macro argument
    // (`NS_SUB(legacy)` is tier 1, `09` §5.1 M1).
    if !name.lo.is_macro()
        || !sm
            .expansion_info(name.lo)
            .is_some_and(|e| matches!(e.kind, ExpansionKind::Macro { .. }))
    {
        return None;
    }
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
pub(super) fn invocation_range(unit: &Unit<'_>, loc: Loc) -> Option<(FileId, u64, u64)> {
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
pub(super) fn invocation_macro_site(
    unit: &Unit<'_>,
    loc: Loc,
    claim_file: FileId,
) -> Option<MacroSite> {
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
pub(super) fn collect_block_movers<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    ns_decl: DeclId,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
    basis: &mut BasisLookup<'_, L>,
) -> Result<BTreeMap<Digest, String>, String> {
    collect_block_sides(ast, sm, ns_decl, keys, file_cache, ties, basis).map(|(m, _)| m)
}

/// [`collect_block_movers`], and whether the opening's subtree holds a stayer.
pub(super) fn collect_block_sides<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    ns_decl: DeclId,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
    basis: &mut BasisLookup<'_, L>,
) -> Result<(BTreeMap<Digest, String>, bool), String> {
    let mut movers: BTreeMap<Digest, String> = BTreeMap::new();
    let mut has_stayer = false;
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
                // M6: directives, using-declarations, aliases, static_asserts, etc. are not units.
                DeclKind::UsingDirective
                | DeclKind::Using
                | DeclKind::UsingShadow
                | DeclKind::UsingEnum
                | DeclKind::NamespaceAlias
                | DeclKind::StaticAssert
                | DeclKind::AccessSpec
                | DeclKind::Empty => continue,
                _ => {}
            }

            let unit_ent = namespace_scope_unit(ast, keys, member);
            let Some(k) = unit_key(ast, sm, keys, file_cache, unit_ent) else {
                continue;
            };
            if seen_units.insert(k) {
                if basis.is_stay(&k)? {
                    has_stayer = true;
                } else {
                    let mut disp = slip_digest::display_name(ast, unit_ent);
                    if disp.is_empty() {
                        disp = format!("{k}");
                    }
                    movers.insert(k, disp);
                }
            }
            // Include any friend-first entity tied to `unit_ent` (WB4 / U4) if it moves.
            if let Some(friends) = ties.by_class.get(&k) {
                for &fk in friends {
                    if !seen_units.insert(fk) {
                        continue;
                    }
                    if basis.is_stay(&fk)? {
                        has_stayer = true;
                    } else {
                        movers.entry(fk).or_insert_with(|| format!("{fk}"));
                    }
                }
            }
        }
    }

    Ok((movers, has_stayer))
}
