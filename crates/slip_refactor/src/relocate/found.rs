//! What the source's parse found at each place where it reads a name
//! (`spec/landed/migrate/WP-938.md`). The planner asks nothing of it. An error of
//! an image at a place without an edit is about a name that the source found, and
//! the judged search holds that.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::WrittenRefId;
use slip_kiln::whole_sets::WholeSets as _;
use slip_kiln::written::{NamePlace, name_place};
use slip_model::Digest;
use slip_model::migrate::MigrateRule;
use slip_model::wire::{Decoder, Encoder, Error, ErrorKind};

use super::holder::{HolderCache, text_unit};
use super::{FileCache, NsCache, unit_key};

/// A file and an offset in it.
pub type Point = (Vec<u8>, u64);

/// Where a name is, in the source. A name that a macro's body has, or that a paste
/// makes, is there once for each invocation.
#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Place {
    /// Its first byte, unless no file has it, as when a macro pastes it.
    pub written: Option<Point>,
    /// The start of the outermost invocation that it comes from.
    pub invocation: Option<Point>,
}

/// The unit that declares what was found, by the place of the name.
pub type Found = BTreeSet<(Place, Digest)>;

/// What a name was found to name. For a dependent one that is the callee in each
/// specialization, and all that the lookup at the template's definition found.
fn declarations(ast: &Ast) -> impl Iterator<Item = (WrittenRefId, Vec<DeclId>)> + '_ {
    let refs = &ast.written_refs;
    let mut made = HashMap::<WrittenRefId, BTreeSet<DeclId>>::new();
    for (_, row) in refs.specs() {
        if let Some(d) = row.found.or(row.entity) {
            made.entry(row.entry).or_default().insert(d);
        }
    }
    refs.iter().map(move |(id, row)| {
        let mut found: Vec<_> = row.found.or(row.entity).into_iter().collect();
        found.extend(made.remove(&id).into_iter().flatten());
        if let Some(Ok(set)) = refs.whole_definition_set(id) {
            found.extend(set.decls.iter().map(|d| d.found));
        }
        (id, found)
    })
}

/// The keyed units under `--from` that each written name of `unit` was found to
/// name. What is found through a using-declaration is that declaration.
pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    files: &mut FileCache<'_>,
) -> Found {
    let (ast, sm) = (unit.ast(), unit.sm());
    let (mut spaces, mut holders) = (NsCache::new(rule), HolderCache::default());
    let mut units = HashMap::<DeclId, Option<Digest>>::new();
    let mut found = Found::new();
    for (id, declarations) in declarations(ast) {
        let named: BTreeSet<_> = declarations
            .into_iter()
            .filter_map(|d| {
                *units.entry(d).or_insert_with(|| {
                    let shadow = matches!(
                        ast.decls.get(d).kind(),
                        DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow
                    );
                    let d = if shadow { ast.shadow_using(d)? } else { d };
                    let holder = text_unit(ast, keys, &mut holders, d)?;
                    if !spaces.under_from(ast, holder) {
                        return None;
                    }
                    unit_key(ast, sm, keys, files, holder)
                })
            })
            .collect();
        if named.is_empty() {
            continue;
        }
        let NamePlace { written, invocation } = name_place(sm, ast.written_refs.get(id).range.lo);
        let point = |at| {
            let (file, offset) = at?;
            Some((unit.real_path(file)?.to_vec(), u64::from(offset)))
        };
        let place = Place { written: point(written), invocation: point(invocation) };
        if place != Place::default() {
            found.extend(named.into_iter().map(|key| (place.clone(), key)));
        }
    }
    found
}

/// The rows of one reader, for the run that asked for its plan.
#[must_use]
pub fn encode(found: &Found) -> Vec<u8> {
    let points = || {
        found.iter().flat_map(|(at, _)| [&at.written, &at.invocation]).filter_map(Option::as_ref)
    };
    let paths: BTreeSet<_> = points().map(|(path, _)| path).collect();
    let paths: BTreeMap<_, _> = paths.into_iter().zip(1u64..).collect();
    let keys: BTreeSet<_> = found.iter().map(|(_, key)| key).collect();
    let keys: BTreeMap<_, _> = keys.into_iter().zip(0u64..).collect();
    let mut rows = Encoder::new();
    rows.count(paths.len());
    for path in paths.keys() {
        rows.bytes(path);
    }
    rows.count(keys.len());
    for key in keys.keys() {
        rows.digest(key);
    }
    rows.count(found.len());
    for (at, key) in found {
        for point in [&at.written, &at.invocation] {
            // Zero is no point.
            match point {
                Some((path, offset)) => rows.uv(paths[path]).uv(*offset),
                None => rows.uv(0),
            };
        }
        rows.uv(keys[key]);
    }
    rows.into_bytes()
}

const UNLISTED: Error =
    Error { kind: ErrorKind::Malformed, offset: 0, what: "a found name's path or unit" };

/// The rows that [`encode`] wrote.
///
/// # Errors
///
/// If `raw` is not what [`encode`] writes.
pub fn decode(raw: &[u8]) -> Result<Found, Error> {
    let mut rows = Decoder::new(raw);
    let mut paths = Vec::new();
    for _ in 0..rows.count()? {
        paths.push(rows.bytes()?.to_vec());
    }
    let mut keys = Vec::new();
    for _ in 0..rows.count()? {
        keys.push(rows.digest()?);
    }
    let mut found = Found::new();
    for _ in 0..rows.count()? {
        let mut point = || -> Result<Option<Point>, Error> {
            let index = rows.uv()?;
            let Some(index) = index.checked_sub(1) else { return Ok(None) };
            let path = usize::try_from(index).ok().and_then(|i| paths.get(i));
            Ok(Some((path.ok_or(UNLISTED)?.clone(), rows.uv()?)))
        };
        let place = Place { written: point()?, invocation: point()? };
        let key = usize::try_from(rows.uv()?).ok().and_then(|i| keys.get(i));
        found.insert((place, *key.ok_or(UNLISTED)?));
    }
    rows.finish()?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Found {
        let at = |path: &str, offset| Some((path.as_bytes().to_vec(), offset));
        let (one, two) = (Digest([1; 32]), Digest([2; 32]));
        let place = |written, invocation| Place { written, invocation };
        Found::from([
            (place(at("/s/h.h", 0), None), one),
            (place(at("/s/h.h", 0), None), two),
            (place(at("/s/h.h", 700), at("/s/a.cpp", 9)), one),
            (place(None, at("/s/a.cpp", 9)), two),
        ])
    }

    /// `spec/landed/migrate/WP-938.md`, "What the source found": the run reads what
    /// the planner wrote.
    #[test]
    fn wp938_the_rows_are_read_as_they_were_written() {
        for found in [Found::new(), rows()] {
            assert_eq!(decode(&encode(&found)).unwrap(), found);
        }
    }

    /// The same: a file that was cut, or that names a path or a unit that it does
    /// not have, is an error and not a panic.
    #[test]
    fn wp938_a_damaged_file_is_an_error() {
        let raw = encode(&rows());
        for end in 0..raw.len() {
            assert!(decode(&raw[..end]).is_err(), "{end}");
        }
        assert!(decode(&[&raw[..], &[0]].concat()).is_err());
        // No path and no unit, and one row: of the first path, or of the first unit.
        for row in [&[0, 0, 1, 1, 0, 0, 0][..], &[0, 0, 1, 0, 0, 0]] {
            assert_eq!(decode(row).unwrap_err().what, UNLISTED.what, "{row:?}");
        }
    }
}
