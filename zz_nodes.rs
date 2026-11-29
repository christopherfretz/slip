// Review dump (untracked; review-122e): every unreached audited node of every
// gate pair directory, with its unit, to compare two heads.
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::Side;
use slip_digest::reach::audit;
use slip_digest::{Detail, Options, ReadOnly};
use slip_model::Digest;
use slip_model::keys::RuleTable;

const ROOTS: [&str; 6] = ["equal", "differ", "demand", "indeterminate", "resolved", "rules"];

fn opts(rules: &RuleTable, reach_net: bool) -> Options<'_> {
    Options {
        rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        detail: Detail::All,
        names: true,
        rule_use: false,
        reach_net,
        owned_lists: false,
    }
}

fn scan(dir: &Path) -> Vec<String> {
    let rel = common::rel(dir);
    let mut out = Vec::new();
    if common::is_pending(dir) {
        return out;
    }
    for side in [Side::A, Side::B] {
        let res = common::with_side_tables(dir, side, |input| {
            let rules = RuleTable::empty();
            let rep = audit(input, &opts(&rules, false));
            let causes: BTreeMap<Digest, String> =
                rep.output.causes.iter().map(|(k, c)| (*k, format!("{c}"))).collect();
            let names: BTreeMap<&str, Digest> =
                rep.output.names.iter().map(|(k, n)| (n.as_str(), *k)).collect();
            rep.unreached
                .iter()
                .map(|u| {
                    let unit = u.unit_name.as_deref().unwrap_or("<no-unit>");
                    let cause = names.get(unit).and_then(|k| causes.get(k)).cloned().unwrap_or_default();
                    format!(
                        "{} {} {rel} ({side:?}) {} {:?} unit={unit:?} cause={cause:?}",
                        u.class.as_str(),
                        u.construct.as_str(),
                        u.place(),
                        u.kind
                    )
                })
                .collect::<Vec<_>>()
        });
        if let Ok(Some(v)) = common::skip_unparsed(res) {
            out.extend(v);
        }
    }
    out
}

#[test]
fn zz_nodes() {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in ROOTS {
        dirs.extend(common::dirs(root));
    }
    let threads = common::pool_size().unwrap();
    let results = common::pool_map(&dirs, threads, |d| scan(d));
    let mut all = Vec::new();
    for r in results {
        all.extend(r.unwrap_or_default());
    }
    all.sort();
    let path = std::env::var("ZZ_NODES_OUT").expect("ZZ_NODES_OUT");
    std::fs::write(path, all.join("\n") + "\n").unwrap();
}
