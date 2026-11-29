//! Inclusion directives of a translation unit (`kiln_pp::PpRecord::incs`),
//! extracted as a `Send + Sync` value without `Rc`s so the digest walk can
//! read them across threads (`spec/verify.md` §2.1, WP-180).

use crate::kiln::pp::{
    CondIx, CondKind, CondOutcome, IncContext, IncKind, IncOutcome, PpRecord, RecordFlags,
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

/// One skipped conditional group (`NotTaken` or `NotEvaluated`) inside an
/// entered instance or the main file (`spec/verify.md` §2.1, WP-180).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedCond {
    /// The `#` location of the skipped conditional directive.
    pub hash: Loc,
    /// Whether this skipped conditional (or an earlier branch of the same
    /// conditional) read a macro defined in an earlier entered instance of
    /// the same file (a non-MI include guard).
    pub reads_earlier_self: bool,
    /// Distinct defining `FileId`s of macro definitions read by this skipped
    /// conditional or an earlier branch of the same conditional.
    pub read_def_files: Vec<FileId>,
}

/// A skipped conditional group whose [`IncContext`] was
/// `IncContext::Imported { image }` (WP-180 fix round 2, MF2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedSkippedCond {
    /// The `#` location of the skipped conditional directive.
    pub hash: Loc,
    /// The buffer holding `hash`, if resolved from the source manager or
    /// imported image.
    pub file: Option<FileId>,
    /// The location of the import directive that brought in the image
    /// (`ImageUnit::at`).
    pub import_at: Loc,
    /// Distinct defining `FileId`s of macro definitions read by this skipped
    /// conditional or an earlier branch of the same conditional.
    pub read_def_files: Vec<FileId>,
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
    /// Whether this directive was a C++20 header-unit `import`
    /// (`IncKind::HeaderImport`, WP-180 fix round 2, MF2).
    pub is_header_import: bool,
    /// The header name with delimiters as written after expansion.
    pub written: Box<str>,
    /// For an instance (`Entered` or replayed `Imported`): every conditional
    /// directive in this instance whose group was skipped (`NotTaken` or
    /// `NotEvaluated`), in preprocessing order.
    pub skipped_conds: Vec<SkippedCond>,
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
    /// Every conditional directive in the main file whose group was skipped
    /// (`NotTaken` or `NotEvaluated`), in preprocessing order.
    pub main_skipped_conds: Vec<SkippedCond>,
    /// Every skipped conditional directive whose include context was
    /// `IncContext::Imported { image }` (WP-180 fix round 2, MF2).
    pub imported_skipped_conds: Vec<ImportedSkippedCond>,
    /// Every inclusion directive in directive order (`PpRecord::incs`).
    pub rows: Vec<InclusionRow>,
    /// Whether `PpRecord::gaps()` carries `TRUNCATED` or `LOC_SPACE_EXHAUSTED`,
    /// meaning the inclusion table may have lost directives or locations.
    pub incomplete: bool,
}

/// Where a recorded `#define` was written (`Inclusions::from_record`).
#[derive(Clone, Copy)]
enum DefOrigin {
    /// Main file (always entered before any inclusion row).
    Main(FileId),
    /// Entered or replayed inclusion row `u32` of `FileId`.
    Inclusion(FileId, u32),
    /// An imported module image file.
    Imported(FileId),
}

impl DefOrigin {
    fn file(self) -> FileId {
        match self {
            DefOrigin::Main(f) | DefOrigin::Inclusion(f, _) | DefOrigin::Imported(f) => f,
        }
    }

