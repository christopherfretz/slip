//! [`KilnSubject`]: the [`Subject`] over one parsed unit of Kiln
//! (`spec/api.md` §5, §6; `docs/wp/WP-083.md`).
//!
//! WP-083 answers entities, lookup and structure (`entities.rs`,
//! `lookup.rs`); WP-085 references, ranges, places and the written
//! declarations (`references.rs`); WP-086 calls and the extents of
//! expressions (`calls.rs`): `calls_to`, `callee`, `callee_reference`,
//! `arguments`, and `extent`, `tiers` and `place` of an expression (the
//! live expressions are the calls and their arguments); WP-095 the keys
//! (`keys.rs`): `unit_keys`, `rename_rule`, `entity_key`, answered by
//! `slip_digest::query::Keys` on a thread of its own while
//! [`KilnSubject::with_keys`] runs.
//!
//! Entities are read from Kiln's declaration arena, references from its
//! written-reference and declaration-extent tables (`slip_kiln::written`),
//! which the unit must have recorded. What needs the unit is read when
//! the subject is made; what is costly otherwise is built on first use
//! and kept for the life of the subject: the template parameters' owners
//! (`entities.rs`), one name index per scope that `lookup` reaches
//! (`lookup.rs`), the references by origin and by extent
//! (`references.rs`), each file's bytes.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::kiln::source::{ExpansionKind, FileId, Loc, SourceManager, Span};
use slip_kiln::ranges::{self, NoRange};
use slip_model::FileRef;
use slip_model::edits::{MacroSite, Reason as ModelReason, tiers as model_tiers};
use slip_model::keys::Rule;

use crate::subject::{
    Declaration, Entity, Expression, File, PlaceOf, Range, Reference, StancePlace, Subject,
    Unqualified, Value,
};
use crate::wire::{self, Errc};

mod calls;
mod entities;
mod keys;
mod lookup;
mod references;

pub use calls::{CallSite, ExtentCensus, NoExtent};
pub use keys::{Keyed, Why};
pub use references::name_token;

/// Unit order (§1): `slip_kiln::ranges`' comparator (WP-084), which
/// replaced WP-083's own, except that an invalid location (a declaration
/// Kiln made, with no place) sorts after every valid one, as WP-083's did
/// (its mutant M17); `ranges` puts it first.
pub fn unit_order(sm: &SourceManager, a: Loc, b: Loc) -> std::cmp::Ordering {
    match (a.is_valid(), b.is_valid()) {
        (true, true) => ranges::unit_order(sm, a, b),
        (va, vb) => vb.cmp(&va),
    }
}

/// A file of the subject: its path and its bytes.
type SubjectFile<'u> = (Vec<u8>, Cow<'u, [u8]>);

