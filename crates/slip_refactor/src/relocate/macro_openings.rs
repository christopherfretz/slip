//! Observer facts for a replacement-list token that spells the migration root.
//! Join the token's deliveries with Kiln's written namespace definitions.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::lex::TokKind;
use slip_kiln::kiln::pp::{DefSource, Fate, PpRecordScope};
use slip_kiln::kiln::requal::{MacroDefinitionWitness, RequalSession};
use slip_kiln::kiln::source::Loc;
use slip_model::migrate::{MacroOpeningFate, MacroOpeningUse, MacroWitness};
use slip_model::transform::FileClass;

use super::blocks::{opening_file_span, opening_start};
use super::certificate_counts::{self, Miss, RENAMED_HEADER};
use super::{FileCache, NsCache};

pub(super) fn collect(
    unit: &Unit<'_>,
    root_name: &[u8],
    namespaces: &mut NsCache<'_>,
    files: &mut FileCache<'_>,
    counts: &mut BTreeMap<String, u64>,
) -> BTreeMap<Vec<u8>, BTreeSet<MacroOpeningUse>> {
    let Some(pp) = unit.pp_record() else { return BTreeMap::new() };
    let ast = unit.ast();
    let sm = unit.sm();
    let mut expanded = None;
    let mut by_file = BTreeMap::<Vec<u8>, BTreeSet<MacroOpeningUse>>::new();
    let mut named = HashMap::new();
    for def in ast.namespace_defs() {
        let Some(name) = def.name else { continue };
        let (macro_name, macro_brace) =
            (name.lo.is_macro(), def.lbrace.is_macro() || def.rbrace.is_some_and(Loc::is_macro));
        if macro_name {
            named.insert(name.lo, def.decl);
        }
        if (!macro_name && !macro_brace)
            || namespaces.path_with_anon(ast, def.decl) != namespaces.rule.from
        {
            continue;
        }
        let fate = if macro_name {
            let Some(body) = slip_kiln::ranges::body_range(unit, name) else { continue };
            if files.class(body.range.file) != FileClass::ReadOnly {
                continue;
            }
            MacroOpeningFate::ReadOnlyDefinition
        } else {
            MacroOpeningFate::MacroBraces
        };
        if let Some(extent) = ast.decl_extents.get(def.decl)
            && let Some((file, lo, hi)) = opening_file_span(sm, extent.full)
            && files.is_owned(file)
            && let Some(path) = files.path(file)
        {
            by_file.entry(path.to_vec()).or_default().insert(MacroOpeningUse { lo, hi, fate });
        }
    }
    for recorded in pp.defs() {
        if !recorded.source.is_file() && recorded.source != DefSource::Restored {
            continue;
        }
        for token in recorded.def.body() {
            let TokKind::Identifier(sym) = token.kind else { continue };
            if ast.symbols().as_str(sym).as_bytes() != root_name {
                continue;
            }
            let Some((file, lo)) = sm.offset_of(token.span.lo) else { continue };
            if !files.is_owned(file) {
                continue;
            }
            let Some((_, hi)) = sm.offset_of(token.span.hi) else { continue };
            let Some(path) = files.path(file).map(<[u8]>::to_vec) else { continue };
            let answer = pp.fates(sm, token.span.lo);
            let empty = answer.len() == 0;
            let mut roots = Vec::new();
            let mut fates: Vec<MacroOpeningFate> = answer
                .map(|(_, fate)| match fate {
                    Fate::Delivered { at } => {
                        delivered(unit, named.get(&at).copied(), namespaces, files, &mut roots)
                    }
                    Fate::Pasted { .. } => MacroOpeningFate::Pasted,
                    Fate::Stringized { .. } => MacroOpeningFate::Stringized,
                    Fate::Dropped { .. } => MacroOpeningFate::Dropped,
                    Fate::Invoked { .. } => MacroOpeningFate::Invoked,
                    Fate::Directive { .. } => MacroOpeningFate::Directive,
                    Fate::Unrecorded => MacroOpeningFate::Unrecorded,
                })
                .collect();
            if !roots.is_empty() {
                let mut asked = false;
                let answer = certify_header(
                    unit,
                    &namespaces.rule.to,
                    &roots,
                    (token.span.lo, &path),
                    &mut asked,
                );
                certificate_counts::record(counts, RENAMED_HEADER, asked, &answer);
                if let Ok(witness) = answer {
                    certify_roots(&mut fates, &witness);
                }
            }
            let uses = by_file.entry(path).or_default();
            let (lo, hi) = (u64::from(lo), u64::from(hi));
            uses.extend(fates.into_iter().map(|fate| MacroOpeningUse { lo, hi, fate }));
            if empty {
                let expanded = expanded.get_or_insert_with(|| {
                    pp.exps().iter().map(|row| row.def).collect::<HashSet<_>>()
                });
                let fate = if pp.scope() == PpRecordScope::Full
                    && recorded.source.is_file()
                    && pp.def_of(&recorded.def).is_some_and(|def| !expanded.contains(&def))
                {
                    MacroOpeningFate::Unused
                } else {
                    MacroOpeningFate::Unrecorded
                };
                uses.insert(MacroOpeningUse { lo, hi, fate });
            }
        }
    }
    by_file
}