    fn is_earlier_self(self, file: FileId, inst: u32) -> bool {
        match self {
            DefOrigin::Main(df) => df == file,
            DefOrigin::Inclusion(df, j) => df == file && j < inst,
            DefOrigin::Imported(_) => false,
        }
    }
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
                    is_header_import: inc.kind == IncKind::HeaderImport,
                    written: inc.written.clone(),
                    skipped_conds: Vec::new(),
                    skipped_by_own_macro: false,
                }
            })
            .collect();

        let def_origin = collect_def_origins(record, sm, main_file, &rows);

        let mut main_skipped_conds: Vec<SkippedCond> = Vec::new();
        let mut imported_skipped_conds: Vec<ImportedSkippedCond> = Vec::new();
        for (c_idx, cond) in record.conds().iter().enumerate() {
            if !matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated) {
                continue;
            }
            let c = CondIx::from_index(c_idx);
            match record.inclusion_of(sm, cond.hash) {
                IncContext::Main => {
                    let (_, read_def_files) = cond_reads_info(record, &def_origin, c, None);
                    main_skipped_conds.push(SkippedCond {
                        hash: cond.hash,
                        reads_earlier_self: false,
                        read_def_files,
                    });
                }
                IncContext::Inclusion(ix) => {
                    let i = ix.index();
                    if let Some(r) = rows.get_mut(i) {
                        let self_ctx = r.file.map(|f| (f, i as u32));
                        let (reads_earlier_self, read_def_files) =
                            cond_reads_info(record, &def_origin, c, self_ctx);
                        if reads_earlier_self {
                            r.skipped_by_own_macro = true;
                        }
                        r.skipped_conds.push(SkippedCond {
                            hash: cond.hash,
                            reads_earlier_self,
                            read_def_files,
                        });
                    }
                }
                IncContext::Imported { image } => {
                    let (_, read_def_files) = cond_reads_info(record, &def_origin, c, None);
                    let img = record.images().get(image as usize);
                    let file = sm
                        .offset_of(sm.expansion_loc(cond.hash))
                        .map(|(f, _)| f)
                        .or_else(|| img.and_then(|im| im.files.first().copied()));
                    let import_at = img.map_or(Loc::INVALID, |im| im.at);
                    imported_skipped_conds.push(ImportedSkippedCond {
                        hash: cond.hash,
                        file,
                        import_at,
                        read_def_files,
                    });
                }
                IncContext::Builtin | IncContext::Unknown => {}
            }
        }

        let gaps = record.gaps();
        let incomplete = gaps.contains(RecordFlags::TRUNCATED)
            || gaps.contains(RecordFlags::LOC_SPACE_EXHAUSTED);
        Inclusions { main_file, main_skipped_conds, imported_skipped_conds, rows, incomplete }
    }
}

/// Records where each `#define` in `record.defs()` occurred so skipped
/// conditionals can identify both non-MI include guards (earlier instance of
/// the same file) and macros defined in non-read-only files (WP-180 WA1–WA3).
fn collect_def_origins(
    record: &PpRecord,
    sm: &SourceManager,
    main_file: Option<FileId>,
    rows: &[InclusionRow],
) -> Vec<Option<DefOrigin>> {
    let mut def_origin: Vec<Option<DefOrigin>> = Vec::with_capacity(record.defs().len());
    for def in record.defs() {
        if !def.hash.is_valid() {
            def_origin.push(None);
            continue;
        }
        let origin = match record.inclusion_of(sm, def.hash) {
            IncContext::Main => main_file.map(DefOrigin::Main),
            IncContext::Inclusion(ix) => {
                let i = ix.index();
                rows.get(i).and_then(|r| r.file).map(|f| DefOrigin::Inclusion(f, i as u32))
            }
            IncContext::Imported { image } => sm
                .offset_of(sm.expansion_loc(def.hash))
                .map(|(f, _)| DefOrigin::Imported(f))
                .or_else(|| {
                    record
                        .images()
                        .get(image as usize)
                        .and_then(|im| im.files.first().copied())
                        .map(DefOrigin::Imported)
                }),
            IncContext::Builtin | IncContext::Unknown => None,
        };
        def_origin.push(origin);
    }
    def_origin
}

/// Collects the defining `FileId`s read by skipped conditional `c` (and any
/// earlier branch of the same conditional), plus whether any read hit a macro
/// defined in an earlier entered instance of `self_ctx`'s file.
fn cond_reads_info(
    record: &PpRecord,
    def_origin: &[Option<DefOrigin>],
    c: CondIx,
    self_ctx: Option<(FileId, u32)>,
) -> (bool, Vec<FileId>) {
    let mut reads_earlier_self = false;
    let mut read_def_files: Vec<FileId> = Vec::new();
    let mut visit = |ix: CondIx| {
        for r in record.reads(ix) {
            if let Some(origin) = r.def().and_then(|d| def_origin.get(d.index()).copied().flatten())
            {
                let df = origin.file();
                if !read_def_files.contains(&df) {
                    read_def_files.push(df);
                }
                if let Some((file, inst)) = self_ctx
                    && origin.is_earlier_self(file, inst)
                {
                    reads_earlier_self = true;
                }
            }
        }
    };
    visit(c);
    let cond = record.cond(c);
    if cond.kind() == CondKind::Else
        || cond.outcome() == CondOutcome::NotEvaluated
        || cond.opener().is_some_and(|o| o != c)
    {
        let mut cur = cond.opener();
        let limit = record.conds().len();
        for _ in 0..limit {
            let Some(step) = cur else { break };
            if step == c {
                break;
            }
            visit(step);
            cur = record.cond(step).next();
        }
    }
    (reads_earlier_self, read_def_files)
}
