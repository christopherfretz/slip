//! Inclusion directives of a translation unit (`kiln_pp::PpRecord::incs`),
//! extracted as a `Send + Sync` value without `Rc`s so the digest walk can
//! read them across threads (`spec/verify.md` §2.1, WP-180).

use crate::kiln::pp::{IncOutcome, PpRecord, RecordFlags};
use crate::kiln::source::{FileId, Loc};

/// What became of an inclusion directive, as the ownership walk reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InclusionOutcome {
    /// The file was entered; `base` is byte 0 of this inclusion's range.
    Entered { base: Loc },
    /// Skipped by `#pragma once` or an earlier `#import`.
    SkippedOnce,
    /// Skipped by Kiln's recognized include guard macro.
    SkippedGuard,
    /// A header-unit import (from a module file or an earlier import).
    Imported,
    /// The include depth limit was hit earlier and the file was already
    /// entered (clang's include-cycle cut).
    AfterDepthLimit,
    /// Any other outcome (`NotFound`, `DepthLimit`, `Malformed`, `Embedded`):
    /// no C++ file inclusion to follow.
    Other,
}

impl InclusionOutcome {
    /// Whether this outcome is a skipped inclusion (the directive did not
    /// enter a new range of its own, yet names a file whose declarations
    /// belong to the includer's compilation).
    pub fn is_skipped(self) -> bool {
        matches!(
            self,
            InclusionOutcome::SkippedOnce
                | InclusionOutcome::SkippedGuard
                | InclusionOutcome::Imported
                | InclusionOutcome::AfterDepthLimit
        )
    }
}

/// One inclusion directive from Kiln's preprocessing record (`PpRecord::incs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InclusionRow {
    /// The directive's `#` (or first token of a header-unit import), in the
    /// includer's location range.
    pub hash: Loc,
    /// The file resolved by header search, if any.
    pub file: Option<FileId>,
    /// The entered inclusion holding this directive (`None`: main file or
    /// `<built-in>` predefines).
    pub parent: Option<u32>,
    /// What became of the directive.
    pub outcome: InclusionOutcome,
    /// The header name with delimiters as written after expansion.
    pub written: Box<str>,
}

/// The inclusion rows of a translation unit, extracted from [`PpRecord`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inclusions {
    /// The translation unit's main file, if entered.
    pub main_file: Option<FileId>,
    /// Every inclusion directive in directive order (`PpRecord::incs`).
    pub rows: Vec<InclusionRow>,
    /// Whether `PpRecord::gaps()` carries `TRUNCATED` or `LOC_SPACE_EXHAUSTED`,
    /// meaning the inclusion table may have lost directives or locations.
    pub incomplete: bool,
}

impl Inclusions {
    /// Extracts the inclusion rows of `record`, with `main_file` as the root
    /// file entered by the front end. One linear pass over `record.incs()`.
    pub fn from_record(record: &PpRecord, main_file: Option<FileId>) -> Inclusions {
        let rows = record
            .incs()
            .iter()
            .map(|inc| {
                let outcome = match inc.outcome {
                    IncOutcome::Entered { base } => InclusionOutcome::Entered { base },
                    IncOutcome::SkippedOnce => InclusionOutcome::SkippedOnce,
                    IncOutcome::SkippedGuard { .. } => InclusionOutcome::SkippedGuard,
                    IncOutcome::Imported => InclusionOutcome::Imported,
                    IncOutcome::AfterDepthLimit => InclusionOutcome::AfterDepthLimit,
                    IncOutcome::NotFound
                    | IncOutcome::DepthLimit
                    | IncOutcome::Malformed
                    | IncOutcome::Embedded => InclusionOutcome::Other,
                };
                InclusionRow {
                    hash: inc.hash,
                    file: inc.file,
                    parent: inc.parent().map(|p| p.index() as u32),
                    outcome,
                    written: inc.written.clone(),
                }
            })
            .collect();
        let gaps = record.gaps();
        let incomplete = gaps.contains(RecordFlags::TRUNCATED)
            || gaps.contains(RecordFlags::LOC_SPACE_EXHAUSTED);
        Inclusions { main_file, rows, incomplete }
    }
}