/// The subject over one unit of Kiln, for entities, lookup and structure.
pub struct KilnSubject<'u> {
    ast: &'u Ast,
    sm: &'u SourceManager,
    /// Per buffer (in `SourceManager::file_ids` order), its subject path
    /// (its real path for a unit of the run); `None` for a buffer that is
    /// no file of the subject. Copied out when the subject is made.
    paths: Vec<Option<Cow<'u, [u8]>>>,
    /// The unit's main file, when it is a file of the subject.
    main_file: Option<File>,
    owned: &'u (dyn Fn(&[u8]) -> bool + Sync),
    /// Per buffer: its path and its bytes, once asked.
    files: Vec<OnceLock<Option<SubjectFile<'u>>>>,
    /// Template parameter → its template (`entities.rs`).
    parm_owner: OnceLock<HashMap<u32, u32>>,
    /// The name index of each scope `lookup` reached (`lookup.rs`). The
    /// lock is held only to read or insert, never while an index is
    /// built: two threads may build one index twice, to the same value.
    scopes: Mutex<HashMap<u32, Arc<lookup::Index>>>,
    /// References, ranges and written declarations (`references.rs`).
    names: references::Names,
    /// The unit's tokens, for the end of a token (`calls.rs`).
    tokens: slip_kiln::Tokens<'u>,
    /// Kiln's exact written expression extents (`kiln_parse::ExprExtents`,
    /// Kiln WP-2327), built on first use (`calls.rs`).
    expr_extents: OnceLock<slip_kiln::kiln::parse::ExprExtents<'u>>,
    /// The unit's written references, read when the subject is made (the
    /// unit is not kept); a reference is numbered by its index here, plus
    /// one (`calls.rs`).
    refs: Vec<slip_kiln::written::WrittenRef>,
    /// The indexes in `refs` of the entries whose name starts at a
    /// location, by the location (`calls.rs`).
    ref_names: OnceLock<HashMap<u32, Vec<u32>>>,
    /// The calls of the unit (`calls.rs`).
    calls: OnceLock<calls::Index>,
    /// The tiers of each extent of a live expression (`calls.rs`).
    call_tiers: OnceLock<HashMap<Range, [bool; 2]>>,
    /// The running key server, inside `with_keys` (`keys.rs`).
    keys: Mutex<Option<keys::Link>>,
    /// What the holder of a reference reads of Kiln's tables (`keys.rs`).
    key_tables: OnceLock<keys::Tables>,
    /// What the subject keeps of its key servers (`keys.rs`).
    key_state: keys::KeyState,
}

impl std::fmt::Debug for KilnSubject<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KilnSubject")
            .field("declarations", &self.ast.decls.len())
            .field("scopes_indexed", &self.scopes().len())
            .field("names", &self.names)
            .finish_non_exhaustive()
    }
}

