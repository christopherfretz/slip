#!/usr/bin/env python3
"""mut574.py <worktree>: SLIP_MUT-switched mutants of fold.rs. SKIP: no stop, staying copies exported as kept.
NOKEEP: no stop, colliding ids left out of the kept export. COLTIE: on a collision hold every copy of the id and fold again."""
import sys, pathlib
p = pathlib.Path(sys.argv[1]) / "crates/slip_reduce/src/fold.rs"; s = p.read_text()
def rep(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a); s = s.replace(a, b)
rep("struct BlockAcc {\n", '''/// MUTANT: unnamed units held on every copy, by unit id.
pub static MUT_TIED: std::sync::Mutex<BTreeSet<Digest>> = std::sync::Mutex::new(BTreeSet::new());
pub fn mutant(name: &str) -> bool {
    std::env::var("SLIP_MUT").is_ok_and(|v| v.split(',').any(|m| m == name))
}

struct BlockAcc {
''')
rep("pub fn fold(\n    shards: &dyn Shards,", '''pub fn fold(
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<FoldOutput, FoldError> {
    loop {
        match fold_once(shards, blobs, files, options) {
            Err(FoldError::ContentKeySplit { id, .. })
                if mutant("COLTIE") && MUT_TIED.lock().unwrap().insert(id) =>
            {
                eprintln!("MUT tied {id}");
            }
            r => return r,
        }
    }
}

fn fold_once(
    shards: &dyn Shards,''')
rep('''    drop(frozen_blobs);
    drop(observer_blobs);
''', '''    let mut mut_seeds: BTreeSet<Digest> = BTreeSet::new();
    {
        let tied = MUT_TIED.lock().unwrap().clone();
        for (file, blocks) in &mut blocks_by_file {
            for acc in blocks.values_mut() {
                let hold: Vec<UnnamedUnit> = acc
                    .unnamed
                    .iter()
                    .filter(|u| tied.contains(&unnamed_unit_id(u, file)))
                    .cloned()
                    .collect();
                for u in hold {
                    let id = unnamed_unit_id(&u, file);
                    if u.tu_local() {
                        scoped_to_local.entry(id).or_insert((u.key, file.clone()));
                    }
                    acc.unnamed.remove(&u);
                    acc.members.insert(MemberUnit { lo: u.lo, hi: u.hi, key: id });
                    all_member_units.insert(id);
                    mut_seeds.insert(id);
                }
            }
        }
    }
    drop(frozen_blobs);
    drop(observer_blobs);
''')
rep('''    // S8: seed only from unvouched files.''', '''    for key in &mut_seeds {
        stay_set.entry(*key).or_default().insert(StayReason::S6Pin);
        prov.entry((*key, StayReason::S6Pin)).or_insert_with(|| Prov::arm("pin"));
    }
    // S8: seed only from unvouched files.''')
rep('''    let provisional_collisions = if round_refuses(&pending_files) {''', '''    let split_ids: BTreeSet<Digest> = collisions.iter().map(|c| c.id).collect();
    for c in &collisions {
        eprintln!("MUT collision {} stays {:?} moves {:?}", c.id, String::from_utf8_lossy(&c.staying.0), String::from_utf8_lossy(&c.moving.0));
    }
    let provisional_collisions = if round_refuses(&pending_files) || mutant("SKIP") || mutant("NOKEEP") {''')
rep('''                if u.tu_local() {
                    local_kept_set.insert(LocalResident { key: u.key, file: pf.file.clone() });''', '''                if mutant("NOKEEP") && split_ids.contains(&id) {
                    continue;
                }
                if u.tu_local() {
                    local_kept_set.insert(LocalResident { key: u.key, file: pf.file.clone() });''')
p.write_text(s)
