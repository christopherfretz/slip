//! Reviewer probe (WP-172 review), not for commit: lists formed over every
//! fixture root, every file owned, validated, round-tripped, deterministic.
mod common;
use common::Side;
use slip_digest::{Detail, Input, Options, Output, ReadOnly};
use slip_model::keys::RuleTable;
use slip_model::owned_lists::{decode, encode};

fn walk(input: &Input<'_>, lists: bool) -> Output {
    let rules = RuleTable::empty();
    slip_digest::digest(
        input,
        &Options {
            rules: &rules,
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            detail: Detail::None,
            names: false,
            rule_use: false,
            owned_lists: lists,
        },
    )
}

#[test]
fn zz_every_root_lists_valid() {
    let roots = ["equal", "differ", "demand", "indeterminate", "resolved", "rules", "emitted", "rule_use", "own_lists"];
    let mut dirs = Vec::new();
    for r in roots {
        dirs.extend(common::dirs(r));
    }
    let threads = common::pool_size().unwrap();
    let results = common::pool_map(&dirs, threads, |d| {
        let mut out = Vec::new();
        for side in [Side::A, Side::B] {
            let r = common::with_side(d, side, |input| {
                let sp = |f| {
                    let p = (input.subject_path)(f);
                    if p.is_empty() || p.starts_with(b"<") { p } else { [b"/r/".as_slice(), &p].concat() }
                };
                let input2 = Input { ast: input.ast, sm: input.sm, subject_path: &sp };
                let a = walk(&input2, true);
                let b = walk(&input2, true);
                let plain = walk(&input2, false);
                let mut msgs = Vec::new();
                if a.owned_lists != b.owned_lists {
                    msgs.push("nondeterministic lists".to_owned());
                }
                let stripped = Output { owned_lists: Vec::new(), owned_unkeyed: 0, ..a.clone() };
                if stripped != plain {
                    msgs.push("not inert".to_owned());
                }
                for l in &a.owned_lists {
                    if let Err(e) = l.validate() {
                        msgs.push(format!("invalid {}: {e}", String::from_utf8_lossy(&l.file)));
                        continue;
                    }
                    match decode(&encode(l)) {
                        Ok(x) if x == *l => {}
                        _ => msgs.push("roundtrip".to_owned()),
                    }
                }
                if a.owned_unkeyed > 0 {
                    msgs.push(format!("unkeyed {}", a.owned_unkeyed));
                }
                msgs
            });
            match r {
                Ok(m) => out.extend(m.into_iter().map(|m| format!("{side:?}: {m}"))),
                Err(e) => out.push(format!("{side:?}: side error {}", e.lines().next().unwrap_or(""))),
            }
        }
        out
    });
    let mut bad = 0;
    let mut unkeyed = Vec::new();
    for (d, r) in dirs.iter().zip(results) {
        match r {
            Ok(m) => {
                for x in m {
                    if x.contains("side error") {
                        continue;
                    }
                    if x.contains("unkeyed") {
                        unkeyed.push(format!("{}: {x}", common::rel(d)));
                    } else {
                        bad += 1;
                        eprintln!("BAD {}: {x}", common::rel(d));
                    }
                }
            }
            Err(p) => {
                bad += 1;
                eprintln!("PANIC {}: {p}", common::rel(d));
            }
        }
    }
    for u in &unkeyed {
        eprintln!("UNKEYED {u}");
    }
    eprintln!("dirs={} bad={bad} unkeyed_dirs={}", dirs.len(), unkeyed.len());
    assert_eq!(bad, 0);
}
