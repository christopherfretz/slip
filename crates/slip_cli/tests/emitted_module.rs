//! The module that compares what compilers emit
//! (`spec/landed/migrate/WP-713.md`), on images that no run of the command
//! makes: they are written by hand, wrong on purpose or right for one compiler
//! only, or they hand it lists and rows that a run does not. So these tests
//! exercise the module and not the `slip` command, and what the command does
//! with a right program is in `migrate_run/emitted_*.rs`.
//!
//! The module is included by its files. That runs its own unit tests here a
//! second time, which start no compiler.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "../src/emitted/mod.rs"]
#[allow(dead_code, unused_imports, reason = "a migration uses more of the module than these tests")]
mod emitted;

#[path = "emitted_module/asked.rs"]
mod asked;
#[path = "emitted_module/compared.rs"]
mod compared;
#[path = "emitted_module/judged.rs"]
mod judged;
#[path = "emitted_module/printed.rs"]
mod printed;
#[path = "emitted_module/zz_review_wp941.rs"]
mod zz_review_wp941;

use std::collections::BTreeSet;

// `emitted` asks for it by this path.
use slip_cli::image;
use slip_model::Digest;
use slip_model::migrate::symbols::{Owners, SymbolRole, SymbolRow};

use emitted::{Answer, Sides};

/// Rows of one entity for each pair of symbols, before and now.
/// A side with an empty name has no row.
fn rows(pairs: &[(&str, &str)]) -> Sides {
    let of = |side: fn(&(&str, &str)) -> String| {
        let row = |(n, pair)| SymbolRow {
            key: Digest([n; 32]),
            role: SymbolRole::Declaration,
            symbol: side(pair).into(),
        };
        (1..).zip(pairs).filter(|(_, pair)| !side(pair).is_empty()).map(row).collect()
    };
    let [source, image] = [of(|pair| pair.0.to_owned()), of(|pair| pair.1.to_owned())];
    let (texts, gaps) = (BTreeSet::default(), BTreeSet::default());
    let arguments = emitted::Arguments::new();
    Sides { source, image, owners: Owners::default(), texts, gaps, arguments }
}

/// Why an answer is a refusal.
fn why(answer: &Answer) -> &str {
    match answer {
        Answer::Refused { why, .. } => why,
        other => panic!("{other:?}"),
    }
}