impl<'u> KilnSubject<'u> {
    /// `owned`: the run's ownership, by subject file (its real path).
    /// The subject keeps the unit's AST, source manager and real paths,
    /// and what it read from the unit's tables, not the unit (which holds
    /// the Oven, and is not `Sync`). `Err` when the unit was parsed
    /// without Kiln's written-reference and declaration-extent tables
    /// (`ParseOptions::written`): its references cannot be told.
    pub fn new(
        unit: &'u slip_kiln::Unit<'u>,
        owned: &'u (dyn Fn(&[u8]) -> bool + Sync),
    ) -> Result<KilnSubject<'u>, String> {
        KilnSubject::from_parts(unit, |f| unit.real_path(f).map(Cow::Borrowed), owned)
    }

    /// The subject over a snippet's unit (`slip_kiln::snippet`, for tests):
    /// a snippet's path is its subject path; a buffer the front end made
    /// itself is no file of the subject.
    /// Parsed with `slip_kiln::snippet::parse_with_tables`; `Err` as for
    /// [`Self::new`].
    pub fn from_snippet(
        p: &'u slip_kiln::snippet::Parsed<'u>,
        owned: &'u (dyn Fn(&[u8]) -> bool + Sync),
    ) -> Result<KilnSubject<'u>, String> {
        KilnSubject::from_parts(
            p.unit(),
            |id| p.path(id).map(|x| Cow::Owned(x.as_bytes().to_vec())),
            owned,
        )
    }

    /// The subject over `unit`, with `path`, the subject path of each of
    /// its buffers that is a file of the subject (asked once per buffer,
    /// here). It keeps the unit's AST, source manager and tokens, and
    /// what it reads from the unit's tables, not the unit.
    fn from_parts(
        unit: &'u slip_kiln::Unit<'u>,
        path: impl Fn(FileId) -> Option<Cow<'u, [u8]>>,
        owned: &'u (dyn Fn(&[u8]) -> bool + Sync),
    ) -> Result<KilnSubject<'u>, String> {
        if !slip_kiln::written::recorded(unit) {
            return Err("the unit was parsed without Kiln's written-reference and \
                        declaration-extent tables (ParseOptions::written)"
                .to_owned());
        }
        let (ast, sm): (&'u Ast, &'u SourceManager) = (unit.ast(), unit.sm());
        let paths: Vec<Option<Cow<'u, [u8]>>> = sm.file_ids().map(path).collect();
        let main_file = unit
            .main_file()
            .filter(|f| paths.get(f.index()).and_then(Option::as_ref).is_some())
            .map(Self::file_number);
        let mut s = KilnSubject {
            ast,
            sm,
            paths,
            main_file,
            owned,
            files: (0..sm.file_count()).map(|_| OnceLock::new()).collect(),
            parm_owner: OnceLock::new(),
            scopes: Mutex::new(HashMap::new()),
            tokens: unit.tokens(),
            expr_extents: OnceLock::new(),
            refs: slip_kiln::written::written_refs(unit),
            ref_names: OnceLock::new(),
            calls: OnceLock::new(),
            call_tiers: OnceLock::new(),
            keys: Mutex::new(None),
            key_tables: OnceLock::new(),
            key_state: keys::KeyState::default(),
            names: references::Names::default(),
        };
        s.names = references::Names::build(&s, unit);
        let live: std::collections::HashSet<u32> = (1..=u32::try_from(ast.decls.len())
            .unwrap_or(u32::MAX))
            .filter(|&n| s.decl(n).is_some_and(|d| s.is_declaration(d)))
            .collect();
        s.names.add_declaration_tiers(|d| live.contains(&d));
        Ok(s)
    }

    /// The scope indexes (a poisoned lock is as good: an index is inserted
    /// whole or not at all).
    fn scopes(&self) -> MutexGuard<'_, HashMap<u32, Arc<lookup::Index>>> {
        self.scopes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The subject path of buffer `id`.
    fn path(&self, id: FileId) -> Option<&[u8]> {
        self.paths.get(id.index()).and_then(|p| p.as_deref())
    }

    /// The subject's number for entity `e`'s declaration that is the
    /// entity. For tests and for WP-085: `e` must be live.
    pub fn entity_number(&self, d: DeclId) -> Entity {
        Entity(self.entity(d).index())
    }

    /// The buffer of file `f` with its path and bytes, when `f` is a file
    /// of the subject.
    fn file(&self, f: File) -> Option<&SubjectFile<'u>> {
        let i = (f.0 as usize).checked_sub(1)?;
        let cell = self.files.get(i)?;
        cell.get_or_init(|| {
            let id = self.sm.file_ids().nth(i)?;
            let path = self.path(id)?.to_vec();
            let bytes = self.sm.original_bytes(id)?;
            u32::try_from(bytes.len()).ok()?;
            Some((path, bytes))
        })
        .as_ref()
    }

    /// The file handle of buffer `id`.
    fn file_number(id: FileId) -> File {
        File(id.index() as u32 + 1)
    }

    /// Unit order of two locations: `slip_kiln::ranges`' (WP-084).
    fn order(&self, a: Loc, b: Loc) -> std::cmp::Ordering {
        unit_order(self.sm, a, b)
    }

    fn describe_loc(&self, loc: Loc) -> String {
        match self.sm.line_col(loc) {
            Some(lc) => {
                let name = self.path(lc.file).map_or_else(
                    || self.sm.file_name(lc.file).to_owned(),
                    |p| String::from_utf8_lossy(p).into_owned(),
                );
                format!("{name}:{}:{}", lc.line, lc.col)
            }
            None => "<no location>".to_owned(),
        }
    }

    /// Outermost macro invocation name token for `loc`, when `loc` is a macro
    /// location and the invocation name token lies in a clean subject file.
    fn invocation_name_token(&self, loc: Loc) -> Option<(Range, MacroSite)> {
        if !loc.is_macro() {
            return None;
        }
        let at = self.sm.expansion_loc(loc);
        let nfr = ranges::file_range_of_tokens(&self.tokens, at, at)?;
        self.path(nfr.file)?;
        if !self.sm.load_report(nfr.file).is_clean() {
            return None;
        }
        let f = Self::file_number(nfr.file);
        self.file(f)?;
        let name = self
            .sm
            .text(nfr.file)
            .as_bytes()
            .get(nfr.lo as usize..nfr.hi as usize)
            .unwrap_or_default()
            .to_vec();
        Some((
            Range { file: f, lo: nfr.lo, hi: nfr.hi },
            MacroSite { name_start: u64::from(nfr.lo), name },
        ))
    }

    /// Classifies why a node at `first` (with optional token `span`) has no
    /// tier-0/1 range, mirroring `slip_kiln::sites::Sites::written`.
    fn classify_null_extent(&self, first: Loc, span: Option<Span>) -> (ModelReason, u64) {
        const MAX_STEPS: usize = 1 << 16;
        let sm = self.sm;
        let mut loc = first;
        let mut steps = 0usize;
        while let Some(e) = sm.expansion_info(loc) {
            if e.kind != ExpansionKind::MacroArg {
                break;
            }
            if steps == MAX_STEPS {
                return (ModelReason::Crossing, model_tiers::X);
            }
            loc = sm.immediate_spelling_loc(loc);
            steps += 1;
        }
        if !loc.is_valid() {
            return (ModelReason::Crossing, model_tiers::X);
        }
        let at = if loc.is_macro() { sm.spelling_loc(loc) } else { loc };
        if sm.is_written_in_scratch_space(at) {
            return (ModelReason::Pasted, model_tiers::T3);
        }
        let offset = sm.offset_of(at);
        let in_file = offset.is_some_and(|(f, _)| self.path(f).is_some());
        if !loc.is_macro() {
            if !in_file {
                return (ModelReason::NotAFile, model_tiers::X);
            }
            if let Some((f, _)) = offset
                && !sm.load_report(f).is_clean()
            {
                return (ModelReason::FileRecoded, model_tiers::X);
            }
            if let Some(sp) = span
                && matches!(ranges::file_range_or_why(sm, sp), Err(NoRange::Directive))
            {
                return (ModelReason::Directive, model_tiers::X);
            }
            return (ModelReason::Crossing, model_tiers::X);
        }
        if !in_file {
            return (ModelReason::NotAFile, model_tiers::X);
        }
        (ModelReason::MacroBody, model_tiers::T2)
    }

    /// §7.8: resolves `v` (a declaration, reference or expression) for `keep`
    /// or `refuse`.
    fn stance_place_of(&self, v: Value) -> StancePlace {
        let (own, first, span) = match v {
            Value::Declaration(Declaration(n)) => {
                let Some(d) = self.decl(n) else {
                    return StancePlace::Fallback {
                        reason: ModelReason::Crossing,
                        refuse_tier: model_tiers::X,
                        keep_invocation: Err(ModelReason::Crossing),
                        refuse_invocation: None,
                    };
                };
                let loc = self.ast.decls.get(d).loc();
                let sp = self.ast.decl_extent(d).map(|x| x.name).filter(|nm| nm.lo == loc);
                (self.declaration_name_range(d), loc, sp)
            }
            Value::Reference(r) => {
                let (loc, sp) = self.reference_stance_loc(r);
                (self.reference_extent(r), loc, sp)
            }
            Value::Expression(Expression(n)) => {
                let (loc, sp) = self.expression_stance_loc(n);
                (self.expression_extent(n), loc, sp)
            }
            Value::Entity(_) => {
                return StancePlace::Fallback {
                    reason: ModelReason::Crossing,
                    refuse_tier: model_tiers::X,
                    keep_invocation: Err(ModelReason::Crossing),
                    refuse_invocation: None,
                };
            }
        };

        if let Some(range) = own {
            let t = self.tiers(range).unwrap_or([true, false]);
            let tiers =
                (if t[0] { model_tiers::T0 } else { 0 }) | (if t[1] { model_tiers::T1 } else { 0 });
            let macro_site = if tiers == model_tiers::T0 {
                None
            } else {
                self.invocation_name_token(first)
                    .and_then(|(nr, ms)| (nr.file == range.file).then_some(ms))
            };
            return StancePlace::Own { range, tiers, macro_site };
        }

        let (reason, refuse_tier) = self.classify_null_extent(first, span);
        if !first.is_macro() {
            return StancePlace::Fallback {
                reason,
                refuse_tier,
                keep_invocation: Err(reason),
                refuse_invocation: None,
            };
        }
        let inv_name = self.invocation_name_token(first);
        let refuse_invocation = inv_name.as_ref().map(|(r, ms)| (*r, Some(ms.clone())));
        let inv_span = self.sm.expansion_span(first);
        let keep_invocation = match ranges::file_range_or_why(self.sm, inv_span) {
            Err(NoRange::Directive) => Err(ModelReason::Directive),
            Err(_) => Err(ModelReason::Crossing),
            Ok(wfr) => {
                if self.path(wfr.file).is_none() {
                    Err(ModelReason::NotAFile)
                } else if !self.sm.load_report(wfr.file).is_clean() {
                    Err(ModelReason::FileRecoded)
                } else {
                    let f = Self::file_number(wfr.file);
                    if self.file(f).is_none() {
                        Err(ModelReason::NotAFile)
                    } else {
                        let whole = Range { file: f, lo: wfr.lo, hi: wfr.hi };
                        let macro_site = inv_name
                            .as_ref()
                            .and_then(|(nr, ms)| (nr.file == whole.file).then(|| ms.clone()));
                        Ok((whole, macro_site))
                    }
                }
            }
        };
        StancePlace::Fallback { reason, refuse_tier, keep_invocation, refuse_invocation }
    }
}

