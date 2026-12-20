//! Normal form, route independence, irrelevance and units.
use super::*;
use slip_apply::flatten::flatten_materialized;
use slip_model::edits::PinSite;
use slip_model::editset::ProvenanceSite;
use slip_model::landings::{landings, layout};

pub(super) fn normal(flat: &EditSet, t0: &MemFiles) -> Result<(), String> {
    if flat.edits.is_empty() {
        return Ok(());
    }
    let lay = layout(flat).map_err(|e| format!("N layout {e:?}"))?;
    if lay.children[..lay.edits()].iter().any(|r| !r.is_empty())
        || lay.copies.iter().any(|c| !lay.carried(c).is_empty())
    {
        return Err("N nested edit or carrying copy".into());
    }
    let built = build_flat(flat, t0).map_err(|e| format!("N overlay {e:?}"))?;
    let spans: Vec<_> = built
        .overlay
        .files
        .iter()
        .flat_map(|f| f.spans.iter().map(|s| (&f.path, s.pre_lo, s.pre_hi)))
        .collect();
    let ranges: Vec<_> =
        flat.edits.iter().map(|e| (&flat.files[e.file as usize].path, e.lo, e.hi)).collect();
    if spans != ranges {
        return Err(format!("N {ranges:?} do not match {spans:?}"));
    }
    Ok(())
}

// Only Copy and literal representation can differ. Keep piece tags and
// their positions even for an Identifier that grants no spelling.
fn canonical(mut set: EditSet, t0: &MemFiles) -> EditSet {
    for e in &mut set.edits {
        for p in std::mem::take(&mut e.pieces) {
            let p = if let Piece::Copy(c) = p {
                let bytes = &t0.0[&set.files[c.file as usize].path];
                Piece::Literal(bytes[c.lo as usize..c.hi as usize].to_vec())
            } else {
                p
            };
            push_coalesced(&mut e.pieces, p);
        }
    }
    // A source named solely by a Copy disappears when written out.
    // Compare all file numbers in the common sorted T(0) path table.
    let map: Vec<_> = set.files.iter().map(|f| path_number(t0, &f.path)).collect();
    let number = |x: &mut u64| *x = map[*x as usize];
    for e in &mut set.edits {
        number(&mut e.file);
    }
    let flat = set.flat.as_mut().unwrap();
    for row in flat.provenance.iter_mut().chain(&mut flat.cancelled) {
        for origin in &mut row.origins {
            number(&mut origin.file);
        }
    }
    for r in &mut set.changed {
        number(&mut r.place.file);
    }
    for r in &mut set.reports {
        if let Some(p) = &mut r.report.place {
            number(&mut p.file);
        }
    }
    for r in &mut set.instances {
        number(&mut r.instance.place.file);
    }
    for r in &mut set.refusals {
        if let Some(file) = &mut r.file {
            number(file);
        }
        if let Some(p) = &mut r.other {
            number(&mut p.file);
        }
    }
    for r in &mut set.insertions.refusals {
        number(&mut r.file);
        if let Some(p) = &mut r.other {
            number(&mut p.file);
        }
        if let Some(p) = &mut r.other_insert {
            number(&mut p.file);
        }
    }
    for p in &mut set.pins {
        match &mut p.site {
            PinSite::Range(p) => number(&mut p.file),
            PinSite::Insert(p) => number(&mut p.file),
        }
    }
    set.files = t0.0.keys().map(|p| t0.file_ref(p)).collect();
    set
}

fn path_number(t0: &MemFiles, path: &[u8]) -> u64 {
    t0.0.keys().position(|p| p == path).expect("T(0) file") as u64
}

pub(super) fn routes(
    base: &EditSet,
    set: &EditSet,
    flat: &EditSet,
    t0: &MemFiles,
) -> Result<(), String> {
    if base.round == 0 {
        let other = flatten(base, set, set.round, t0).map_err(|e| format!("R2a compose {e:?}"))?;
        if &other != flat {
            return Err("R2a settling differs from composing on F0".into());
        }
    }
    let written =
        flatten_materialized(base, set, set.round, t0).map_err(|e| format!("R2b forced {e:?}"))?;
    if image(&written, t0) != image(flat, t0) {
        return Err("I4 forced bytes differ".into());
    }
    let sliced = canonical(flat.clone(), t0);
    let written = canonical(written, t0);
    if landings(&sliced) != landings(&written) || written != sliced {
        return Err("R2b writing out every destination changed the records or landings".into());
    }
    Ok(())
}

pub(super) fn unit(flat: &EditSet, t0: &MemFiles) -> Result<(), String> {
    let mut empty = make_set(flat.round + 1, vec![], vec![], vec![]);
    empty.plan = flat.plan;
    empty.transform = flat.transform;
    empty.scheme = flat.scheme;
    let result =
        flatten(flat, &empty, empty.round, t0).map_err(|e| format!("R6 empty step {e:?}"))?;
    if result != set_records::empty_result(flat, &empty) {
        return Err("R6 empty step changed base".into());
    }
    Ok(())
}

