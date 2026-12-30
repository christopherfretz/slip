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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParseOptions;
    use crate::case_scratch::Scratch;
    use crate::tree::Tree;

    /// The positions in the question of what is spelled, and of what is there for a tag.
    type Said = Result<(Vec<usize>, Vec<usize>), NotAnswered>;

    /// Asks for the movers `asked` in the names of `rows`, each by its plain name.
    fn ask(tag: &str, source: &str, written: bool, asked: &[&str], rows: &[&str]) -> Vec<Said> {
        let scratch = Scratch::in_test_root_or_temp(&format!("wp1004-deps-{tag}")).unwrap();
        let tree = Tree::new(&scratch, "roots", &[("a.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("a.cpp", "c++20", &[]);
        let options = ParseOptions { written, ..ParseOptions::default() };
        let (_, ran) = tree
            .parse(&observer, &options, |unit| {
                assert_eq!(unit.errors(), 0, "{tag}");
                let ast = unit.ast();
                let find = |name: &&str| {
                    let named = |d: &DeclId| {
                        let ident = ast.decls.get(*d).name().as_ident();
                        ident.is_some_and(|n| n.as_str(ast.symbols()) == *name)
                    };
                    let d = ast.decls.ids().find(named).unwrap_or_else(|| panic!("no {name}"));
                    ast.first(ast.described_template(d).unwrap_or(d))
                };
                let list: Vec<DeclId> = asked.iter().map(find).collect();
                let question = Asked::new(ast, unit.sm(), &list);
                let record = unit.name_dependencies().unwrap();
                let at = |found: Vec<DeclId>| {
                    found.iter().map(|d| list.iter().position(|l| l == d).unwrap()).collect()
                };
                rows.iter()
                    .map(|row| record.named(find(row), &question))
                    .map(|said| said.map(|n| (at(n.spelled), at(n.tag_only))))
                    .collect()
            })
            .unwrap();
        ran.unwrap()
    }
    const SOURCE: &str = "namespace n {
        struct Arg {}; struct Other {};
        struct [[gnu::abi_tag(\"t\")]] Tagged {};
        template <class T> struct Box {};
        void take(Box<Arg> *);
        void plain(int);
        Tagged result(Arg);
        extern Tagged variable;
        extern \"C\" void c_name(Arg);
        inline auto deduced(Arg) { return 0; }
    }";

    /// `spec/landed/migrate/WP-1004.md` §1: declarations without a definition have a
    /// row; a tag is told apart; a C name holds nothing.
    #[test]
    fn the_record_names_what_is_in_a_name() {
        let rows = ["take", "plain", "result", "variable", "c_name", "deduced"];
        let said = ask("names", SOURCE, true, &["Tagged", "Box", "Arg", "Other"], &rows);
        assert_eq!(
            said,
            [
                Ok((vec![1, 2], vec![])),
                Ok((vec![], vec![])),
                Ok((vec![2], vec![0])),
                Ok((vec![], vec![0])),
                Ok((vec![], vec![])),
                Ok((vec![2], vec![])),
            ]
        );
    }

    /// §1: what the record does not have is not answered, and never "none".
    #[test]
    fn what_the_record_does_not_have_is_not_answered() {
        let said = ask("open", SOURCE, false, &["Arg"], &["take", "c_name", "Other"]);
        assert_eq!(
            said,
            [Err(NotAnswered::Attribution), Ok((vec![], vec![])), Err(NotAnswered::NoRow)]
        );
    }
}
