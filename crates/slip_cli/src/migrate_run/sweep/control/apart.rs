//! WP-702. The least that can stay after a rejection. Argument-dependent
//! lookup finds a function through a class, and the plan moves one of the two.
//! Where a rejected reader has an error or a difference, the survey may have
//! such a lookup. Then its function stays, or else the class that brought it
//! in, and all others go on. Nothing here says that this cures the reader: it
//! is a proposal, and the image is judged like any other.
use super::{BTreeMap, BTreeSet, Digest, Physical, Value, compare, json_obj, json_u64, protocol};
use crate::migrate_run::UnitTrack;
use crate::verify_diagnostics::Difference;

type At = (Vec<u8>, u64);
/// By reader.
pub(super) type Places = BTreeMap<Digest, BTreeSet<At>>;

/// Why a unit stays, and the lookups that say so with the readers that each
/// one belongs to.
#[derive(Debug, PartialEq)]
pub(super) struct Apart {
    pub why: &'static str,
    lookups: BTreeMap<At, BTreeSet<Digest>>,
}

/// The places of the readers that are rejected in the end. The errors come
/// from the join of the evidence, the differences from verify itself.
pub(super) fn places(
    errors: &mut Places,
    differences: &mut BTreeMap<Digest, Vec<Difference>>,
    readers: &compare::Answers,
) -> Places {
    let rejected = readers.iter().filter(|(_, r)| !r.accepted).map(|(&id, _)| Digest(id));
    let all = rejected.map(|id| {
        let mut places = errors.remove(&id).unwrap_or_default();
        for d in differences.remove(&id).into_iter().flatten() {
            places.extend(d.at.iter().map(|&at| (d.file.clone(), at)));
        }
        (id, places)
    });
    all.filter(|(_, places)| !places.is_empty()).collect()
}

/// For every broken lookup at a place of a rejected reader, what has to stay
/// for it to hold again. One token of a template can stand for many lookups.
/// They all go into one plan: each plan costs a judgment, and a lookup that is
/// left out would be the next rejection.
pub(super) fn broken(
    places: &Places,
    rejected: &protocol::Readers,
    movers: &BTreeSet<Digest>,
    table: &Physical,
) -> BTreeMap<Digest, Apart> {
    let stays = |key: &Digest| !movers.contains(key);
    let mut rows = BTreeMap::<_, Vec<_>>::new();
    for (path, site, row) in table.apart(&stays) {
        rows.entry((path, site)).or_default().push(row);
    }
    let mut found = BTreeMap::<Digest, Apart>::new();
    for (&reader, places) in places.iter().filter(|(id, _)| rejected.contains(&id.0)) {
        for (path, site) in places {
            let rows = rows.get(&(&**path, *site)).into_iter().flatten();
            for key in rows.flat_map(|row| Physical::rejoin(row, &stays)) {
                let unit = found
                    .entry(key)
                    .or_insert_with(|| Apart { why: "lookup_apart", lookups: BTreeMap::new() });
                unit.lookups.entry((path.clone(), *site)).or_default().insert(reader);
            }
        }
    }
    found
}

impl Apart {
    /// Each lookup with one reader of it and the number of them.
    pub(super) fn report(&self, tracks: &[UnitTrack]) -> Value {
        let lookups = self.lookups.iter().map(|((path, site), readers)| {
            let first = readers.first().map_or(Value::Null, |id| compare::main_of(tracks, *id));
            json_obj(vec![
                ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                ("offset", json_u64(*site)),
                ("reader", first),
                ("readers", json_u64(readers.len() as u64)),
            ])
        });
        Value::Array(lookups.collect())
    }
}
