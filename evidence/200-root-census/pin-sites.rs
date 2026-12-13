use std::fs;

use slip_model::edits::{PinSite, Place};
use slip_model::editset::{Cause, EditSet, InsertSite};

fn main() {
    for input in std::env::args_os().skip(1) {
        let set = EditSet::from_bytes(&fs::read(&input).expect("read EDTS"))
            .expect("decode EDTS");
        let emit = |site, class: &str, file: u64, lo, hi| {
            let path = String::from_utf8_lossy(&set.files[file as usize].path);
            for key in set.pins_of(site).unwrap_or_default() {
                println!("{}\t{key}\t{class}\t{path}\t{lo}\t{hi}", set.round);
            }
        };
        for refusal in &set.refusals {
            let Some(file) = refusal.file else { continue };
            if refusal.cause == Cause::NoEdit {
                continue;
            }
            let class = if refusal.cause == Cause::SiteRefused {
                refusal.reason.name()
            } else {
                refusal.cause.name()
            };
            let (lo, hi) = (refusal.lo, refusal.hi);
            emit(PinSite::Range(Place { file, lo, hi }), class, file, lo, hi);
        }
        for refusal in &set.insertions.refusals {
            if refusal.cause == Cause::NoEdit {
                continue;
            }
            let class = if refusal.cause == Cause::SiteRefused {
                refusal.reason.name()
            } else {
                refusal.cause.name()
            };
            let file = refusal.file;
            let at = refusal.at;
            let site = PinSite::Insert(InsertSite {
                file,
                at,
                side: refusal.side,
                rank: refusal.rank,
            });
            emit(site, class, file, at, at);
        }
    }
}
