use slip_model::edits::{PinSite, Place, Reason};
use slip_model::editset::{Cause, EditSet, InsertSite};
use slip_model::json::{self, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::PathBuf,
};
fn main() {
    let root = PathBuf::from(env::args_os().nth(1).unwrap());
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let store = root.join("migrate-store");
    for round in summary.get("rounds").and_then(Value::as_array).unwrap() {
        let ordinal = round.get("round").and_then(Value::as_u64).unwrap();
        if round.get("pins_added").and_then(Value::as_u64).unwrap() == 0 {
            continue;
        }
        assert_eq!(round.get("fallback_total").and_then(Value::as_u64).unwrap(), 0);
        let id = round.get("edit_set_id").and_then(Value::as_str).unwrap();
        let set =
            EditSet::from_bytes(&fs::read(store.join("edits").join(format!("{id}.edts"))).unwrap())
                .unwrap();
        let mut notes = BTreeMap::<_, BTreeSet<_>>::new();
        for note in &set.reports {
            if let Some(p) = note.report.place
                && let Some(v) = note.report.message.strip_prefix(b"spell_rejected: ")
            {
                notes.entry(p).or_default().insert(String::from_utf8_lossy(v));
            }
        }
        let row = |cause: Cause, reason: Reason, site: Option<PinSite>, mac: bool| {
            if cause == Cause::NoEdit {
                return;
            }
            let class = if cause == Cause::SiteRefused { reason.name() } else { cause.name() };
            let deferrable = !mac
                && matches!(site, Some(PinSite::Range(_)))
                && matches!(
                    (cause, reason),
                    (Cause::Divergent, _) | (Cause::SiteRefused, Reason::SpellRejected)
                );
            let (file, lo, hi, code) = match site {
                Some(PinSite::Range(p)) => {
                    let code = if class == "spell_rejected" {
                        notes
                            .get(&p)
                            .map(|n| n.iter().map(|s| s.as_ref()).collect::<Vec<_>>().join(","))
                            .unwrap_or("unnoted".to_owned())
                    } else {
                        String::new()
                    };
                    (String::from_utf8_lossy(&set.files[p.file as usize].path), p.lo, p.hi, code)
                }
                Some(PinSite::Insert(i)) => (
                    String::from_utf8_lossy(&set.files[i.file as usize].path),
                    i.at,
                    i.at,
                    String::new(),
                ),
                None => (std::borrow::Cow::Borrowed(""), 0, 0, String::new()),
            };
            let keys = site.and_then(|s| set.pins_of(s)).unwrap_or_default();
            let keys = keys.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",");
            println!("{ordinal}\t{class}\t{deferrable}\t{file}\t{lo}\t{hi}\t{code}\t{keys}");
        };
        for r in &set.refusals {
            row(
                r.cause,
                r.reason,
                r.file.map(|file| PinSite::Range(Place { file, lo: r.lo, hi: r.hi })),
                r.macro_site.is_some(),
            );
        }
        for r in &set.insertions.refusals {
            row(
                r.cause,
                r.reason,
                Some(PinSite::Insert(InsertSite {
                    file: r.file,
                    at: r.at,
                    side: r.side,
                    rank: r.rank,
                })),
                r.macro_site.is_some(),
            );
        }
    }
}
