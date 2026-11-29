//! Inclusion directives of a translation unit (`kiln_pp::PpRecord::incs`),
//! extracted as a `Send + Sync` value without `Rc`s so the digest walk can
//! read them across threads (`spec/verify.md` §2.1, WP-180).

use crate::kiln::pp::{
    CondIx, CondKind, CondOutcome, IncContext, IncOutcome, PpRecord, RecordFlags,
};
use crate::kiln::source::{FileId, Loc, SourceManager};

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
    /// For an `Entered` instance: the `#` location of the first conditional
    /// directive in this instance whose group was skipped (`NotTaken` or
    /// `NotEvaluated`), in preprocessing order (`None` if none).
    pub first_skipped_cond: Option<Loc>,
    /// For an `Entered` instance: whether any `#define` in `PpRecord::defs`
    /// lies in this instance.
    pub has_defines: bool,
    /// For an `Entered` instance: whether a conditional directive in this
    /// instance with a skipped group read a macro defined in an earlier
    /// entered instance of the same file (a non-MI include guard).
    pub skipped_by_own_macro: bool,
}

/// The inclusion rows of a translation unit, extracted from [`PpRecord`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inclusions {
    /// The translation unit's main file, if entered.
    pub main_file: Option<FileId>,
    /// The `#` location of the first conditional directive in the main file
    /// whose group was skipped (`NotTaken` or `NotEvaluated`), if any.
    pub main_first_skipped_cond: Option<Loc>,
    /// Every inclusion directive in directive order (`PpRecord::incs`).
    pub rows: Vec<InclusionRow>,
    /// Whether `PpRecord::gaps()` carries `TRUNCATED` or `LOC_SPACE_EXHAUSTED`,
    /// meaning the inclusion table may have lost directives or locations.
    pub incomplete: bool,
}

impl Inclusions {
    /// Extracts the inclusion rows and per-instance skipped-group metadata of
    /// `record`, with `main_file` as the root file entered by the front end.
    /// Linear over `record.incs()`, `record.defs()`, and `record.conds()`.
    pub fn from_record(
        record: &PpRecord,
        sm: &SourceManager,
        main_file: Option<FileId>,
    ) -> Inclusions {
        let mut rows: Vec<InclusionRow> = record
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
                    first_skipped_cond: None,
                    has_defines: false,
                    skipped_by_own_macro: false,
                }
            })
            .collect();

        // Record where each `#define` occurred (`None`: main file, `Some(i)`:
        // entered inclusion `i`) so we can recognize non-MI include guards
        // whose macro was defined by an earlier instance of the same file.
        let mut def_origin: Vec<Option<(FileId, Option<u32>)>> =
            Vec::with_capacity(record.defs().len());
        for def in record.defs() {
            if !def.hash.is_valid() {
                def_origin.push(None);
                continue;
            }
            let origin = match record.inclusion_of(sm, def.hash) {
                IncContext::Main => main_file.map(|f| (f, None)),
                IncContext::Inclusion(ix) => {
                    let i = ix.index();
                    if let Some(r) = rows.get_mut(i) {
                        r.has_defines = true;
                        r.file.map(|f| (f, Some(i as u32)))
                    } else {
                        None
                    }
                }
                IncContext::Builtin | IncContext::Imported { .. } | IncContext::Unknown => None,
            };
            def_origin.push(origin);
        }

        let mut main_first_skipped_cond: Option<Loc> = None;
        for (c_idx, cond) in record.conds().iter().enumerate() {
            if !matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated) {
                continue;
            }
            match record.inclusion_of(sm, cond.hash) {
                IncContext::Main => {
                    main_first_skipped_cond.get_or_insert(cond.hash);
                }
                IncContext::Inclusion(ix) => {
                    let i = ix.index();
                    if let Some(r) = rows.get_mut(i) {
                        r.first_skipped_cond.get_or_insert(cond.hash);
                        if !r.skipped_by_own_macro
                            && let Some(file) = r.file
                            && cond_read_earlier_self(
                                record,
                                &def_origin,
                                CondIx::from_index(c_idx),
                                file,
                                i as u32,
                            )
                        {
                            r.skipped_by_own_macro = true;
                        }
                    }
                }
                IncContext::Builtin | IncContext::Imported { .. } | IncContext::Unknown => {}
            }
        }

        let gaps = record.gaps();
        let incomplete = gaps.contains(RecordFlags::TRUNCATED)
            || gaps.contains(RecordFlags::LOC_SPACE_EXHAUSTED);
        Inclusions { main_file, main_first_skipped_cond, rows, incomplete }
    }
}

/// Whether skipped conditional directive `c` (or, for `#else` / `NotEvaluated`,
/// an evaluated earlier branch of the same conditional) read a macro defined
/// in an earlier entered instance of `file`.
fn cond_read_earlier_self(
    record: &PpRecord,
    def_origin: &[Option<(FileId, Option<u32>)>],
    c: CondIx,
    file: FileId,
    inst: u32,
) -> bool {
    let reads_earlier = |ix: CondIx| -> bool {
        record.reads(ix).iter().any(|r| {
            r.def()
                .and_then(|d| def_origin.get(d.index()).copied().flatten())
                .is_some_and(|(df, d_inst)| df == file && d_inst.is_none_or(|j| j < inst))
        })
    };
    if reads_earlier(c) {
        return true;
    }
    let cond = record.cond(c);
    if cond.kind() == CondKind::Else || cond.outcome() == CondOutcome::NotEvaluated {
        let mut cur = cond.opener();
        let limit = record.conds().len();
        for _ in 0..limit {
            let Some(step) = cur else { break };
            if step == c {
                break;
            }
            if reads_earlier(step) {
                return true;
            }
            cur = record.cond(step).next();
        }
    }
    false
}
