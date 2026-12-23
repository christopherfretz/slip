//! Evidence supplied by the `wp530_driver` test executable only.
use super::*;
use crate::migrate_run::judge::Basis;

/// WP-571. Lose the edits of `m.cpp` from the offset `WP571_LOSE` on, as a
/// planner does which misses an opening. Every reader accepts that image.
pub(in super::super) fn lose(set: &mut EditSet) {
    let Ok(from) = std::env::var("WP571_LOSE") else { return };
    let from: u64 = from.parse().unwrap();
    let Some(file) = set.files.iter().position(|f| f.path.ends_with(b"/m.cpp")) else { return };
    let kept: Vec<_> = set.edits.iter().map(|e| e.file as usize != file || e.lo < from).collect();
    let mut each = kept.iter();
    set.edits.retain(|_| *each.next().unwrap());
    set.groups.clear();
    if let Some(flat) = &mut set.flat {
        let mut each = kept.iter();
        flat.provenance.retain(|_| *each.next().unwrap());
    }
}

/// The same for a set the run already named.
pub(in super::super) fn lose_from(id: &mut Digest, set: &mut EditSet) {
    let edits = set.edits.len();
    lose(set);
    if edits != set.edits.len() {
        *id = slip_model::formats::content_id(&set.to_bytes()).unwrap();
    }
}

/// The same loss in the image of the last pass.
pub(in super::super) fn lose_banked(store: &Store, bank: &mut Bank) -> Result<()> {
    let edits = bank.flat.edits.len();
    lose(&mut bank.flat);
    if edits != bank.flat.edits.len() {
        let built = slip_apply::flatten::build_flat(&bank.flat, &DiskFiles)
            .map_err(|e| Failure::Input(format!("split image: {e:?}")))?;
        for (id, bytes) in &built.blobs {
            assert_eq!(*id, store.publish_blob(bytes).unwrap());
        }
        let mut overlay = built.overlay;
        include_base(&mut overlay, &bank.overlay);
        bank.overlay = Arc::new(overlay);
    }
    Ok(())
}

/// The placement records of a sweep's last image are lost. The pass then
/// reports none of its movers as moved.
pub(in super::super) fn unplaced(evidence: &mut crate::verify_diagnostics::Evidence) {
    evidence.missing |= std::env::var_os("WP571_UNPLACED").is_some();
}

/// WP-631. The run reaches its end with an accepted set of which verify read
/// no image.
pub(in super::super) fn unread<T>(judged: &mut Option<T>) {
    if std::env::var("WP530_CASE").is_ok_and(|case| case == "unread") {
        *judged = None;
    }
}

pub(in super::super) fn challenge(
    basis: &Basis<'_>,
    frames: &mut [Frame],
    current: &Bank,
    checked: &mut Gate,
    rule: &MigrateRule,
    survey: &KeyedShards<'_>,
    judge: &mut super::super::judge::Driver,
) -> Result<()> {
    let Ok(case) = std::env::var("WP530_CASE") else { return Ok(()) };
    if case == "unedited" {
        // A replay which drops every edit of the first pass. All its movers
        // stay, also one that no recorded opening declares.
        let first = &mut frames[0];
        first.ladders.reset_all();
        let repair = first.rebuild(basis, 1, rule, survey, &mut String::new())?.unwrap();
        assert!(repair.set.edits.is_empty());
        let opened: BTreeSet<_> =
            first.table.roots.values().flatten().flat_map(|r| &r.units).copied().collect();
        let (opened, unopened): (Vec<_>, Vec<_>) =
            first.movers.iter().partition(|&k| opened.contains(k));
        assert!(!opened.is_empty() && !unopened.is_empty());
        assert!(opened.iter().all(|k| repair.declared.kept().contains(k)));
        assert!(repair.movers.is_empty());
        let err = &mut io::stderr();
        assert!(gate(basis, &repair.image, &repair.declared, judge, err)?.clean);
        return Ok(());
    }
    let [first, second] = frames else { panic!("expected two banked passes") };
    let units = first.creations.units();
    assert_eq!(units.len(), 2);
    assert_eq!(second.creations.units(), units);
    if case == "drop" {
        // Reject the ADL changes at the final gate. Replay must drop their
        // pass-1 insertion, keeping the independent edits to the other file.
        let (i, file) = current
            .overlay
            .files
            .iter()
            .enumerate()
            .find(|(_, f)| f.path.ends_with(b"/b.cpp"))
            .unwrap();
        checked.clean = false;
        checked.points = file.spans.iter().map(|s| (i, s.post_lo, true)).collect();
        assert!(!checked.points.is_empty());
        return Ok(());
    }
    assert_eq!(case, "rebuild");
    let mut reason = String::new();
    let rebuild =
        |frame: &Frame, reason: &mut String| frame.rebuild(basis, 2, rule, survey, reason);
    // These post-image unit ids cannot be looked up in the original survey.
    let saved = second.stayed.clone();
    second.stayed.extend(units);
    let carried = rebuild(second, &mut reason)?.unwrap();
    assert!(reason.is_empty(), "{reason}");
    assert_eq!(carried.declared.created(), second.declared.created());
    assert_eq!(carried.image.files, current.overlay.files);
    let previous = second.base.as_ref().unwrap();
    assert_ne!(carried.image.files, previous.overlay.files);

    // An unknown original stayer must instead abandon this replay frame.
    let missing = Digest([0xf5; 32]);
    second.stayed.insert(missing);
    let refused = rebuild(second, &mut reason)?.unwrap();
    assert!(reason.starts_with("unreconciled_declaration in pass 2 over bank 1:"), "{reason}");
    assert!(reason.contains(&missing.to_string()), "{reason}");
    assert_eq!(refused.image, previous.overlay);
    assert_eq!(refused.declared, previous.declared);
    second.stayed = saved;

    // The local reading is still present, but its insertion identity is lost.
    let saved = second.creations.clone();
    second.creations.lose_insertion_rank();
    reason.clear();
    let refused = rebuild(second, &mut reason)?.unwrap();
    assert_eq!(reason, saved.unprojectable(2));
    assert_eq!(refused.image, previous.overlay);
    assert_eq!(refused.declared, previous.declared);
    second.creations = saved;
    eprintln!("checked second-frame rebuilds");
    Ok(())
}
