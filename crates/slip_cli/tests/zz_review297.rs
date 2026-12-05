//! Review 297 probes (zz: local only).

mod common {
    #![allow(dead_code, reason = "shared drivers")]

    pub use crate::cli_common::work_root;

    #[path = "../../../slip_refactor/tests/common/migrate_driver.rs"]
    pub mod migrate_driver;
    #[path = "../../../slip_refactor/tests/common/verify_cli.rs"]
    pub mod verify_cli;
}
#[path = "common/mod.rs"]
mod cli_common;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

use wraps_driver::run_once;

const INLINE_V1: &[(&str, &str)] = &[
    (
        "a.h",
        "#pragma once\nnamespace legacy { inline namespace v1 {\ninline int s() { return 1; }\ninline int m() { return 2; }\n} }\n",
    ),
    ("a.cpp", "#include \"a.h\"\n"),
];

/// The 34 raw review probes pinned at `policy: stay legacy::v1::s() names no
/// entity` use the spelling `legacy::v1::s()`. Every other spelling of the same
/// function binds: the full name without a signature, and the elided name with
/// one. Only the full name with a signature names nothing.
#[test]
fn zz_policy_spellings_of_an_inline_member() {
    let mut out = Vec::new();
    for policy in
        ["stay legacy::v1::s()\n", "stay legacy::v1::s\n", "stay legacy::s()\n", "stay legacy::s\n"]
    {
        let r = run_once(&format!("zz297-spell-{}", out.len()), policy, INLINE_V1, None);
        out.push(format!(
            "{policy:?} -> fold_error={:?} refusals={:?}",
            r.fold_error, r.rendered_refusals
        ));
    }
    eprintln!("ZZSPELL\n{}", out.join("\n"));
    assert!(out[0].contains("names no entity"), "{out:#?}");
    assert!(!out[1].contains("names no entity"), "{out:#?}");
    assert!(!out[2].contains("names no entity"), "{out:#?}");
}
