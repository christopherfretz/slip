//! The front end's symbols beside a shard (section 57 of `spec/model.md`
//! §8, WP-713): the source's from a map job without a request, the image's
//! from a verify job.

use std::collections::BTreeMap;
use std::path::Path;

use slip_cdb::check::FrontEndCheck;
use slip_digest::symbols::{Asked, GIVEN_OBJECTS, GIVEN_TEXTS, Symbol};
use slip_exec::store::Store;
use slip_kiln::name_text::Uses;
use slip_kiln::unit_symbols::{Compiler, Family, compiler_of};
use slip_kiln::{KilnCheck, Unit, clang_level};
use slip_model::keys::RuleTable;
use slip_model::migrate::FactBlob;
use slip_model::migrate::symbols::{
    FACT_KIND_NAME_TEXTS, FACT_KIND_OWNERS, FACT_KIND_SYMBOLS, NameTexts, Owners, SymbolRow,
};
use slip_model::wire::{self, Decoder, Encoder};
use slip_model::{Digest, Observer, Shard};

use super::emitted::{FUNCTION_NAME, Sides};

/// By observer the compiler that writes its texts: the family and the major
/// version, as the second judge found them before the run started its workers
/// (`spec/landed/migrate/WP-852.md`). An observer that is not here has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compilers(pub BTreeMap<Digest, (Family, u32)>);

impl Compilers {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Encoder::new();
        out.count(self.0.len());
        for (observer, (family, major)) in &self.0 {
            let family = match family {
                Family::Clang => 0,
                Family::Gnu => 1,
            };
            out.digest(observer).u8(family).uv(u64::from(*major));
        }
        out.into_bytes()
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let read = || -> Result<Self, wire::Error> {
            let (mut from, mut out) = (Decoder::new(bytes), BTreeMap::new());
            for _ in 0..from.count()? {
                let observer = from.digest()?;
                let malformed =
                    |offset, what| wire::Error::new(wire::ErrorKind::Malformed, offset, what);
                let at = from.offset();
                let family = match from.u8()? {
                    0 => Family::Clang,
                    1 => Family::Gnu,
                    _ => return Err(malformed(at, "family")),
                };
                let at = from.offset();
                let major = u32::try_from(from.uv()?);
                let major = major.map_err(|_| malformed(at, "major version"))?;
                if out.last_key_value().is_some_and(|(last, _)| *last >= observer) {
                    return Err(malformed(at, "the order of the observers"));
                }
                out.insert(observer, (family, major));
            }
            from.finish()?;
            Ok(Self(out))
        };
        read().map_err(|e| e.to_string())
    }

    pub fn read(file: &Path) -> Result<Self, String> {
        let at = |e: &dyn std::fmt::Display| format!("the compilers {}: {e}", file.display());
        Self::from_bytes(&std::fs::read(file).map_err(|e| at(&e))?).map_err(|e| at(&e))
    }

    /// What the walk of `observer`'s source or image is asked for: both have
    /// the same compiler.
    pub fn asked<'a>(&self, observer: &Observer, touch: &'a RuleTable) -> Asked<'a> {
        Asked { touch, compiler: self.compiler(observer), level: clang_level(&observer.command) }
    }

    /// `compiler_of` knows not every word that can change a name: it is asked
    /// about a command only that the command check accepts, which every
    /// command of a plan is.
    fn compiler(&self, observer: &Observer) -> Option<Compiler> {
        let (family, major) = *self.0.get(&observer.id)?;
        KilnCheck.check(&observer.command, &observer.main.path).ok()?;
        compiler_of(&observer.command, family, major)
    }
}

/// What `unit` does with the texts of `__PRETTY_FUNCTION__`, as far as its preprocessing
/// record and its tree say (`spec/landed/migrate/WP-933.md` §2).
pub(crate) fn name_texts(unit: &Unit<'_>) -> NameTexts {
    match unit.function_text_uses() {
        Uses::None => NameTexts::Unused,
        _ if unit.may_use_macro(FUNCTION_NAME) => NameTexts::Macro,
        Uses::Other => NameTexts::Value,
        Uses::Pointer => NameTexts::Pointer(unit.written_texts()),
    }
}

