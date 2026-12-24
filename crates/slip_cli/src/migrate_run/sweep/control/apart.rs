//! WP-702. The least that can stay after a rejection. Argument-dependent
//! lookup finds a function through a class, and the plan moves one of the two.
//! Where a rejected reader has an error or a difference, the survey may have
//! such a lookup. Then its function stays, or else the class that brought it
//! in, and all others go on. If the survey has none, then a function that is
//! found only after the move stays. Nothing here says that this cures the reader: it
//! is a proposal, and the image is judged like any other.
use super::{
    BTreeMap, BTreeSet, Digest, Physical, Value, blame, compare, json_obj, json_u64, protocol,
};
use crate::migrate_run::UnitTrack;
use crate::verify_diagnostics::Difference;

type At = (Vec<u8>, u64);
/// By reader.
pub(super) type Places = BTreeMap<Digest, Place>;

/// Where a reader says that the image is wrong, in the original files.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Place {
    at: BTreeSet<At>,
    /// What is found only after the edits, and where.
    after: BTreeMap<Digest, BTreeSet<At>>,
}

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
    errors: &mut BTreeMap<Digest, BTreeSet<At>>,
    differences: &mut BTreeMap<Digest, Vec<Difference>>,
    readers: &compare::Answers,
) -> Places {
    let rejected = readers.iter().filter(|(_, r)| !r.accepted).map(|(&id, _)| Digest(id));
    let all = rejected.map(|id| {
        let mut place = Place { at: errors.remove(&id).unwrap_or_default(), ..Place::default() };
        for d in differences.remove(&id).into_iter().flatten() {
            let at: Vec<_> = d.at.iter().map(|&at| (d.file.clone(), at)).collect();
            for key in d.refs {
                place.after.entry(key).or_default().extend(at.iter().take(1).cloned());
            }
            place.at.extend(at);
        }
        (id, place)
    });
    all.filter(|(_, place)| *place != Place::default()).collect()
}

/// For every broken lookup at a place of a rejected reader, what has to stay
/// for it to hold again. One token of a template can stand for many lookups.
/// They all go into one plan: each plan costs a judgment, and a lookup that is
/// left out would be the next rejection. A reader without such a lookup names
/// the moving units that it finds only after the edits.
pub(super) fn broken(
    places: &Places,
    rejected: &protocol::Readers,
    survey: &blame::Survey,
    movers: &BTreeSet<Digest>,
    table: &Physical,
) -> BTreeMap<Digest, Apart> {
    let stays = |key: &Digest| !movers.contains(key);
    let mut rows = BTreeMap::<_, Vec<_>>::new();
    for (path, site, row) in table.apart(&stays) {
        rows.entry((path, site)).or_default().push(row);
    }
    let mut found = BTreeMap::<Digest, Apart>::new();
    let mut stay = |key, why, at: &At, reader| {
        let unit = found.entry(key).or_insert_with(|| Apart { why, lookups: BTreeMap::new() });
        unit.lookups.entry(at.clone()).or_default().insert(reader);
    };
    for (&reader, place) in places.iter().filter(|(id, _)| rejected.contains(&id.0)) {
        let mut known = false;
        for at in &place.at {
            for row in rows.get(&(&*at.0, at.1)).into_iter().flatten() {
                for key in Physical::rejoin(row, &stays) {
                    known = true;
                    stay(key, "lookup_apart", at, reader);
                }
            }
        }
        for (&key, at) in place.after.iter().filter(|_| !known) {
            if let Some(key) = survey.unit(key).filter(|key| movers.contains(key)) {
                for at in at {
                    stay(key, "found_after_the_move", at, reader);
                }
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
