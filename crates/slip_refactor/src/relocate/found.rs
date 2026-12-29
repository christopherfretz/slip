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

/// Which record of the source's parse has the unit at a place.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Source {
    /// The name that is written there was found to name it.
    WrittenReference,
    /// The name depends on a template's parameters: a specialization calls it, or the
    /// lookup at the template's definition found it.
    DependentCall,
    /// The name is written in no file. A macro pasted it.
    PastedToken,
}

/// The units that declare what was found, by the place of the name and the unit.
pub type Found = BTreeMap<(Place, Digest), Source>;

/// THE MAP from a place in the sources to the units under `--from` that the parse of
/// one reader found there, each with the record that has it. `rows` are that reader's
/// ([`decode`]). It knows nothing of movers or of a judgment.
///
/// It is empty if no record has a name at `at`, or if what was found there is not under
/// `--from`. All tokens that one invocation pastes are at one place, so the units of all
/// of them are given.
#[must_use]
pub fn units_at(rows: &Found, at: &Place) -> BTreeMap<Digest, Source> {
    let least = Place { written: at.written.clone(), invocation: None };
    let from = rows.range((least, Digest([0; 32]))..);
    let here = from.take_while(|((place, _), _)| place.written == at.written);
    // The front end can leave out where an invocation is.
    let one = |a: &Option<Point>, b: &Option<Point>| a == b || a.is_none() || b.is_none();
    let mut units = BTreeMap::new();
    for ((_, key), &source) in here.filter(|((place, _), _)| one(&place.invocation, &at.invocation))
    {
        units
            .entry(*key)
            .and_modify(|first: &mut Source| *first = source.min(*first))
            .or_insert(source);
    }
    units
}

/// What a name was found to name. For a dependent one that is the callee in each
/// specialization, and all that the lookup at the template's definition found.
fn declarations(ast: &Ast) -> impl Iterator<Item = (WrittenRefId, Vec<(DeclId, Source)>)> + '_ {
    let refs = &ast.written_refs;
    let mut made = HashMap::<WrittenRefId, BTreeSet<DeclId>>::new();
    for (_, row) in refs.specs() {
        if let Some(d) = row.found.or(row.entity) {
            made.entry(row.entry).or_default().insert(d);
        }
    }
    refs.iter().map(move |(id, row)| {
        let own = row.found.or(row.entity).map(|d| (d, Source::WrittenReference));
        let mut found: Vec<_> = own.into_iter().collect();
        let dependent = |d| (d, Source::DependentCall);
        found.extend(made.remove(&id).into_iter().flatten().map(dependent));
        if let Some(Ok(set)) = refs.whole_definition_set(id) {
            found.extend(set.decls.iter().map(|d| dependent(d.found)));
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
        let mut named = BTreeMap::new();
        for (d, source) in declarations {
            let key = *units.entry(d).or_insert_with(|| {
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
            });
            // The name's own row comes first.
            if let Some(key) = key {
                named.entry(key).or_insert(source);
            }
        }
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
            for (key, source) in named {
                let source = if written.is_none() { Source::PastedToken } else { source };
                let first = found.entry((place.clone(), key)).or_insert(source);
                *first = source.min(*first);
            }
        }
    }
    found
}

/// The rows of one reader, for the run that asked for its plan.
#[must_use]
pub fn encode(found: &Found) -> Vec<u8> {
    let points = || {
        found.keys().flat_map(|(at, _)| [&at.written, &at.invocation]).filter_map(Option::as_ref)
    };
    let paths: BTreeSet<_> = points().map(|(path, _)| path).collect();
    let paths: BTreeMap<_, _> = paths.into_iter().zip(1u64..).collect();
    let keys: BTreeSet<_> = found.keys().map(|(_, key)| key).collect();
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
    for ((at, key), source) in found {
        for point in [&at.written, &at.invocation] {
            // Zero is no point.
            match point {
                Some((path, offset)) => rows.uv(paths[path]).uv(*offset),
                None => rows.uv(0),
            };
        }
        rows.uv(keys[key]).uv(match source {
            Source::WrittenReference => 0,
            Source::DependentCall => 1,
            Source::PastedToken => 2,
        });
    }
    rows.into_bytes()
}

const UNLISTED: Error =
    Error { kind: ErrorKind::Malformed, offset: 0, what: "a found name's path, unit or source" };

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
        let key = *key.ok_or(UNLISTED)?;
        let source = match rows.uv()? {
            0 => Source::WrittenReference,
            1 => Source::DependentCall,
            2 => Source::PastedToken,
            _ => return Err(UNLISTED),
        };
        found.insert((place, key), source);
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
            ((place(at("/s/h.h", 0), None), one), Source::WrittenReference),
            ((place(at("/s/h.h", 0), None), two), Source::DependentCall),
            ((place(at("/s/h.h", 700), at("/s/a.cpp", 9)), one), Source::DependentCall),
            ((place(at("/s/h.h", 700), at("/s/b.cpp", 5)), one), Source::WrittenReference),
            ((place(None, at("/s/a.cpp", 9)), one), Source::PastedToken),
            ((place(None, at("/s/a.cpp", 9)), two), Source::PastedToken),
        ])
    }

    /// `spec/landed/migrate/WP-938.md`, "What the source found": the map gives the
    /// units at a place, each with its record, and nothing where no record has a name.
    #[test]
    fn wp938_a_place_gives_the_units_and_the_records_that_have_them() {
        let at = |path: &str, offset| Some((path.as_bytes().to_vec(), offset));
        let (one, two) = (Digest([1; 32]), Digest([2; 32]));
        let (written, dependent, pasted) =
            (Source::WrittenReference, Source::DependentCall, Source::PastedToken);
        let (a, b) = (at("/s/a.cpp", 9), at("/s/b.cpp", 5));
        for (written_at, invocation, units) in [
            (at("/s/h.h", 0), None, &[(one, written), (two, dependent)][..]),
            // One text of a macro's body, in two invocations and in either of them.
            (at("/s/h.h", 700), a.clone(), &[(one, dependent)]),
            (at("/s/h.h", 700), b.clone(), &[(one, written)]),
            (at("/s/h.h", 700), None, &[(one, written)]),
            // All that the invocation pastes.
            (None, a, &[(one, pasted), (two, pasted)]),
            // No record: beside a name, in another file, in another invocation.
            (at("/s/h.h", 1), None, &[]),
            (at("/s/other.h", 0), None, &[]),
            (at("/s/h.h", 700), at("/s/a.cpp", 10), &[]),
            (None, b, &[]),
        ] {
            let place = Place { written: written_at, invocation };
            assert_eq!(units_at(&rows(), &place), units.iter().copied().collect(), "{place:?}");
        }
        assert!(units_at(&Found::new(), &Place::default()).is_empty());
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
        // Then one unit, and a row of it with a fourth source.
        let mut fourth = vec![0, 1];
        fourth.extend([7; 32]);
        fourth.extend([1, 0, 0, 0, 3]);
        for row in [&[0, 0, 1, 1, 0, 0, 0][..], &[0, 0, 1, 0, 0, 0], &fourth] {
            assert_eq!(decode(row).unwrap_err().what, UNLISTED.what, "{row:?}");
        }
    }
}
