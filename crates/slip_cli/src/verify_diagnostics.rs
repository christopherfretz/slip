//! Provisional migration diagnostics, carried beside the unchanged SHRD format.

use std::path::Path;

use slip_model::formats::content_id;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{
    CaretPosition, DiagnosticPoint, Digest, FirstErrorRecord, MigrationDiagnostic,
    MigrationDiagnostics, Shard, SourceOffset, Status,
};

pub fn write(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    all: &MigrationDiagnostics,
) -> std::io::Result<()> {
    let diagnostics = &all.points;
    if shard.outcome.status != Status::Diagnosed
        || (diagnostics.is_empty() && all.first_error.is_none())
    {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).count(diagnostics.len());
    for diagnostic in diagnostics {
        encode_point(&mut e, diagnostic.primary);
        e.count(diagnostic.candidates.len());
        for &candidate in &diagnostic.candidates {
            encode_point(&mut e, candidate);
        }
    }
    // WP-277: a trailer, one entry per diagnostic: its index plus one (0:
    // unknown), then its spelling (0: none, 1: the caret, 2: a point
    // follows). A sidecar without it was written before: written carets,
    // indices unknown.
    for diagnostic in diagnostics {
        e.uv(diagnostic.index.map_or(0, |i| u64::from(i) + 1));
        match diagnostic.spelling {
            None => {
                e.uv(0);
            }
            Some(at) if at == diagnostic.primary => {
                e.uv(1);
            }
            Some(at) => {
                e.uv(2);
                encode_point(&mut e, at);
            }
        }
    }
    // WP-277: a second trailer, error 0's record (0: none, 1: a record
    // follows): its id, its caret, its physical place and its spelling, each
    // 0 (none) or 1 and its fields. A sidecar without it has none: unknown.
    match &all.first_error {
        None => {
            e.uv(0);
        }
        Some(first) => {
            e.uv(1);
            match &first.diag_id {
                None => e.uv(0),
                Some(id) => e.uv(1).str(id),
            };
            match &first.caret {
                None => e.uv(0),
                Some(at) => e.uv(1).str(&at.file).uv(u64::from(at.line)).uv(u64::from(at.col)),
            };
            for place in [&first.physical, &first.spelling] {
                match place {
                    None => e.uv(0),
                    Some(at) => e.uv(1).str(&at.file).uv(u64::from(at.offset)),
                };
            }
        }
    }
    // WP-277: a third trailer, one entry per diagnostic: its expansion
    // sites (a count, then the points). A sidecar without it has none.
    for diagnostic in diagnostics {
        e.count(diagnostic.expansions.len());
        for &at in &diagnostic.expansions {
            encode_point(&mut e, at);
        }
    }
    let path = dir.join(id.to_string());
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

fn encode_point(e: &mut Encoder, point: DiagnosticPoint) {
    e.uv(point.input as u64).uv(u64::from(point.offset));
}

/// The sidecar of the diagnosed shard `id` of `plan`: none when it is
/// missing, bound to another shard or malformed, or holds neither a point
/// nor error 0's record. A sidecar written before a trailer reads as that
/// trailer's fields unknown.
pub fn read(dir: &Path, plan: Digest, id: Digest, shard: &Shard) -> Option<MigrationDiagnostics> {
    if shard.outcome.status != Status::Diagnosed {
        return None;
    }
    let bytes = std::fs::read(dir.join(id.to_string())).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id {
        return None;
    }
    let count = d.count().ok()?;
    if count as u64 > shard.outcome.errors {
        return None;
    }
    let inputs = shard.inputs.as_deref().unwrap_or_default();
    let point = |d: &mut Decoder<'_>| {
        let input = usize::try_from(d.uv().ok()?).ok()?;
        let offset = u32::try_from(d.uv().ok()?).ok()?;
        (u64::from(offset) < inputs.get(input)?.size).then_some(DiagnosticPoint { input, offset })
    };
    let mut diagnostics = Vec::new();
    for _ in 0..count {
        let primary = point(&mut d)?;
        let candidates = (0..d.count().ok()?).map(|_| point(&mut d)).collect::<Option<Vec<_>>>()?;
        diagnostics.push(MigrationDiagnostic::written_at(primary, candidates));
    }
    if d.remaining() != 0 {
        for diagnostic in &mut diagnostics {
            diagnostic.index = match d.uv().ok()? {
                0 => None,
                n => Some(u32::try_from(n - 1).ok()?),
            };
            diagnostic.spelling = match d.uv().ok()? {
                0 => None,
                1 => Some(diagnostic.primary),
                2 => Some(point(&mut d)?),
                _ => return None,
            };
        }
    }
    let first_error = if d.remaining() != 0 { first_error(&mut d)? } else { None };
    if d.remaining() != 0 {
        for diagnostic in &mut diagnostics {
            let count = d.count().ok()?;
            diagnostic.expansions = (0..count).map(|_| point(&mut d)).collect::<Option<_>>()?;
        }
    }
    d.finish().ok()?;
    if diagnostics.is_empty() && first_error.is_none() {
        return None;
    }
    Some(MigrationDiagnostics { points: diagnostics, first_error })
}