/// Publishes the rows of the unit whose main file is `main`: those that it
/// needs in any case ([`Symbol::always`]). All of them would be about a hundred
/// times as much. Whoever misses one knows nothing of the entity's name, and
/// refuses what rests on it. The owners go with them.
pub(crate) fn publish(
    store: &Store,
    main: &[u8],
    symbols: &[Symbol],
    owners: &Owners,
    texts: Option<&NameTexts>,
) -> Result<Digest, String> {
    let rows: Vec<SymbolRow> = symbols.iter().filter(|s| s.always).map(|s| s.row.clone()).collect();
    let mut facts = vec![SymbolRow::row(&rows), owners.row()];
    facts.extend(texts.map(NameTexts::row));
    let blob = FactBlob::new(main.to_vec(), facts);
    store.publish_blob(&blob.to_bytes()).map_err(|e| format!("publish symbols: {e}"))
}

/// The rows of `image`, a verify shard, and of `source`, the map shard with
/// the content id `source_id`. `None` when a side has no rows or the two
/// do not belong together: then nothing is known of the unit's symbols, and
/// no name of it may be paired.
///
/// Rows join by key only when verify compared these two shards, so `source`
/// is the shard that the verdict of `image` names. The survey's shard of
/// the same source is another one: it walks under the rule `from` to `to`,
/// for the facts of the fold, while verify maps the image from `to` back to
/// `from` and compares it with a walk of the source under no rule. In the
/// survey's rows a mover has its new key, and so has an entity that the
/// destination already holds.
pub(crate) fn sides(
    store: &Store,
    (source, source_id): (&Shard, Digest),
    image: &Shard,
) -> Result<Option<Sides>, String> {
    let compared = image.verdict.as_ref().is_some_and(|v| v.pre == source_id);
    if !compared || source.observer != image.observer {
        return Ok(None);
    }
    let given = |shard: &Shard| {
        shard.counters.iter().any(|c| [GIVEN_OBJECTS, GIVEN_TEXTS].contains(&&*c.name))
    };
    let given_objects = given(source) || given(image);
    let (Some((source, mut owners, before)), Some((image, more, after))) =
        (read(store, source)?, read(store, image)?)
    else {
        return Ok(None);
    };
    // Both walks give unit ids of the source.
    owners.members.extend(more.members);
    owners.symbols.extend(more.symbols);
    Ok(Some(Sides { source, image, owners, given_objects, name_texts: [before, after] }))
}

/// The rows of a shard. One without [`NameTexts`] says nothing of them.
type Read = (Vec<SymbolRow>, Owners, Option<NameTexts>);

fn read(store: &Store, shard: &Shard) -> Result<Option<Read>, String> {
    let Some(id) = &shard.symbols else {
        return Ok(None);
    };
    let bytes = store
        .read_blob(id)
        .map_err(|e| format!("symbols {id}: {e}"))?
        .ok_or_else(|| format!("symbols {id}: missing"))?;
    let blob = FactBlob::from_bytes(&bytes).map_err(|e| format!("symbols {id}: {e}"))?;
    let row = |kind| blob.row(kind).ok_or_else(|| format!("symbols {id}: no row {kind}"));
    let at = |e: wire::Error| format!("symbols {id}: {e}");
    let rows = SymbolRow::read(row(FACT_KIND_SYMBOLS)?).map_err(at)?;
    let owners = Owners::read(row(FACT_KIND_OWNERS)?).map_err(at)?;
    let texts = blob.row(FACT_KIND_NAME_TEXTS).map(NameTexts::read).transpose().map_err(at)?;
    Ok(Some((rows, owners, texts)))
}

#[cfg(test)]
mod tests;
