//! zz probes of the independent review of WP-172 Stage 2 follow-ups round 4
//! (PR #70). Not for merge.
#![allow(clippy::all, clippy::pedantic, dead_code)]

use super::*;

fn zz_fx_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/zz_172s2fu4/fx")
}

fn passing(diffs: &[CoverageDiff], sp: &Item9Spaces) -> Vec<&'static str> {
    ITEM9_ALLOWED_DIFFERS_CODES
        .iter()
        .copied()
        .filter(|c| item9_code_semantics(c, diffs, sp).is_ok())
        .collect()
}

/// Q1a: the reviewer's own 33 x 14 matrix over the corpus, printed in full.
#[test]
fn zz_172s2fu4_matrix() {
    let dirs = common::dirs("rules");
    let mut bad = Vec::new();
    let mut n_pairs = 0;
    for (f, want) in ITEM9_FIXTURE_CODES {
        let d = dirs.iter().find(|d| common::rel(d) == format!("rules/existing/{f}")).unwrap();
        let (diffs, sp) = item9_fixture_coverage(d).unwrap();
        let pass = passing(&diffs, &sp);
        n_pairs += ITEM9_ALLOWED_DIFFERS_CODES.len();
        eprintln!("ZZM {f} [{want}] pass={pass:?}");
        if pass != vec![*want] {
            bad.push(format!("{f}: want [{want}], pass {pass:?}"));
        }
    }
    // Every `same` fixture of rules/existing: no code may pass on empty diffs.
    for d in dirs.iter().filter(|d| common::rel(d).starts_with("rules/existing/")) {
        let name = common::rel(d);
        let short = name.rsplit('/').next().unwrap().to_owned();
        if ITEM9_FIXTURE_CODES.iter().any(|(f, _)| *f == short) {
            continue;
        }
        let (diffs, sp) = item9_fixture_coverage(d).unwrap();
        let pass = passing(&diffs, &sp);
        if !diffs.is_empty() || !pass.is_empty() {
            bad.push(format!("{short}: same fixture, diffs {diffs:?} pass {pass:?}"));
        }
    }
    eprintln!("ZZM pairs {n_pairs}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Q1b/Q1c and Q4: content-flipped and new-shaped fixtures. Each `zz.txt`
/// says `want <code>|none|same` and `legit yes|no|any` (whether the hand
/// list must verify against an empty `expect.txt`).
#[test]
fn zz_172s2fu4_new_fixtures() {
    let mut rows = Vec::new();
    let mut bad = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(zz_fx_root())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    names.sort();
    let only = std::env::var("ZZ_ONLY").ok();
    for d in &names {
        let short = d.file_name().unwrap().to_string_lossy().into_owned();
        if only.as_deref().is_some_and(|o| !short.contains(o)) {
            continue;
        }
        let zz = std::fs::read_to_string(d.join("zz.txt")).unwrap();
        let want = zz.lines().find_map(|l| l.strip_prefix("want ")).unwrap().trim().to_owned();
        let legit = zz.lines().find_map(|l| l.strip_prefix("legit ")).unwrap().trim().to_owned();
        let verified = case(d);
        let cov = item9_fixture_coverage(d);
        let (diffs, pass) = match &cov {
            Ok((diffs, sp)) => (
                diffs.iter().map(|x| x.text.clone()).collect::<Vec<_>>(),
                passing(diffs, sp),
            ),
            Err(e) => (vec![format!("ERR {e}")], vec![]),
        };
        let vtxt = match &verified {
            Ok(()) => "verified".to_owned(),
            Err(e) => format!("NOT: {}", e.replace('\n', " | ")),
        };
        rows.push(format!("ZZF {short}\n   want={want} legit={legit}\n   case={vtxt}\n   diffs={diffs:?}\n   pass={pass:?}"));
        let ok_codes = match want.as_str() {
            "same" => diffs.is_empty() && pass.is_empty(),
            "any" => true,
            "none" => pass.is_empty(),
            w => pass == vec![w],
        };
        if !ok_codes {
            bad.push(format!("{short}: codes want {want}, pass {pass:?}, diffs {diffs:?}"));
        }
        if legit == "yes" && verified.is_err() {
            bad.push(format!("{short}: legit but {vtxt}"));
        }
    }
    for r in &rows {
        eprintln!("{r}");
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