/// The fate of a body token delivered as the name of the namespace definition
/// `decl` (`None`: no definition's name): a root opening of an owned file, whose
/// declaration joins `roots`, or another role.
fn delivered(
    unit: &Unit<'_>,
    decl: Option<DeclId>,
    namespaces: &mut NsCache<'_>,
    files: &mut FileCache<'_>,
    roots: &mut Vec<DeclId>,
) -> MacroOpeningFate {
    let (ast, sm) = (unit.ast(), unit.sm());
    let Some(decl) = decl else { return MacroOpeningFate::OtherRole };
    if namespaces.path_with_anon(ast, decl) != namespaces.rule.from {
        return MacroOpeningFate::OtherRole;
    }
    if let Some(extent) = ast.decl_extents.get(decl)
        && let Some((file, offset)) = opening_start(sm, extent.full)
        && files.is_owned(file)
        && let Some(path) = files.path(file)
    {
        roots.push(decl);
        return MacroOpeningFate::Root { file: path.to_vec(), offset };
    }
    MacroOpeningFate::Unrecorded
}

/// Marks every root delivery in `fates` certified under `witness` (WP-258).
fn certify_roots(fates: &mut [MacroOpeningFate], witness: &MacroWitness) {
    for fate in fates {
        if let MacroOpeningFate::Root { file, offset } = fate {
            *fate = MacroOpeningFate::CertifiedRoot {
                file: std::mem::take(file),
                offset: *offset,
                witness: witness.clone(),
            };
        }
    }
}

/// Kiln's answer for renaming the replacement-list token at `site`, written in the
/// file `path`, where this unit delivers it at the root openings `roots` (WP-258):
/// a whole-root rename of exactly those openings must certify the header site for
/// every delivered copy, and every renamed header must be that site, in one
/// definition, which Kiln names. Otherwise why not; `asked` is set once the
/// header site is asked.
fn certify_header(
    unit: &Unit<'_>,
    to: &[Vec<u8>],
    roots: &[DeclId],
    (site, path): (Loc, &[u8]),
    asked: &mut bool,
) -> Result<MacroWitness, Miss> {
    let ([to], Some(pp)) = (to, unit.pp_record()) else { return Err(Miss::Unknown("no_record")) };
    let (ast, sm) = (unit.ast(), unit.sm());
    let to = std::str::from_utf8(to).map_err(|_| Miss::Unknown("rule"))?;
    let new_root = ast.symbols().intern(to);
    let mut openings = roots.to_vec();
    openings.sort_unstable();
    openings.dedup();
    let session = RequalSession::with_retained_openings_options(
        ast,
        sm,
        pp,
        &openings,
        new_root,
        &[],
        unit.placement_options(),
    )?;
    *asked = true;
    if session.header_site(site)? != roots.len() {
        return Err(Miss::Unknown("count"));
    }
    let headers: Vec<_> =
        session.renamed_headers().iter().filter(|h| openings.contains(&h.opening)).collect();
    if headers.len() != openings.len() {
        return Err(Miss::Unknown("headers"));
    }
    let mut witness: Option<&MacroDefinitionWitness> = None;
    for header in headers {
        let definition = header.definition.as_ref().ok_or(Miss::Unknown("no_definition"))?;
        if header.site != site {
            return Err(Miss::Unknown("site"));
        }
        if witness.is_some_and(|w| w != definition) {
            return Err(Miss::Unknown("definitions"));
        }
        witness = Some(definition);
    }
    let w = witness.ok_or(Miss::Unknown("headers"))?;
    let witness = MacroWitness {
        path: w.path.as_os_str().as_encoded_bytes().to_vec(),
        file_len: u64::from(w.file_len),
        file_hash: w.file_hash,
        define_offset: u64::from(w.define_offset),
        name_offset: u64::from(w.name_offset),
        content_id: w.content_id,
    };
    if witness.path != path {
        return Err(Miss::Unknown("path"));
    }
    Ok(witness)
}