fn names(row: &EditProvenance, x: ProvenanceSite) -> bool {
    row.origins.iter().any(|o| {
        (o.pass, o.file, o.lo, o.hi, o.insertion.map(|i| (i.side, i.rank)))
            == (x.pass, x.file, x.lo, x.hi, x.insertion.map(|i| (i.side, i.rank)))
    })
}

fn compare_extra(
    old: &EditSet,
    plus: EditSet,
    x: ProvenanceSite,
    t0: &MemFiles,
    fresh: bool,
) -> Result<(), String> {
    let mut before = canonical(old.clone(), t0);
    let mut after = canonical(plus.clone(), t0);
    let old_rows = before.flat.take().unwrap();
    let new_rows = after.flat.take().unwrap();
    let old_edits = std::mem::take(&mut before.edits);
    let new_edits = std::mem::take(&mut after.edits);

    if before != after {
        return Err(format!("R3 set records changed (fresh={fresh})"));
    }
    if !new_rows.provenance.iter().chain(&new_rows.cancelled).any(|row| names(row, x)) {
        return Err(format!("R3 extra origin missing {x:?}"));
    }
    let older = || old_edits.iter().zip(&old_rows.provenance);
    let newer = || new_edits.iter().zip(&new_rows.provenance);
    for (e, row) in newer() {
        if !names(row, x) && !older().any(|v| v == (e, row)) {
            return Err(format!("R3 unrelated live row changed {e:?}, extra {x:?}"));
        }
    }
    for (e, row) in older() {
        if !newer().any(|(n, p)| {
            (e, row) == (n, p) || (n.file == e.file && n.lo <= e.lo && e.hi <= n.hi && names(p, x))
        }) {
            return Err(format!("R3 displaced row lacks covering origin {e:?}, extra {x:?}"));
        }
    }
    for row in &new_rows.cancelled {
        if !names(row, x) && !old_rows.cancelled.contains(row) {
            return Err("R3 unrelated cancelled row changed".into());
        }
    }
    for row in &old_rows.cancelled {
        if !new_rows.cancelled.iter().any(|new| {
            new == row || (names(new, x) && row.origins.iter().all(|o| new.origins.contains(o)))
        }) {
            return Err("R3 cancelled row lost".into());
        }
    }
    Ok(())
}

pub(super) fn irrelevant(
    base: &EditSet,
    set: &EditSet,
    flat: &EditSet,
    t0: &MemFiles,
    previous: &MemFiles,
) -> Result<(), String> {
    // Append to keep input file numbers stable. Compare output rows by path.
    let mut extra = t0.clone();
    let path = b"/s/z.cc";
    extra.0.insert(path.to_vec(), b"z".to_vec());
    let mut plus = set.clone();
    let file = plus.files.len() as u64;
    plus.files.push(extra.file_ref(path));
    let insert = make_insert(
        file,
        0,
        Side::Before,
        0,
        TokenRange { lo: 0, hi: 1 },
        vec![Piece::Literal(b"int ".to_vec())],
    );
    let mut x = EditProvenance::from_insert_edit(set.round, 0, &insert, true).origins[0];
    plus.insertions.edits.push(insert);
    let augmented =
        flatten(base, &plus, set.round, &extra).map_err(|e| format!("R3 fresh {e:?}"))?;
    x.file = path_number(&extra, path);
    compare_extra(flat, augmented, x, &extra, true)?;
    if set.files.is_empty() {
        return Ok(());
    }
    let mut rng =
        Rng(u64::from_le_bytes(set.files[0].content.0[..8].try_into().unwrap()) ^ set.round);
    let file = rng.range(set.files.len());
    let src = &set.files[file];
    if src.size == 0 {
        return Ok(());
    }
    let mut plus = set.clone();
    let mut x = if rng.range(2) == 0 {
        let lo = rng.range(src.size as usize) as u64;
        let e = make_edit(file as u64, lo, lo + 1, vec![Piece::Literal(b"q".to_vec())]);
        let x = EditProvenance::from_edit(set.round, 0, &e).origins[0];
        plus.edits.push(e);
        plus.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
        x
    } else {
        let tokens = ident_tokens(&previous.0[&src.path]);
        if tokens.is_empty() {
            return Ok(());
        }
        let t = tokens[rng.range(tokens.len())];
        let e = make_insert(
            file as u64,
            t.lo,
            Side::Before,
            99,
            t,
            vec![Piece::Literal(b"q;".to_vec())],
        );
        let x = EditProvenance::from_insert_edit(set.round, 0, &e, true).origins[0];
        plus.insertions.edits.push(e);
        plus.insertions.edits.sort_by_key(|e| (e.file, e.at, e.side as u8, e.rank));
        x
    };
    if usable(&plus, previous) {
        let augmented =
            flatten(base, &plus, set.round, t0).map_err(|e| format!("R3 existing {e:?}"))?;
        assert_i4(base, &plus, &augmented, t0).map_err(|e| format!("I4 extra: {e:?}"))?;
        x.file = path_number(t0, &src.path);
        compare_extra(flat, augmented, x, t0, false)?;
    }
    Ok(())
}
