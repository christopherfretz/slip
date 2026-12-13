use super::*;
use slip_model::{Plan, Status, edits::PinSite, formats::content_id};
use std::{env, fs, path::PathBuf};

struct Watch {
    path: String,
    lo: u32,
    hi: u32,
    counts: BTreeMap<String, usize>,
}

impl Watch {
    fn matches(&self, path: &[u8]) -> bool {
        std::str::from_utf8(path)
            .is_ok_and(|abs| abs.rsplit_once("/src/llvm/").is_some_and(|(_, p)| p == self.path))
    }

    fn hit(&mut self, label: String) {
        *self.counts.entry(label).or_default() += 1;
    }

    fn claims(&mut self, shard: &Shard, which: &str) {
        let Some(edits) = &shard.edits else {
            self.hit(format!("{which}_claim_shard_missing"));
            return;
        };
        let claims = edits.claims.iter().filter(|c| {
            c.lo == u64::from(self.lo)
                && c.hi == u64::from(self.hi)
                && self.matches(&edits.files[c.file as usize].path)
        });
        let profile: Vec<_> =
            claims.map(|c| (c.stance, c.reason.name(), c.tiers, c.votes)).collect();
        self.hit(format!("{which}_claims {profile:?}"));
    }
}

#[test]
#[ignore = "requires the retained hub store and its checked map sidecars"]
fn retained_anchor_join() {
    let store = PathBuf::from(env::var_os("SLIP_JOIN_STORE").unwrap());
    let scratch = PathBuf::from(env::var_os("SLIP_JOIN_SIDECARS").unwrap());
    let ordinary = EditSet::from_bytes(
        &fs::read(env::var_os("SLIP_JOIN_EDTS").unwrap()).expect("original round-1 edit set"),
    )
    .expect("decode original round-1 edit set");
    assert_eq!(ordinary.round, 1);
    let plan_id = ordinary.plan;
    let plan =
        Plan::from_bytes(&fs::read(store.join("plans").join(format!("{plan_id}.plan"))).unwrap())
            .unwrap();
    let root = store.join("shards").join(plan_id.to_string());
    let pins = include_str!("pins.tsv");
    let mut watched = pins
        .lines()
        .skip(1)
        .map(|row| {
            let fields: Vec<_> = row.split('\t').collect();
            Watch {
                path: fields[4].to_owned(),
                lo: fields[5].parse().unwrap(),
                hi: fields[6].parse().unwrap(),
                counts: BTreeMap::new(),
            }
        })
        .collect::<Vec<_>>();

    let mut offers = Offers::default();
    let mut observed = BTreeSet::new();
    for obs in plan.observers {
        let id = obs.id;
        let name = format!("{id}.shard");
        let survey = Shard::from_bytes(&fs::read(root.join("map.0").join(&name)).unwrap()).unwrap();
        let original =
            Shard::from_bytes(&fs::read(root.join("map.1").join(&name)).unwrap()).unwrap();
        if survey.outcome.status == Status::Ok && original.outcome.status == Status::Ok {
            observed.insert(id);
        }
        let paths = [survey.inputs, original.inputs.clone()]
            .into_iter()
            .flatten()
            .flatten()
            .map(|file| file.path)
            .chain(std::iter::once(obs.main.path))
            .collect::<BTreeSet<_>>();
        for path in &paths {
            offers.readers.entry(path.clone()).or_default().insert(id);
        }
        let sidecar = fs::read(scratch.join(format!("{id}.judge")));
        let parsed = match &sidecar {
            Ok(raw) => Some(decode(raw).unwrap()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => panic!("cannot read judge sidecar: {err}"),
        };
        let readback = root.join("map.18446744073709551516").join(&name);
        let replay = readback.is_file().then(|| {
            let data = fs::read(readback).unwrap();
            let shard = Shard::from_bytes(&data).unwrap();
            assert_eq!(shard.outcome.status, Status::Ok);
            (content_id(&data).unwrap(), shard)
        });
        for watch in &mut watched {
            if !paths.iter().any(|path| watch.matches(path)) {
                continue;
            }
            watch.hit("coordinator_readers".to_owned());
            watch.claims(&original, "original");
            if let Some((_, shard)) = &replay {
                watch.claims(shard, "replay");
            } else {
                watch.hit("replay_missing".to_owned());
            }
            if let Some(found) = &parsed {
                let site = found.iter().find(|offer| {
                    offer.site.lo == watch.lo
                        && offer.site.hi == watch.hi
                        && watch.matches(&offer.site.file.path)
                });
                if let Some(offer) = site {
                    let actions: Vec<_> = offer
                        .candidates
                        .iter()
                        .map(|candidate| match &candidate.action {
                            JudgeAction::Keep => (candidate.rung, String::from("KEEP")),
                            JudgeAction::Replace(bytes) => {
                                (candidate.rung, String::from_utf8_lossy(bytes).into_owned())
                            }
                        })
                        .collect();
                    watch.hit(format!("emitted {:?} {actions:?}", offer.original));
                } else {
                    watch.hit("site_missing_from_sidecar".to_owned());
                }
            } else {
                watch.hit("sidecar_missing".to_owned());
            }
        }
        if let (Ok(raw), Some((digest, shard))) = (sidecar, replay) {
            offers.add(&shard, digest, &raw).unwrap();
        }
    }
    let (choices, _) = offers.choices(&observed, &ordinary);
    for watch in &watched {
        let (lo, hi) = (u64::from(watch.lo), u64::from(watch.hi));
        let (_, file) = ordinary
            .files
            .iter()
            .enumerate()
            .find(|(_, file)| watch.matches(&file.path))
            .expect("watched file in original EditSet");
        let site = Site { file: file.clone(), lo: watch.lo, hi: watch.hi };
        let (joined, accepted) = (
            choices.get(&site).map(|choice| choice.joined.rung),
            offers.by_site.get(&site).map_or(0, BTreeMap::len),
        );
        let at = place(&ordinary, &site).unwrap();
        let pins = ordinary.pins_of(PinSite::Range(at)).unwrap_or_default();
        println!(
            "{} {lo}..{hi} accepted_offers={accepted} joined={joined:?} all_readers_ok={} pin_count={}",
            watch.path,
            offers.readers[&file.path].is_subset(&observed),
            pins.len()
        );
        for (name, count) in &watch.counts {
            println!("  {name}: {count}");
        }
        for entry in &ordinary.pins {
            if !entry.pins.iter().any(|key| pins.contains(key)) || entry.site == PinSite::Range(at)
            {
                continue;
            }
            let (index, start, end) = match entry.site {
                PinSite::Range(range) => (range.file, range.lo, range.hi),
                PinSite::Insert(insert) => (insert.file, insert.at, insert.at),
            };
            let other =
                ordinary.files[index as usize].path.rsplit(|&byte| byte == b'/').next().unwrap();
            println!(
                "  same key also pinned by {} {start}..{end}: {:?}",
                String::from_utf8_lossy(other),
                entry.reasons
            );
        }
    }
}
