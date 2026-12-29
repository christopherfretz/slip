//! Written diagnostic sites, with identities from the very buffers Kiln read.
//! No display paths, presumed positions or message text enter attribution.

use kiln_diag::{DiagRecord, NoteKind, PrimaryRange, Subject, SubjectRole, TokenSite};
use slip_model::keys::KeyKind;
use slip_model::{Digest, FileRef, MigrationDiagnostic};

use super::DiagnosticInputs;
mod expansion;
pub(super) use expansion::Expansions;

/// Which diagnostic data the caller needs for the last parse.
#[derive(Debug)]
pub enum Capture {
    /// The original migration judge's primary and ambiguity notes.
    Points(Vec<MigrationDiagnostic>),
    /// All errors for the site ladder, including errors without a location.
    Ladder(UnitEvidence),
}

impl Capture {
    /// Discard a provisional parse before trying a more complete overlay.
    pub fn clear(&mut self) {
        match self {
            Self::Points(points) => points.clear(),
            Self::Ladder(unit) => *unit = UnitEvidence::default(),
        }
    }
}

/// A reader with errors. A stopped reader supplies refutations only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnitEvidence {
    pub cut_short: bool,
    pub diagnostics: Vec<Diagnostic>,
    /// On a completed ladder parse with errors, the first opening of each
    /// named namespace in the image. A stopped parse has no such evidence.
    pub openings: std::collections::BTreeMap<String, (Vec<u8>, u64)>,
    /// On a completed ladder parse with errors, the declarations at a place that
    /// one of its errors names, where one scope declares a name more than once.
    pub declared: Vec<Declared>,
}

/// One declaration of the image, with the key of its entity there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Declared {
    /// Where its name is written, and where the expansion that wrote it is.
    /// The two are one outside a macro.
    pub written: (Vec<u8>, u64),
    pub expanded: (Vec<u8>, u64),
    /// Under no rule: two declarations of one key are one entity to the front end.
    pub key: Digest,
    pub kind: KeyKind,
    pub name: String,
    /// The same declaration before the edits. None if no parse of the source
    /// was asked, or it does not say.
    pub source: Option<Ruled>,
}

/// A declaration of the source under the rule of the move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ruled {
    /// Its unit there.
    pub unit: Digest,
    /// The key that the rule gives it. An entity that does not move keeps its own.
    pub key: Digest,
}

/// One error, with the written sites that Kiln supplies in its record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The front end's name of the error; empty if it gives none.
    pub id: String,
    pub message: String,
    pub sites: Vec<Site>,
}

/// A physical post-image place. A point has equal endpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub file: FileRef,
    pub lo: u32,
    pub hi: u32,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Subject,
    Declaration,
    Caret,
    Frame,
    Range,
    Note,
    Expansion,
    StringizedToken,
}

impl UnitEvidence {
    pub(super) fn collect(
        &mut self,
        total: u32,
        diagnostics: &[DiagRecord],
        inputs: &[FileRef],
        source: Option<&DiagnosticInputs>,
    ) {
        // File ids are local to a SourceManager. Retain each error even
        // when the report includes errors from other engines, but never
        // join their locations to a possibly unrelated buffer.
        let source = source.filter(|s| s.errors == total);
        for record in diagnostics.iter().flat_map(|head| std::iter::once(head).chain(&head.notes)) {
            if !record.counts_as_error {
                continue;
            }
            let sites = source.map_or_else(Vec::new, |source| source.sites(record, inputs));
            let id = record.id.map_or_else(String::new, |id| id.name().to_owned());
            self.diagnostics.push(Diagnostic { id, message: record.message.clone(), sites });
        }
    }
}

impl DiagnosticInputs {
    fn sites(&self, record: &DiagRecord, inputs: &[FileRef]) -> Vec<Site> {
        let mut sites = Vec::new();
        let mut record_site = |kind, begin: &TokenSite, end: Option<&TokenSite>| {
            let Some(loc) = begin.spelled_at() else { return };
            let Some((index, path)) = self.by_buffer.get(&loc.file) else { return };
            let file = &inputs[*index];
            if loc.path != *path || u64::from(loc.offset) >= file.size {
                return;
            }
            // A macro span can cross buffers. Keep the exact spelling
            // point, never manufacture a range between unrelated tokens.
            let hi = end
                .and_then(TokenSite::spelled_at)
                .filter(|p| {
                    p.file == loc.file
                        && p.path == *path
                        && p.offset >= loc.offset
                        && u64::from(p.offset) <= file.size
                })
                .map_or(loc.offset, |p| p.offset);
            sites.push(Site { file: file.clone(), lo: loc.offset, hi, kind });
        };
        if let Subject::Sites(subjects) = &record.subject {
            for subject in subjects {
                let kind = if subject.role == SubjectRole::Declaration {
                    Kind::Declaration
                } else {
                    Kind::Subject
                };
                record_site(kind, &subject.begin, Some(&subject.end));
            }
        }
        record_site(Kind::Caret, &record.caret, None);
        for frame in &record.instantiation {
            record_site(Kind::Frame, &frame.poi, None);
        }
        if let PrimaryRange::Range { begin, end } = &record.range {
            record_site(Kind::Range, begin, Some(end));
        }
        for note in &record.notes {
            match note.note_kind {
                Some(NoteKind::Candidate | NoteKind::PreviousDefinition) => {
                    record_site(Kind::Declaration, &note.caret, None);
                }
                Some(NoteKind::UsedHere | NoteKind::InCallTo) => {
                    record_site(Kind::Note, &note.caret, None);
                }
                _ => {}
            }
        }
        if let Some(at) = expansion::invocation(&record.caret)
            && let Some((index, path)) = self.by_buffer.get(&at.file)
            && at.path == *path
        {
            self.expansions.append(record, at, &inputs[*index], &mut sites);
        }
        sites
    }
}

/// Kiln's first opening, in translation-unit order. This is proposal
/// information only. Every reader still judges the resulting image.
pub fn namespace_openings(
    unit: &crate::Unit<'_>,
) -> std::collections::BTreeMap<String, (Vec<u8>, u64)> {
    use crate::kiln::ast::{decl::DeclKind, types::TypeNames};
    use crate::ranges::unit_order;
    let ast = unit.ast();
    let sm = unit.sm();
    let mut first = std::collections::BTreeMap::new();
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.kind() != DeclKind::Namespace || node.name().is_empty() {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else {
            continue;
        };
        let mut name = String::new();
        ast.write_decl_name(d, true, &mut name);
        let start = ext.full.lo;
        first
            .entry(name)
            .and_modify(|old| {
                if unit_order(sm, start, *old).is_lt() {
                    *old = start;
                }
            })
            .or_insert(start);
    }
    first
        .into_iter()
        .filter_map(|(name, start)| {
            let pos = if start.is_macro() { sm.expansion_span(start).lo } else { start };
            let (file, offset) = sm.offset_of(pos)?;
            let path = unit.real_path(file)?;
            Some((name, (path.to_vec(), u64::from(offset))))
        })
        .collect()
}
