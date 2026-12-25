//! The front end's symbols beside a shard (section 57 of `spec/model.md`
//! §8, WP-713): the source's from a map job without a request, the image's
//! from a verify job.

use std::collections::BTreeSet;

use slip_digest::symbols::Symbol;
use slip_exec::store::Store;
use slip_model::migrate::FactBlob;
use slip_model::migrate::symbols::{FACT_KIND_SYMBOLS, SymbolRow};
use slip_model::{Digest, Shard};

/// Publishes the rows of the unit whose main file is `main`: those that it
/// needs in any case, and those of the entities `more`. All of them would be
/// about a hundred times as much. Whoever misses one knows nothing of the
/// entity's name, and refuses what rests on it.
pub(crate) fn publish(
    store: &Store,
    main: &[u8],
    symbols: &[Symbol],
    more: &BTreeSet<Digest>,
) -> Result<Digest, String> {
    // With such an entity stands whatever else has a name of it: a name of
    // two entities says of neither what it is.
    let of_more = symbols.iter().filter(|s| more.contains(&s.row.key));
    let names: BTreeSet<&[u8]> = of_more.map(|s| s.row.symbol.as_slice()).collect();
    let rows: Vec<SymbolRow> = symbols
        .iter()
        .filter(|s| s.always || names.contains(s.row.symbol.as_slice()))
        .map(|s| s.row.clone())
        .collect();
    let blob = FactBlob::new(main.to_vec(), vec![SymbolRow::row(&rows)]);
    store.publish_blob(&blob.to_bytes()).map_err(|e| format!("publish symbols: {e}"))
}

/// The rows of one unit's source and image, by the keys of the source: of
/// what a rule touches, of what has an assembler name, and of the entities in
/// which verify accepted another text. Which these are is known only after
/// the walk of the image, so the verify job alone writes them; one that no
/// rule touches has the same name in the source, and [`sides`] adds it there.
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
    let texts: BTreeSet<Digest> = image.relaxed.iter().flatten().filter_map(|a| a.entity).collect();
    let (Some(mut source), Some(image)) = (read(store, source)?, read(store, image)?) else {
        return Ok(None);
    };
    complete(&mut source, &image, &texts);
    Ok(Some(Sides { source, image }))
}

/// Adds to `source` the names in `image` of the entities `texts` that no rule
/// touches, with whatever else has such a name.
fn complete(source: &mut Vec<SymbolRow>, image: &[SymbolRow], texts: &BTreeSet<Digest>) {
    let known: BTreeSet<Digest> = source.iter().map(|row| row.key).collect();
    let new = |row: &&SymbolRow| !known.contains(&row.key);
    let of_texts = image.iter().filter(new).filter(|row| texts.contains(&row.key));
    let names: BTreeSet<&[u8]> = of_texts.map(|row| row.symbol.as_slice()).collect();
    let added = image.iter().filter(new).filter(|row| names.contains(row.symbol.as_slice()));
    source.extend(added.cloned());
    source.sort_unstable();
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