/// The second trailer: `Some(None)` for no record, `None` when malformed.
#[allow(clippy::option_option, reason = "malformed apart from no record")]
fn first_error(d: &mut Decoder<'_>) -> Option<Option<FirstErrorRecord>> {
    let present = |d: &mut Decoder<'_>| match d.uv().ok()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    if !present(d)? {
        return Some(None);
    }
    let diag_id = if present(d)? { Some(d.str().ok()?.to_owned()) } else { None };
    let caret = if present(d)? {
        let file = d.str().ok()?.to_owned();
        let line = u32::try_from(d.uv().ok()?).ok()?;
        let col = u32::try_from(d.uv().ok()?).ok()?;
        Some(CaretPosition { file, line, col })
    } else {
        None
    };
    let mut offset = || -> Option<Option<SourceOffset>> {
        if !present(d)? {
            return Some(None);
        }
        let file = d.str().ok()?.to_owned();
        let offset = u32::try_from(d.uv().ok()?).ok()?;
        Some(Some(SourceOffset { file, offset }))
    };
    let physical = offset()?;
    let spelling = offset()?;
    Some(Some(FirstErrorRecord { diag_id, caret, physical, spelling }))
}

#[cfg(test)]
mod tests {
    use slip_model::{FileRef, Outcome, Phase};

    use super::*;
    use crate::case_scratch;

    /// A diagnosed verify shard with one input of 100 bytes.
    fn diagnosed() -> Shard {
        Shard {
            observer: Digest([1; 32]),
            phase: Phase::Verify,
            round: 0,
            outcome: Outcome {
                status: Status::Diagnosed,
                errors: 3,
                warnings: 0,
                message: "e".to_owned(),
            },
            inputs: Some(vec![FileRef {
                path: b"/s/a.cc".to_vec(),
                size: 100,
                content: Digest([2; 32]),
            }]),
            counters: vec![],
            digests: None,
            verdict: None,
            edits: None,
            binding: None,
            rule_use: None,
            spellings: None,
            names: None,
            negatives: None,
            found: None,
            rebuilt_use: None,
            surplus: None,
            existing_use: None,
            ownership: None,
            token_use: None,
            watched_rows: None,
            facts: None,
            consulted: None,
            relaxed: None,
            owned_lists: None,
            ownership_pending: None,
            pins: None,
            cmdline_skipped: None,
            read_only_cuts: None,
            made_by: None,
            by_outcome: None,
        }
    }

    /// WP-277: the sidecar carries each diagnostic's index and spelling; one
    /// written before them (no trailer) reads as written carets with no
    /// index; a malformed trailer is no sidecar.
    #[test]
    fn wp277_the_sidecar_carries_the_index_and_reads_old_sidecars() {
        let dir = case_scratch::Scratch::in_temp("slip-wp277-sidecar").unwrap();
        let (plan, shard) = (Digest([9; 32]), diagnosed());
        let id = content_id(&shard.to_bytes()).unwrap();
        let point = |offset| DiagnosticPoint { input: 0, offset };
        let diagnostics = vec![
            MigrationDiagnostic {
                primary: point(40),
                spelling: Some(point(7)),
                index: Some(0),
                expansions: vec![point(20), point(40)],
                candidates: vec![],
            },
            MigrationDiagnostic {
                primary: point(50),
                spelling: None,
                index: Some(1),
                expansions: vec![],
                candidates: vec![],
            },
            MigrationDiagnostic {
                primary: point(60),
                spelling: Some(point(60)),
                index: Some(2),
                expansions: vec![],
                candidates: vec![point(3)],
            },
        ];
        let all = MigrationDiagnostics { points: diagnostics.clone(), first_error: None };
        write(&dir, plan, &shard, &all).unwrap();
        assert_eq!(read(&dir, plan, id, &shard), Some(all));

        // The form before WP-277: the same bytes without the trailer.
        let mut e = Encoder::new();
        e.digest(&plan).digest(&id).count(2);
        for d in &diagnostics[1..] {
            encode_point(&mut e, d.primary);
            e.count(d.candidates.len());
            for &c in &d.candidates {
                encode_point(&mut e, c);
            }
        }
        std::fs::write(dir.join(id.to_string()), e.into_bytes()).unwrap();
        let old = read(&dir, plan, id, &shard).unwrap();
        assert_eq!(old.first_error, None);
        let old = old.points;
        assert_eq!(
            old,
            [
                MigrationDiagnostic::written_at(point(50), vec![]),
                MigrationDiagnostic::written_at(point(60), vec![point(3)]),
            ]
        );
        assert!(old.iter().all(|d| d.index.is_none() && d.written()));

        // A trailer with a spelling tag of 3 is no sidecar.
        let mut bytes = std::fs::read(dir.join(id.to_string())).unwrap();
        bytes.extend([1, 3, 1, 1]);
        std::fs::write(dir.join(id.to_string()), bytes).unwrap();
        assert_eq!(read(&dir, plan, id, &shard), None);
    }

