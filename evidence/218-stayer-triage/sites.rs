// Decode the sanitized EditSets with the measured slip_model.
use slip_model::edits::{PinSite, Place};
use slip_model::editset::{EditSet, InsertSite};
fn main() {
    for path in std::env::args_os().skip(1) {
        let mut data = std::fs::read(path).unwrap();
        // Sanitization may replace paths without updating the content trailer.
        let n = data.len() - 32;
        let trailer = slip_model::hash::content_digest(&data[..n]);
        data[n..].copy_from_slice(trailer.as_bytes());
        let set = EditSet::from_bytes(&data).unwrap();
        let emit = |file: u64,
                    lo: u64,
                    hi: u64,
                    tag: &str,
                    keys: &[slip_model::Digest],
                    readers: &[slip_model::Digest]| {
            let path = std::str::from_utf8(&set.files[file as usize].path).unwrap();
            let file = path.split_once("/llvm/").unwrap().1;
            let observers = readers.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
            if tag == "cert" {
                println!("{}\t{file}\t{lo}\t{hi}\tcert\t-\t-", set.round);
            }
            for key in keys {
                println!("{}\t{file}\t{lo}\t{hi}\t{tag}\t{key}\t{observers}", set.round)
            }
        };
        for r in &set.refusals {
            if let Some(file) = r.file {
                let p = Place { file, lo: r.lo, hi: r.hi };
                emit(
                    file,
                    r.lo,
                    r.hi,
                    r.reason.name(),
                    set.pins_of(PinSite::Range(p)).unwrap_or_default(),
                    &r.first,
                );
            }
        }
        for r in &set.insertions.refusals {
            let p = InsertSite { file: r.file, at: r.at, side: r.side, rank: r.rank };
            emit(
                r.file,
                r.at,
                r.at,
                r.reason.name(),
                set.pins_of(PinSite::Insert(p)).unwrap_or_default(),
                &r.first,
            );
        }
        if set.round == 6 {
            for e in &set.edits {
                emit(e.file, e.lo, e.hi, "edit", &e.subjects, &[])
            }
        }
        for row in &set.reports {
            if row.report.message != b"stringized split certificate" {
                continue;
            }
            if let Some(p) = row.report.place {
                emit(p.file, p.lo, p.hi, "cert", &[], &[]);
            }
        }
    }
}
