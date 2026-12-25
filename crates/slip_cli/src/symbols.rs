//! The front end's symbols beside a shard (section 57 of `spec/model.md`
//! §8, WP-713): the source's from a map job without a request, the image's
//! from a verify job. Both are by the keys of the source.

use slip_model::migrate::FactBlob;
use slip_model::migrate::symbols::{FACT_KIND_SYMBOLS, SymbolRow};
use slip_model::{Digest, Shard};
use slip_store::Store;

/// Publishes the rows of the unit whose main file is `main`.
pub(crate) fn publish(store: &Store, main: &[u8], rows: &[SymbolRow]) -> Result<Digest, String> {
    let blob = FactBlob::new(main.to_vec(), vec![SymbolRow::row(rows)]);
    store.publish_blob(&blob.to_bytes()).map_err(|e| format!("publish symbols: {e}"))
}

/// The rows of `shard`, `None` when its job recorded none.
pub(crate) fn read(store: &Store, shard: &Shard) -> Result<Option<Vec<SymbolRow>>, String> {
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