    /// WP-277: error 0's record (Kiln's id, its caret, its physical place,
    /// its spelling) round-trips as fields, with points and without any (an
    /// unplaced error 0 alone); a sidecar written before the record (the
    /// first trailer only) reads as no record, its points unchanged.
    #[test]
    fn wp277_the_sidecar_carries_error_0s_record_and_reads_without_it() {
        let dir = case_scratch::Scratch::in_temp("slip-wp277-first-error").unwrap();
        let (plan, shard) = (Digest([9; 32]), diagnosed());
        let id = content_id(&shard.to_bytes()).unwrap();
        let point = |offset| DiagnosticPoint { input: 0, offset };
        let first = FirstErrorRecord {
            diag_id: Some("sema_undeclared_var_use".to_owned()),
            caret: Some(CaretPosition { file: "/s/b.h".to_owned(), line: 12, col: 7 }),
            physical: Some(SourceOffset { file: "/s/b.h".to_owned(), offset: 301 }),
            spelling: Some(SourceOffset { file: "/s/m.h".to_owned(), offset: 44 }),
        };
        let placed = MigrationDiagnostic {
            primary: point(50),
            spelling: Some(point(50)),
            index: Some(1),
            expansions: vec![],
            candidates: vec![],
        };
        // With a point, and alone; and a record with every field unknown.
        let bare = FirstErrorRecord::default();
        for all in [
            MigrationDiagnostics { points: vec![placed.clone()], first_error: Some(first.clone()) },
            MigrationDiagnostics { points: vec![], first_error: Some(first.clone()) },
            MigrationDiagnostics { points: vec![], first_error: Some(bare) },
        ] {
            write(&dir, plan, &shard, &all).unwrap();
            assert_eq!(read(&dir, plan, id, &shard), Some(all));
        }

        // Neither a point nor a record: no sidecar is written.
        let before = std::fs::read(dir.join(id.to_string())).unwrap();
        write(&dir, plan, &shard, &MigrationDiagnostics::default()).unwrap();
        assert_eq!(std::fs::read(dir.join(id.to_string())).unwrap(), before);

        // Written before the record: the first trailer only.
        let mut e = Encoder::new();
        e.digest(&plan).digest(&id).count(1);
        encode_point(&mut e, placed.primary);
        e.count(0);
        e.uv(2).uv(1);
        std::fs::write(dir.join(id.to_string()), e.into_bytes()).unwrap();
        let old = read(&dir, plan, id, &shard).unwrap();
        assert_eq!(old, MigrationDiagnostics { points: vec![placed], first_error: None });

        // A record's presence tag of 2 is no sidecar.
        let mut bytes = std::fs::read(dir.join(id.to_string())).unwrap();
        bytes.push(2);
        std::fs::write(dir.join(id.to_string()), bytes).unwrap();
        assert_eq!(read(&dir, plan, id, &shard), None);
    }

    /// WP-277: each diagnostic's expansion sites round-trip in the third
    /// trailer; a sidecar written before it (two trailers) reads as none,
    /// and an expansion past its input is no sidecar.
    #[test]
    fn wp277_the_sidecar_carries_the_expansions_and_reads_without_them() {
        let dir = case_scratch::Scratch::in_temp("slip-wp277-expansions").unwrap();
        let (plan, shard) = (Digest([9; 32]), diagnosed());
        let id = content_id(&shard.to_bytes()).unwrap();
        let point = |offset| DiagnosticPoint { input: 0, offset };
        let first = MigrationDiagnostic {
            primary: point(70),
            spelling: Some(point(12)),
            index: Some(0),
            expansions: vec![point(33), point(70)],
            candidates: vec![],
        };
        let all = MigrationDiagnostics { points: vec![first.clone()], first_error: None };
        write(&dir, plan, &shard, &all).unwrap();
        assert_eq!(read(&dir, plan, id, &shard), Some(all));

        // Two trailers: the index and spelling, and no record.
        let mut e = Encoder::new();
        e.digest(&plan).digest(&id).count(1);
        encode_point(&mut e, first.primary);
        e.count(0);
        e.uv(1).uv(2);
        encode_point(&mut e, point(12));
        e.uv(0);
        std::fs::write(dir.join(id.to_string()), e.into_bytes()).unwrap();
        let old = read(&dir, plan, id, &shard).unwrap();
        let expected = MigrationDiagnostic { expansions: vec![], ..first };
        assert_eq!(old.points, [expected]);

        // An expansion at offset 200 of a 100-byte input: no sidecar.
        let mut bytes = std::fs::read(dir.join(id.to_string())).unwrap();
        bytes.extend([1, 0]);
        bytes.extend([0xc8, 0x01]);
        std::fs::write(dir.join(id.to_string()), bytes).unwrap();
        assert_eq!(read(&dir, plan, id, &shard), None);
    }
}
