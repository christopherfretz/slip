//! Per-reader opening membership for a rejected using-directive.
use super::{BTreeMap, DeclId, DeclKind, Digest, FileId, Unit};
use slip_kiln::kiln::ast::decl::NamespaceData;
use slip_kiln::kiln::directive_witnesses::{
    UsingDirectiveOpeningError, UsingDirectiveOpeningIndex,
};
use std::collections::BTreeSet;

pub(super) fn write(
    e: &mut slip_model::wire::Encoder,
    unit: &Unit<'_>,
    ns: &mut super::super::NsCache<'_>,
    ownership: &slip_model::transform::Ownership,
    path_of: &dyn Fn(FileId) -> Vec<u8>,
    members: &BTreeMap<DeclId, BTreeSet<Digest>>,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut index = None;
    let mut rows = BTreeSet::new();
    for (d, terminal) in super::super::requalify::udir::directive_targets(unit) {
        let Some(target) = ast.using_target(d) else { continue };
        if !ns.info_of_ns(ast, target).under_from {
            continue;
        }
        let Some(extent) = ast.decl_extents.get(d) else { continue };
        let start = extent.full.lo;
        let begin = if start.is_macro() { sm.expansion_span(start).lo } else { start };
        let Some((file, lo)) = sm.offset_of(begin) else { continue };
        let path = path_of(file);
        if !ownership.is_owned(&path) {
            continue;
        }
        let Some((_, after)) = unit.token_end(begin).and_then(|end| sm.offset_of(end)) else {
            continue;
        };
        let end = extent.semi().map_or(extent.full.hi, |s| s.lo);
        let hi = if end.is_macro() { sm.expansion_span(end).hi } else { end };
        let hi =
            sm.offset_of(hi).filter(|&(f, o)| f == file && o > lo).map_or(after, |(_, o)| o + 1);
        let mut skip = scope(ast.decls.get(d).ctx().map(|c| ast.decls.get(c).kind()));
        let mut inline = Vec::new();
        let keys = match unit.pp_record().map(|pp| {
            index
                .get_or_insert_with(|| UsingDirectiveOpeningIndex::new(ast, sm, pp))
                .query(terminal)
        }) {
            Some(Ok(site)) => {
                if !site.aliases.is_empty() {
                    skip = "namespace_alias";
                }
                for part in site.qualifier.iter().chain([&site.nominated]) {
                    inline.push(
                        ast.decls
                            .namespace(ast.first(part.namespace))
                            .is_some_and(NamespaceData::is_inline),
                    );
                }
                Some(
                    site.nominated
                        .openings
                        .iter()
                        .flat_map(|o| {
                            members.get(&o.definition.decl).into_iter().flatten().copied()
                        })
                        .collect::<BTreeSet<_>>(),
                )
            }
            Some(Err(UsingDirectiveOpeningError::MacroSpelling)) => {
                // Kiln currently returns MacroSpelling for both a macro
                // using token and a macro nominee. Diagnostics can name the
                // spelling in the definition, independently of expansion.
                let written = sm.spelling_loc(ast.written_refs.get(terminal).range.lo);
                if let Some((file, spelling_lo)) = sm.offset_of(written)
                    && let Some((end, hi)) = unit.token_end(written).and_then(|p| sm.offset_of(p))
                    && file == end
                {
                    rows.insert((
                        path_of(file),
                        spelling_lo,
                        hi,
                        hi,
                        "uneditable",
                        Vec::new(),
                        None,
                        Some((path.clone(), lo)),
                        None,
                    ));
                }
                skip = "uneditable";
                None
            }
            _ => {
                skip = "opening_unknown";
                None
            }
        };
        let anchor = file_anchor(unit, d, file, lo, after);
        rows.insert((path, lo, hi, after, skip, inline, keys, None, anchor));
    }
    e.count(rows.len());
    for (file, lo, hi, after, skip, inline, keys, expansion, anchor) in rows {
        e.bytes(&file).uv(lo.into()).uv(hi.into()).uv(after.into()).str(skip).count(inline.len());
        for flag in inline {
            e.bool(flag);
        }
        e.bool(expansion.is_some());
        if let Some((path, at)) = expansion {
            e.bytes(&path).uv(at.into());
        }
        write_anchor(e, anchor);
        e.bool(keys.is_some());
        if let Some(keys) = keys {
            e.count(keys.len());
            for key in keys {
                e.digest(&key);
            }
        }
    }
}

// This is the private .written scratch stream. The same executable writes
// and folds it once per migrate pass. It is never part of a survey shard.
fn write_anchor(e: &mut slip_model::wire::Encoder, anchor: Option<(u32, u32)>) {
    e.bool(anchor.is_some());
    if let Some((start, end)) = anchor {
        e.uv(start.into()).uv(end.into());
    }
}

// Use the opening that lexically contains this occurrence, not the
// canonical namespace's first declaration, which can be in another file.
fn file_anchor(
    unit: &Unit<'_>,
    directive: DeclId,
    file: FileId,
    lo: u32,
    after: u32,
) -> Option<(u32, u32)> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut parent = ast.decls.lexical_ctx(directive)?;
    if parent == ast.tu {
        return Some((lo, after));
    }
    loop {
        let opening = ast.namespace_def(parent)?;
        parent = opening.parent;
        if parent == ast.tu {
            let first = opening.inline_kw.unwrap_or(opening.namespace_kw);
            if first.is_macro() {
                return None;
            }
            let (at, begin) = sm.offset_of(first)?;
            let (end_file, end) = sm.offset_of(unit.token_end(first)?)?;
            return (at == file && end_file == file && begin < end && end <= lo)
                .then_some((begin, end));
        }
    }
}

fn scope(context: Option<DeclKind>) -> &'static str {
    match context {
        Some(DeclKind::TranslationUnit) => "",
        Some(DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export) => "enclosing_scope",
        _ => "block_scope",
    }
}
