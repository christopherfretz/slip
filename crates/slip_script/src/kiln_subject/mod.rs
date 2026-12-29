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
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::FileRef;
use slip_model::keys::Rule;

use crate::subject::{
    Declaration, Entity, Expression, File, PlaceOf, Range, Reference, Subject, Unqualified, Value,
};
use crate::syntax::{Part, Syntax};
use crate::wire::{self, Errc};

mod calls;
mod entities;
mod keys;
mod lookup;
mod references;
mod tree;

pub use calls::{CallSite, ExtentCensus, NoExtent};
pub use keys::{Keyed, Why};
pub use references::name_token;
pub use tree::TreeCensus;

/// Unit order (§1): `slip_kiln::ranges`' comparator (WP-084), which
/// replaced WP-083's own, except that an invalid location (a declaration
/// Kiln made, with no place) sorts after every valid one, as WP-083's did
/// (its mutant M17); `ranges` puts it first.
pub fn unit_order(sm: &SourceManager, a: Loc, b: Loc) -> std::cmp::Ordering {
    match (a.is_valid(), b.is_valid()) {
        (true, true) => slip_kiln::ranges::unit_order(sm, a, b),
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
    /// Kiln WP-2327), built on first use (`calls.rs`). Wrapped in a `Mutex`
    /// because Kiln WP-3770 memoises spine walks in a `RefCell` (`Send`, not
    /// `Sync`).
    expr_extents: OnceLock<Mutex<slip_kiln::kiln::parse::ExprExtents<'u>>>,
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
    /// The written tree (`tree.rs`), built by the first question about a
    /// node.
    tree: OnceLock<tree::Tree>,
    /// Kiln's exact written statement extents; a `Mutex` for the reason
    /// `expr_extents` has one (`tree.rs`).
    stmt_extents: OnceLock<Mutex<slip_kiln::kiln::ast::stmt_extent::StmtExtents<'u>>>,
    /// The tiers of each range the tree gives (`tree.rs`).
    node_tiers: OnceLock<HashMap<Range, [bool; 2]>>,
    /// Written-reference entry → the node that writes it (`tree.rs`).
    reference_nodes: OnceLock<HashMap<u32, u32>>,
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
        let mut s = KilnSubject {
            ast,
            sm,
            paths: sm.file_ids().map(path).collect(),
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
            tree: OnceLock::new(),
            stmt_extents: OnceLock::new(),
            node_tiers: OnceLock::new(),
            reference_nodes: OnceLock::new(),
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
}

impl Subject for KilnSubject<'_> {
    fn is_live(&self, v: Value) -> bool {
        match v {
            Value::Entity(Entity(n)) => self.decl(n).is_some_and(|d| self.is_entity(d)),
            Value::Declaration(Declaration(n)) => {
                self.decl(n).is_some_and(|d| self.is_declaration(d)) || self.is_node(v)
            }
            Value::Reference(r) => self.reference_is_live(r),
            Value::Expression(Expression(n)) => self.expression_live(n) || self.is_node(v),
            Value::Statement(_) | Value::Clause(_) => self.is_node(v),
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
                Value::Reference(_)
                | Value::Expression(_)
                | Value::Statement(_)
                | Value::Clause(_) => 0,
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
            Value::Expression(_) | Value::Statement(_) | Value::Clause(_) => None,
        }
    }

    fn display(&self, v: Value) -> String {
        match v {
            Value::Entity(Entity(n)) => match self.decl(n) {
                Some(d) => slip_digest::display_name(self.ast, d),
                None => format!("entity {n}"),
            },
            Value::Declaration(Declaration(n)) => match self.decl(n) {
                Some(d) => {
                    let at = self.describe_loc(self.ast.decls.get(d).loc());
                    match self.declared_entity(d) {
                        Some(e) => format!(
                            "a declaration of {} at {at}",
                            slip_digest::display_name(self.ast, e)
                        ),
                        None => format!("a declaration at {at}"),
                    }
                }
                None => format!("declaration {n}"),
            },
            Value::Reference(r) => self.reference_display(r),
            Value::Expression(Expression(n)) => self.expression_display(n),
            Value::Statement(_) | Value::Clause(_) => self.node_display(v),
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
            _ => return None,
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

    fn entity_of(&self, d: Declaration) -> Option<Entity> {
        self.decl(d.0).and_then(|x| self.declared_entity(x)).map(|e| Entity(e.index()))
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
                // What a template declares is named by the template's name.
                self.decl(n).and_then(|d| self.declaration_name_range(self.as_written(d)))
            }
            _ => None,
        })
    }

    fn extent(&self, v: Value) -> Result<Option<Range>, Errc> {
        Ok(match v {
            Value::Reference(r) => self.reference_extent(r),
            Value::Expression(Expression(n)) => self.expression_extent(n),
            Value::Declaration(_) | Value::Statement(_) | Value::Clause(_) => self.node_extent(v),
            Value::Entity(_) => None,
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

    fn syntax(&self, v: Value) -> Syntax {
        self.node_syntax(v)
    }

    fn part(&self, v: Value) -> Part {
        self.node_part(v)
    }

    fn parent_node(&self, v: Value) -> Option<Value> {
        self.node_parent(v)
    }

    fn children(&self, v: Value, part: Option<Part>) -> Vec<Value> {
        self.node_children(v, part)
    }

    fn child(&self, v: Value, part: Part) -> Option<Value> {
        self.node_child(v, part)
    }

    fn nodes(&self, syntax: Syntax, within: Option<Value>) -> Vec<Value> {
        self.nodes_of(syntax, within)
    }

    fn trees_built(&self) -> u64 {
        self.trees()
    }

    fn unresolved_named(&self, identifier: &[u8]) -> Option<u64> {
        Some(self.unresolved_spelled(identifier))
    }

    fn one_shot_key_servers(&self) -> u64 {
        KilnSubject::one_shot_key_servers(self)
    }

    fn tiers(&self, r: Range) -> Option<[bool; 2]> {
        // A range is given as a name or reference's, as an expression's, as
        // a node's, or as several: the tiers at which the unit reaches it,
        // from any.
        [self.name_tiers(r), self.expression_tiers(r), self.node_tiers(r)]
            .into_iter()
            .flatten()
            .reduce(|a, b| [a[0] || b[0], a[1] || b[1]])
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
            .filter(|&n| {
                // Of a template, the template; a parameter once the tree
                // gave it.
                self.decl(n)
                    .is_some_and(|d| self.as_written(d) == d && self.declared_entity(d).is_some())
                    && self.is_live(Value::Declaration(Declaration(n)))
            })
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
                Some(d) => self.declaration_place(self.as_written(d)),
                None => PlaceOf::Unnamed,
            },
            Value::Reference(r) => self.reference_place(r),
            Value::Expression(Expression(n)) => self.expression_place(n),
            Value::Statement(_) | Value::Clause(_) => self.node_place(v),
        }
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
