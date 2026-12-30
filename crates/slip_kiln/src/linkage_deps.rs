//! Which declarations the linkage name of a declaration is written with (WP-1004).
//!
//! The front end's mangler visits every declaration that enters a name: its scopes,
//! the types of its signature, its template and the arguments. Kiln's
//! `attributed_linkage_names` keeps those visits for each symbol of the unit in one
//! walk (Kiln `spec/abi.md`, "Symbol dependencies"). [`NameDependencies`] is that
//! record as Slip asks it: of a list of declarations, which are in the name of this
//! one. No declaration moves for the answer, and nothing is parsed or checked again.
//!
//! What the record leaves open is [`NotAnswered`], never an empty answer.

use std::collections::HashMap;
use std::sync::Arc;

use kiln_ast::{Ast, DeclId};
use kiln_driver::front_end::FrontEnd;
use kiln_driver::{
    AttributionUnknown, DependencyBound, LinkageEntity, LinkageKind, attributed_linkage_names,
    decl_identity_key,
};
use kiln_source::SourceManager;

type Key = Arc<[u8]>;

/// Why the record does not say what is in a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NotAnswered {
    /// The front end has no row for the declaration, or one without a name.
    NoRow,
    /// It has the row, but not every name of it.
    Symbols,
    /// It has the name, but not every declaration that the name is written with.
    Attribution,
}

/// The declarations of an [`Asked`] list that are in one linkage name, each list in
/// the order of the question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// Those the name spells.
    pub spelled: Vec<DeclId>,
    /// Those that only the search for ABI tags reached, in the type of a variable or
    /// the result of a function. They are in the name only where they have a tag, or
    /// come to have one in the namespace they move to.
    pub tag_only: Vec<DeclId>,
}

/// Declarations to look for in linkage names, under the front end's identity keys.
#[derive(Debug, Default)]
pub struct Asked {
    order: Vec<DeclId>,
    at: HashMap<Box<[u8]>, usize>,
}

impl Asked {
    /// A template is found under its own key and under that of what it declares. A
    /// declaration without a key is in no answered name: a name that visits one has
    /// no complete attribution.
    #[must_use]
    pub fn new(ast: &Ast, sm: &SourceManager, declarations: &[DeclId]) -> Self {
        let mut at = HashMap::new();
        for (i, &d) in declarations.iter().enumerate() {
            let pattern = ast.template_info(d).and_then(|t| t.pattern);
            for part in [Some(d), pattern].into_iter().flatten() {
                if let Some(key) = decl_identity_key(ast, sm, part, None) {
                    at.entry(key).or_insert(i);
                }
            }
        }
        Self { order: declarations.to_vec(), at }
    }

    fn among<'k>(&self, keys: impl Iterator<Item = &'k Key>) -> Vec<DeclId> {
        let mut found: Vec<usize> = keys.filter_map(|key| self.at.get(&**key).copied()).collect();
        found.sort_unstable();
        found.dedup();
        found.into_iter().map(|i| self.order[i]).collect()
    }
}

#[derive(Debug)]
enum Row {
    /// Each declaration in the names of the row, and whether only a search for tags
    /// reached it.
    Known(Vec<(Key, bool)>),
    /// The names can hold no other declaration than these.
    AtMost(Arc<[Key]>, NotAnswered),
    Open(NotAnswered),
}

/// The declarations in the linkage names of the functions and variables of one unit.
#[derive(Debug)]
pub struct NameDependencies {
    rows: HashMap<DeclId, Row>,
}

impl NameDependencies {
    pub(crate) fn of(fe: &FrontEnd<'_, '_>) -> Self {
        let linkage = attributed_linkage_names(fe, None);
        let mut bounds: HashMap<(usize, Option<usize>), &DependencyBound> = HashMap::new();
        for open in linkage.undetermined() {
            bounds.insert((open.entity, open.symbol), &open.original_keys);
        }
        let mut rows = HashMap::new();
        for (i, entity) in linkage.entities.iter().enumerate() {
            if matches!(
                entity.kind,
                LinkageKind::Function | LinkageKind::Variable | LinkageKind::StaticMember
            ) {
                rows.insert(
                    entity.decl,
                    row_of(entity, |symbol| bounds.get(&(i, symbol)).copied()),
                );
            }
        }
        Self { rows }
    }

    /// The declarations of `asked` in the linkage name of `first`, a first
    /// declaration. A constructor or destructor has several names, all of the same
    /// declarations.
    ///
    /// # Errors
    ///
    /// The record does not have all of the name, and what it has can hold one of
    /// `asked`.
    pub fn named(&self, first: DeclId, asked: &Asked) -> Result<Named, NotAnswered> {
        match self.rows.get(&first).ok_or(NotAnswered::NoRow)? {
            Row::Open(why) => Err(*why),
            Row::AtMost(keys, why) => {
                if asked.among(keys.iter()).is_empty() {
                    Ok(Named::default())
                } else {
                    Err(*why)
                }
            }
            Row::Known(keys) => {
                let of =
                    |tag: bool| keys.iter().filter(move |(_, t)| *t == tag).map(|(key, _)| key);
                let spelled = asked.among(of(false));
                let mut tag_only = asked.among(of(true));
                tag_only.retain(|d| !spelled.contains(d));
                Ok(Named { spelled, tag_only })
            }
        }
    }
}

fn row_of<'b>(
    entity: &LinkageEntity,
    bound: impl Fn(Option<usize>) -> Option<&'b DependencyBound>,
) -> Row {
    let open = |symbol, why| match bound(symbol) {
        Some(DependencyBound::Certified(keys)) => Row::AtMost(keys.clone(), why),
        _ => Row::Open(why),
    };
    let Ok(symbols) = &entity.symbols else { return open(None, NotAnswered::Symbols) };
    let mut known: Vec<(Key, bool)> = Vec::new();
    let mut names = 0;
    // A symbol with a member key is a thunk or an object inside the function.
    for (i, symbol) in symbols.iter().enumerate().filter(|(_, s)| s.member_key.is_none()) {
        names += 1;
        match &symbol.attribution {
            Ok(dependencies) => {
                for dependency in dependencies {
                    let tag = dependency.tag_conditional;
                    match known.iter_mut().find(|(key, _)| *key == dependency.key) {
                        Some(row) => row.1 &= tag,
                        None => known.push((dependency.key.clone(), tag)),
                    }
                }
            }
            Err(AttributionUnknown::SymbolSet(_)) => return open(Some(i), NotAnswered::Symbols),
            Err(_) => return open(Some(i), NotAnswered::Attribution),
        }
    }
    if names == 0 { Row::Open(NotAnswered::NoRow) } else { Row::Known(known) }
}
