//! The front end's symbols beside a shard (section 57 of `spec/model.md`
//! §8, WP-713): the source's from a map job without a request, the image's
//! from a verify job.

use slip_digest::symbols::Symbol;
use slip_exec::store::Store;
use slip_model::migrate::FactBlob;
use slip_model::migrate::symbols::{FACT_KIND_SYMBOLS, SymbolRow};
use slip_model::{Digest, Shard};

/// Publishes the rows of the unit whose main file is `main`: those that it
/// needs in any case ([`Symbol::always`]). All of them would be about a hundred
/// times as much. Whoever misses one knows nothing of the entity's name, and
/// refuses what rests on it.
pub(crate) fn publish(store: &Store, main: &[u8], symbols: &[Symbol]) -> Result<Digest, String> {
    let rows: Vec<SymbolRow> = symbols.iter().filter(|s| s.always).map(|s| s.row.clone()).collect();
    let blob = FactBlob::new(main.to_vec(), vec![SymbolRow::row(&rows)]);
    store.publish_blob(&blob.to_bytes()).map_err(|e| format!("publish symbols: {e}"))
}

/// The rows of one unit's source and image, by the keys of the source: of
/// what a rule touches and of what has an assembler name.
#[derive(Debug)]
pub(crate) struct Sides {
    pub source: Vec<SymbolRow>,
    pub image: Vec<SymbolRow>,
}

impl Sides {
    pub fn both(&self) -> (&[SymbolRow], &[SymbolRow]) {
        (&self.source, &self.image)
    }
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
    let (Some(source), Some(image)) = (read(store, source)?, read(store, image)?) else {
        return Ok(None);
    };
    Ok(Some(Sides { source, image }))
}

fn read(store: &Store, shard: &Shard) -> Result<Option<Vec<SymbolRow>>, String> {
    let Some(id) = &shard.symbols else {
        return Ok(None);
    };
    let bytes = store
        .read_blob(id)
        .map_err(|e| format!("symbols {id}: {e}"))?
        .ok_or_else(|| format!("symbols {id}: missing"))?;
    let blob = FactBlob::from_bytes(&bytes).map_err(|e| format!("symbols {id}: {e}"))?;
    let row = blob.row(FACT_KIND_SYMBOLS).ok_or_else(|| format!("symbols {id}: no row"))?;
    SymbolRow::read(row).map(Some).map_err(|e| format!("symbols {id}: {e}"))
}

#[cfg(test)]
mod tests;
