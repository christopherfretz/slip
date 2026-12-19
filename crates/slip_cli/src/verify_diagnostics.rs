//! Provisional migration diagnostics, carried beside the unchanged SHRD format.

use std::path::Path;

use slip_model::formats::content_id;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{DiagnosticPoint, Digest, MigrationDiagnostic, Shard, Status};

pub fn write(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    diagnostics: &[MigrationDiagnostic],
) -> std::io::Result<()> {
    if shard.outcome.status != Status::Diagnosed || diagnostics.is_empty() {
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
    let path = dir.join(id.to_string());
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

fn encode_point(e: &mut Encoder, point: DiagnosticPoint) {
    e.uv(point.input as u64).uv(u64::from(point.offset));
}

pub fn read(
    dir: &Path,
    plan: Digest,
    id: Digest,
    shard: &Shard,
) -> Option<Vec<MigrationDiagnostic>> {
    if shard.outcome.status != Status::Diagnosed {
        return None;
    }
    let bytes = std::fs::read(dir.join(id.to_string())).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id {
        return None;
    }
    let count = d.count().ok()?;
    if count == 0 || count as u64 > shard.outcome.errors {
        return None;
    }
    let inputs = shard.inputs.as_deref()?;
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
    d.finish().ok()?;
    Some(diagnostics)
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
                candidates: vec![],
            },
            MigrationDiagnostic {
                primary: point(50),
                spelling: None,
                index: Some(1),
                candidates: vec![],
            },
            MigrationDiagnostic {
                primary: point(60),
                spelling: Some(point(60)),
                index: Some(2),
                candidates: vec![point(3)],
            },
        ];
        write(&dir, plan, &shard, &diagnostics).unwrap();
        assert_eq!(read(&dir, plan, id, &shard), Some(diagnostics.clone()));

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
}