impl Subject for KilnSubject<'_> {
    fn is_live(&self, v: Value) -> bool {
        match v {
            Value::Entity(Entity(n)) => self.decl(n).is_some_and(|d| self.is_entity(d)),
            Value::Declaration(Declaration(n)) => {
                self.decl(n).is_some_and(|d| self.is_declaration(d))
            }
            Value::Reference(r) => self.reference_is_live(r),
            Value::Expression(Expression(n)) => self.expression_live(n),
        }
    }

    fn file_len(&self, f: File) -> Option<u32> {
        self.file(f).map(|(_, b)| b.len() as u32)
    }

    fn kind_bits(&self, v: Value) -> u64 {
        v.sort_bit()
            | match v {
                Value::Entity(Entity(n)) => self.decl(n).map_or(0, |d| self.entity_kinds(d)),
                Value::Declaration(Declaration(n)) => {
                    if self.decl(n).is_some_and(|d| self.is_definition(d)) {
                        wire::KIND_DEFINITION
                    } else {
                        0
                    }
                }
                Value::Expression(Expression(n)) if self.is_call(n) => wire::KIND_CALL,
                Value::Reference(_) | Value::Expression(_) => 0,
            }
    }

    fn lookup(&self, _global: bool, components: &[&[u8]]) -> Vec<Entity> {
        self.lookup_entities(components).into_iter().map(|d| Entity(d.index())).collect()
    }

    fn lookup_in(&self, scope: Entity, identifier: &[u8]) -> Option<Vec<Entity>> {
        let d = self.decl(scope.0)?;
        let found = self.lookup_in_scope(d, identifier)?;
        Some(found.into_iter().map(|d| Entity(d.index())).collect())
    }

    fn identifier(&self, v: Value) -> Option<Vec<u8>> {
        match v {
            Value::Entity(Entity(n)) | Value::Declaration(Declaration(n)) => {
                Some(self.decl(n).map(|d| self.identifier_of(d)).unwrap_or_default())
            }
            Value::Reference(r) => Some(self.reference_identifier(r)),
            Value::Expression(_) => None,
        }
    }

    fn display(&self, v: Value) -> String {
        match v {
            Value::Entity(Entity(n)) => match self.decl(n) {
                Some(d) => slip_digest::display_name(self.ast, d),
                None => format!("entity {n}"),
            },
            Value::Declaration(Declaration(n)) => match self.decl(n) {
                Some(d) => format!(
                    "a declaration of {} at {}",
                    slip_digest::display_name(self.ast, self.entity(d)),
                    self.describe_loc(self.ast.decls.get(d).loc())
                ),
                None => format!("declaration {n}"),
            },
            Value::Reference(r) => self.reference_display(r),
            Value::Expression(Expression(n)) => self.expression_display(n),
        }
    }

    fn parent(&self, e: Entity) -> Option<Entity> {
        self.decl(e.0).and_then(|d| self.parent_decl(d)).map(|p| Entity(p.index()))
    }

    fn parameters(&self, v: Value) -> Option<Vec<Entity>> {
        let f = match v {
            // §6.4 rule 2: an entity's are those of its first declaration
            // in unit order (one Kiln made, for an entity with none written).
            Value::Entity(Entity(n)) => {
                let e = self.decl(n)?;
                self.function_of(self.first_written(e).unwrap_or(e))?
            }
            Value::Declaration(Declaration(n)) => self.function_of(self.decl(n)?)?,
            Value::Reference(_) | Value::Expression(_) => return None,
        };
        Some(self.parameters_of(f).into_iter().map(|p| Entity(p.index())).collect())
    }

    fn declarations(&self, e: Entity) -> Result<Vec<Declaration>, Errc> {
        let Some(d) = self.decl(e.0) else { return Ok(Vec::new()) };
        if self.entity_kinds(d) & wire::KIND_PARAMETER != 0 {
            return Err(Errc::Unsupported);
        }
        Ok(self.written_declarations(d).into_iter().map(|x| Declaration(x.index())).collect())
    }

    fn entity_of(&self, d: Declaration) -> Entity {
        self.decl(d.0).map_or(Entity(self.ast.tu.index()), |x| Entity(self.entity(x).index()))
    }

    fn origin(&self, e: Entity) -> Entity {
        self.decl(e.0).map_or(e, |d| Entity(self.origin_decl(d).index()))
    }

    fn references_to(&self, e: Entity) -> Vec<Reference> {
        self.references_to_entity(e)
    }

    fn referent(&self, r: Reference) -> Entity {
        self.referent_of(r)
    }

    fn name_range(&self, v: Value) -> Result<Option<Range>, Errc> {
        Ok(match v {
            Value::Reference(r) => self.reference_name_range(r),
            Value::Declaration(Declaration(n)) => {
                self.decl(n).and_then(|d| self.declaration_name_range(d))
            }
            Value::Entity(_) | Value::Expression(_) => None,
        })
    }

    fn extent(&self, v: Value) -> Result<Option<Range>, Errc> {
        Ok(match v {
            Value::Reference(r) => self.reference_extent(r),
            Value::Expression(Expression(n)) => self.expression_extent(n),
            Value::Entity(_) | Value::Declaration(_) => None,
        })
    }

    fn text(&self, r: Range) -> &[u8] {
        match self.file(r.file) {
            Some((_, b)) => b.get(r.lo as usize..r.hi as usize).unwrap_or_default(),
            None => &[],
        }
    }

    fn owned(&self, f: File) -> bool {
        self.file(f).is_some_and(|(p, _)| (self.owned)(p))
    }

    fn calls_to(&self, e: Entity) -> Result<Vec<Expression>, Errc> {
        let k = self.decl(e.0).map_or(0, |d| self.entity_kinds(d));
        let template_of_function = self.decl(e.0).is_some_and(|d| {
            self.kind(d) == slip_kiln::kiln::ast::decl::DeclKind::FunctionTemplate
        });
        if k & wire::KIND_FUNCTION == 0 && !template_of_function {
            return Err(Errc::WrongKind);
        }
        Ok(self.decl(e.0).map_or_else(Vec::new, |d| self.calls_of(self.origin_decl(d))))
    }

    fn callee(&self, x: Expression) -> Option<Entity> {
        self.callee_of(x).map(|d| Entity(d.index()))
    }

    fn callee_reference(&self, x: Expression) -> Option<Reference> {
        self.callee_reference_of(x)
    }

    fn arguments(&self, x: Expression) -> Option<Vec<Expression>> {
        self.arguments_of(x)
    }

    fn unresolved_named(&self, identifier: &[u8]) -> Option<u64> {
        Some(self.unresolved_spelled(identifier))
    }

    fn one_shot_key_servers(&self) -> u64 {
        KilnSubject::one_shot_key_servers(self)
    }

    fn tiers(&self, r: Range) -> Option<[bool; 2]> {
        // A range is given as a name or reference's, as an expression's, or
        // both: the tiers at which the unit reaches it, from either.
        match (self.name_tiers(r), self.expression_tiers(r)) {
            (Some(a), Some(b)) => Some([a[0] || b[0], a[1] || b[1]]),
            (a, b) => a.or(b),
        }
    }

    fn qualified(&self, e: Entity) -> Option<Vec<Vec<u8>>> {
        self.decl(e.0).and_then(|d| self.qualified_decl(d))
    }

    fn unqualified(&self, e: Entity) -> Option<Unqualified> {
        self.decl(e.0).and_then(|d| self.unqualified_decl(d))
    }

    fn references_at(&self, r: Range) -> Vec<Reference> {
        self.references_with_extent(r)
    }

    fn references_named_at(&self, r: Range) -> Vec<Reference> {
        self.references_with_name(r)
    }

    fn declarations_named_at(&self, r: Range) -> Vec<Declaration> {
        self.declarations_with_name(r)
            .into_iter()
            .filter(|&n| self.decl(n).is_some_and(|d| self.is_declaration(d)))
            .map(Declaration)
            .collect()
    }

    fn found_directly(&self, r: Reference) -> bool {
        self.reference_found_directly(r)
    }

    fn entity_key(&self, e: Entity) -> Option<slip_model::Digest> {
        let d = self.decl(e.0).filter(|&d| self.is_entity(d))?;
        self.entity_key_of(d)
    }

    fn unit_keys(&self, v: Value) -> Result<Vec<slip_model::Digest>, Errc> {
        let keys = match v {
            Value::Reference(r) if self.reference_is_live(r) => self.reference_unit_keys(r),
            Value::Expression(x) if self.expression_live(x.0) => self.expression_unit_keys(x),
            _ => Err(Why::NotHeld),
        };
        keys.map_err(|_| Errc::Unsupported)
    }

    fn rename_rule(&self, e: Entity, new_identifier: &[u8]) -> Result<Rule, Errc> {
        match self.decl(e.0).filter(|&d| self.is_entity(d)) {
            Some(d) => self.rename_rule_of(d, new_identifier),
            None => Err(Errc::Unsupported),
        }
    }

    fn place(&self, v: Value) -> PlaceOf {
        match v {
            // §7.4 rule 3: an entity's is its first written declaration's.
            Value::Entity(Entity(n)) => match self.decl(n).and_then(|d| self.first_written(d)) {
                Some(d) => self.declaration_place(d),
                None => PlaceOf::Nowhere,
            },
            Value::Declaration(Declaration(n)) => match self.decl(n) {
                Some(d) => self.declaration_place(d),
                None => PlaceOf::Unnamed,
            },
            Value::Reference(r) => self.reference_place(r),
            Value::Expression(Expression(n)) => self.expression_place(n),
        }
    }

    fn main_file(&self) -> Option<File> {
        self.main_file
    }

    fn stance_place(&self, v: Value) -> StancePlace {
        self.stance_place_of(v)
    }

    fn file_ref(&self, f: File) -> FileRef {
        match self.file(f) {
            Some((path, bytes)) => FileRef {
                path: path.clone(),
                size: bytes.len() as u64,
                content: slip_model::hash::content_digest(bytes),
            },
            None => FileRef {
                path: Vec::new(),
                size: 0,
                content: slip_model::hash::content_digest(&[]),
            },
        }
    }
}
