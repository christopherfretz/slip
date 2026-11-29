//! Reviewer probe (WP-172 FR1 re-check), not for commit: whole-`Output`
//! dumps with no existing list, for comparison between two trees.
mod common;
use common::Side;
use slip_digest::{Detail, Options, ReadOnly};
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

#[test]
fn zz_dump_outputs() {
    let out_dir = std::path::PathBuf::from(std::env::var("ZZ_OUT").expect("ZZ_OUT"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut dirs = Vec::new();
    for r in ["rules", "owned_lists", "equal"] {
        dirs.extend(common::dirs(r).into_iter().filter(|d| {
            let s = common::rel(d);
            !s.contains("zz_") && (s.contains("existing") || s.contains("instantiated") || s.contains("friend") || s.starts_with("owned_lists"))
        }));
    }
    let ruled = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    }])
    .unwrap();
    let empty = RuleTable::empty();
    let mut n = 0;
    for d in &dirs {
        for side in [Side::A, Side::B] {
            let r = common::with_side(d, side, |input| {
                let mut s = String::new();
                for rules in [&empty, &ruled] {
                    let o = slip_digest::digest(
                        input,
                        &Options {
                            rules,
                            read_only: ReadOnly::NO_FILE,
                            existing: &[],
                            existing_local: &[],
                            detail: Detail::All,
                            names: true,
                            rule_use: true,
                            owned_lists: false, // ZZ_HEAD
                        },
                    );
                    s.push_str(&format!("{o:?}\n").replace(", owned_lists: [], owned_unkeyed: 0", ""));
                }
                s
            });
            if let Ok(s) = r {
                let name = format!("{}-{side:?}.txt", common::rel(d).replace('/', "_"));
                std::fs::write(out_dir.join(name), s).unwrap();
                n += 1;
            }
        }
    }
    eprintln!("dumped {n} sides of {} dirs", dirs.len());
}
