//! Review 287 probe: re-measure the 18 removed K7 derived hosts at the head
//! pin, and compare each removed host's causes with its representative's.

#![allow(clippy::too_many_lines, dead_code, unused_imports, reason = "review probe")]

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;
#[path = "zz_review287/cross_main.rs"]
mod cross_main;

use std::{collections::BTreeMap, fmt::Write as _};

use cases::{Case, Nope};
use head231r::pair;

const REMOVED: &[(&str, &str)] = &[
    ("ExplicitSpecClassOut", "NtOutClass"),
    ("ExplicitSpecHost", "NonTemplateHost"),
    ("ExplicitSpecVar", "NonTemplateVar"),
    ("ExplicitSpecVarOut", "NtOutVar"),
    ("NestedPartialClassOut", "OutOfClass"),
    ("NestedPartialVar", "MemberVar"),
    ("NtInNt", "NonTemplateHost"),
    ("NtInNtClassOut", "NtOutClass"),
    ("NtInNtVar", "NonTemplateVar"),
    ("NtInNtVarOut", "NtOutVar"),
    ("NtInTmpl", "MemberClass"),
    ("NtInTmplClassOut", "OutOfClass"),
    ("NtInTmplVar", "MemberVar"),
    ("NtInTmplVarOut", "MemberVarOut"),
    ("TmplInNt", "MemberClass"),
    ("TmplInNtClassOut", "OutOfClass"),
    ("TmplInNtVar", "MemberVar"),
    ("TmplInNtVarOut", "MemberVarOut"),
];

fn host_of(name: &str) -> &str {
    name.split('-').next().unwrap()
}

/// Cause signature with the host-specific spelling of unit names removed.
fn signature(p: &head231r::Pair) -> String {
    let norm = |v: &Vec<(String, slip_digest::Cause)>| {
        let mut out: Vec<String> = v
            .iter()
            .map(|(n, c)| {
                let n = n
                    .replace("Outer::", "")
                    .replace("Outer<int>::", "")
                    .replace("Outer<O>::", "");
                format!("{n} {c:?}")
            })
            .collect();
        out.sort();
        out.join("; ")
    };
    format!(
        "{:?} rows={} misses={} | pre: {} | post: {}",
        p.verdict,
        p.facts.x_rows,
        p.facts.misses,
        norm(&p.pre_causes),
        norm(&p.post_causes)
    )
}

#[test]
fn zz_review287_removed_hosts_against_representatives() {
    let wanted: std::collections::BTreeSet<&str> =
        REMOVED.iter().flat_map(|&(a, b)| [a, b]).collect();
    let mut sig: BTreeMap<String, (String, (slip_model::verdict::VerdictKind, usize, usize), String)> =
        BTreeMap::new();
    for (name, body, expected) in cross_main::cells() {
        let host = host_of(&name);
        if !wanted.contains(host) {
            continue;
        }
        // Representatives from the original cross: only Plain and FnPtr.
        if !(name.contains("-Plain-") || name.contains("-FnPtr-")) {
            continue;
        }
        let p = pair(&Case::new(&name, "", Nope::Accepts, &body));
        let got = (p.verdict, p.facts.x_rows, p.facts.misses);
        sig.insert(name.clone(), (signature(&p), expected, body.clone()));
        assert_eq!(got, expected, "{name}");
    }
    let mut report = String::new();
    let mut differ = 0;
    for &(removed, rep) in REMOVED {
        for (name, (s, _, _)) in sig.range(format!("{removed}-")..format!("{removed}.")) {
            if host_of(name) != removed {
                continue;
            }
            let rep_name = format!("{rep}{}", &name[removed.len()..]);
            let (rs, _, _) = &sig[&rep_name];
            if s != rs {
                differ += 1;
                writeln!(report, "DIFF {name}\n  removed: {s}\n  rep {rep_name}: {rs}").unwrap();
            }
        }
    }
    let out = std::env::var("ZZ_REVIEW287_OUT").unwrap_or_else(|_| "zz_review287.txt".into());
    std::fs::write(&out, format!("differ={differ}\n{report}")).unwrap();
    eprintln!("differ={differ}");
}
