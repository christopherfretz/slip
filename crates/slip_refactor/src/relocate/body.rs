//! Keep the observer and the reason for every delivery of the same body
//! token. Kiln supplies both namespace boundaries, including rescan cases.
use super::{FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit, unit_key};
use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::{
    decl::DeclKind,
    ids::DeclId,
    written_refs::{QualLink, RefRole},
};
use slip_kiln::kiln::lex::TokKind;
use slip_kiln::kiln::pp::{DefSource, Fate, PpRecordScope};
use slip_kiln::kiln::source::Loc;
use slip_model::Digest;
use slip_model::migrate::body::{BodyUse, Delivery};
use std::collections::{BTreeMap, BTreeSet, HashMap};

fn members(
    unit: &Unit<'_>,
    root: DeclId,
    keys: &mut Keys<'_>,
    files: &mut FileCache<'_>,
    names: &mut BTreeSet<(u64, u64)>,
) -> BTreeSet<Digest> {
    let ast = unit.ast();
    let definition = ast
        .namespace_def(root)
        .and_then(|n| n.name)
        .and_then(|span| slip_kiln::ranges::body_range(unit, span))
        .map(|body| body.def);
    let mut todo = vec![root];
    let mut out = BTreeSet::new();
    while let Some(scope) = todo.pop() {
        for d in ast.decls.members(scope) {
            if is_synthetic_or_invalid(ast, d) {
                continue;
            }
            match ast.decls.get(d).kind() {
                DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => todo.push(d),
                DeclKind::UsingDirective
                | DeclKind::UsingShadow
                | DeclKind::StaticAssert
                | DeclKind::AccessSpec
                | DeclKind::Empty => {}
                _ => {
                    if let Some(ext) = ast.decl_extents.get(d)
                        && let Some(body) = slip_kiln::ranges::body_range(unit, ext.name)
                        && Some(body.def) == definition
                    {
                        names.insert((body.range.lo.into(), body.range.hi.into()));
                    }
                    let entity = namespace_scope_unit(ast, keys, d);
                    if let Some(key) = unit_key(ast, unit.sm(), keys, files, entity) {
                        out.insert(key);
                    }
                }
            }
        }
    }
    out
}

fn locate(row: &mut BodyUse, unit: &Unit<'_>, name: Loc, files: &mut FileCache<'_>) {
    let sm = unit.sm();
    let loc = sm.expansion_loc(name);
    if let Some((f, offset)) = sm.offset_of(loc)
        && let Some(path) = files.path(f)
        && let Some(lc) = sm.line_col(loc)
    {
        row.invocation = path.to_vec();
        row.offset = offset.into();
        row.line = lc.line.into();
        row.column = lc.col.into();
    }
}

/// `opens` holds the offset the members writer keys each opening by.
pub(super) fn collect(
    unit: &Unit<'_>,
    root: &[u8],
    opens: &HashMap<DeclId, u64>,
    keys: &mut Keys<'_>,
    ns: &mut NsCache<'_>,
    files: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, BTreeSet<BodyUse>> {
    let mut rows = BTreeMap::<Vec<u8>, BTreeSet<BodyUse>>::new();
    let Some(pp) = unit.pp_record() else { return rows };
    let ast = unit.ast();
    let sm = unit.sm();
    let mut roles = Roles::new(unit);
    for rec in pp.defs() {
        if !rec.source.is_file()
            && !matches!(rec.source, DefSource::Restored | DefSource::CommandLine)
        {
            continue;
        }
        let mut tokens = rec.def.body();
        let Some(first) = tokens.next() else { continue };
        let last = tokens.last().unwrap_or(first);
        let extent = sm.offset_of(first.span.lo).zip(sm.offset_of(last.span.hi));
        for token in rec.def.body() {
            let TokKind::Identifier(sym) = token.kind else { continue };
            if ast.symbols().as_str(sym).as_bytes() != root {
                continue;
            }
            let Some((file, lo)) = sm.offset_of(token.span.lo) else { continue };
            let Some((_, hi)) = sm.offset_of(token.span.hi) else { continue };
            let command = rec.source == DefSource::CommandLine;
            let Some(path) = (if command {
                unit.main_file().and_then(|f| files.path(f))
            } else {
                files.path(file)
            }) else {
                continue;
            };
            let uses = rows.entry(path.to_vec()).or_default();
            let mut base = BodyUse {
                lo: lo.into(),
                hi: hi.into(),
                replacement: match extent {
                    Some(((start, a), (end, b)))
                        if start == file && end == file && a <= lo && hi <= b =>
                    {
                        (a.into(), b.into())
                    }
                    _ => (lo.into(), hi.into()),
                },
                name: ast.symbols().as_str(rec.def.name()).to_string(),
                invocation: vec![],
                offset: 0,
                line: 0,
                column: 0,
                names: BTreeSet::new(),
                delivery: Delivery::Unused,
            };
            let other = |why: &str| Delivery::Other(why.into());
            let mut fates = pp.fates(sm, token.span.lo).peekable();
            let excluded = if command {
                Some("command_line")
            } else if rec.def.params().contains(&sym) {
                Some("parameter")
            } else if pp.scope() != PpRecordScope::Full
                || !rec.source.is_file()
                || !sm.load_report(file).is_clean()
            {
                Some("record_gap")
            } else {
                None
            };
            if fates.peek().is_none() {
                // Parameters have no body-token fate. Their expansions
                // still supply genuine invocation coordinates.
                let definition = pp.def_of(&rec.def);
                let mut seen = false;
                for exp in definition.into_iter().flat_map(|id| pp.expansions_of(id)) {
                    seen = true;
                    let mut row = base.clone();
                    locate(&mut row, unit, pp.exp(exp).name, files);
                    row.delivery = other(excluded.unwrap_or("record_gap"));
                    uses.insert(row);
                }
                if !seen {
                    if let Some(why) = excluded.or(definition.is_none().then_some("record_gap")) {
                        base.delivery = other(why);
                    }
                    uses.insert(base);
                }
                continue;
            }
            for (exp, fate) in fates {
                let mut row = base.clone();
                if let Some(e) = exp {
                    locate(&mut row, unit, pp.exp(e).name, files);
                }
                row.delivery = if let Some(why) = excluded {
                    other(why)
                } else if row.invocation.is_empty() {
                    other("record_gap")
                } else {
                    roles.delivery(unit, fate, ns, keys, files, &mut row.names)
                };
                roles.place(&mut row, fate, opens);
                uses.insert(row);
            }
        }
    }
    rows
}

#[derive(Default)]
struct Qualifiers {
    bindings: HashMap<Loc, BTreeSet<Option<DeclId>>>,
    declarators: HashMap<Loc, BTreeSet<DeclId>>,
}
struct Roles {
    names: HashMap<Loc, (DeclId, bool)>,
    qualifiers: Option<Qualifiers>,
}

impl Roles {
    fn new(unit: &Unit<'_>) -> Self {
        let sm = unit.sm();
        let mut names = HashMap::new();
        for def in unit.ast().namespace_defs() {
            let Some(name) = def.name.filter(|n| n.lo.is_macro()) else { continue };
            let enclosed = def.rbrace.is_some_and(|end| {
                end.is_macro() && sm.expansion_loc(end) == sm.expansion_loc(name.lo)
            });
            names.insert(name.lo, (def.decl, enclosed));
        }
        Self { names, qualifiers: None }
    }

    /// The fold joins an opening's delivery to its block by the offset of the
    /// block. The invocation can start elsewhere: `ID(M)` writes the opening of
    /// `M` from the start of `ID`.
    fn place(&self, row: &mut BodyUse, fate: Fate, opens: &HashMap<DeclId, u64>) {
        if matches!(row.delivery, Delivery::Opening(_))
            && let Fate::Delivered { at } = fate
            && let Some(&open) = self.names.get(&at).and_then(|(d, _)| opens.get(d))
        {
            row.offset = open;
        }
    }

    fn delivery(
        &mut self,
        unit: &Unit<'_>,
        fate: Fate,
        ns: &mut NsCache<'_>,
        keys: &mut Keys<'_>,
        files: &mut FileCache<'_>,
        spellings: &mut BTreeSet<(u64, u64)>,
    ) -> Delivery {
        let other = |why: &str| Delivery::Other(why.into());
        let at = match fate {
            Fate::Delivered { at } => at,
            Fate::Pasted { .. } => return other("pasted"),
            Fate::Stringized { .. } => return other("stringized"),
            Fate::Dropped { .. } => return other("dropped"),
            Fate::Invoked { .. } => return other("invoked"),
            Fate::Directive { .. } => return other("directive_use"),
            Fate::Unrecorded => return other("record_gap"),
        };
        let ast = unit.ast();
        let mut mismatch = |d| {
            let path = ns.path_with_anon(ast, d);
            (ast.decls.get(d).kind() != DeclKind::Namespace || path != ns.rule.from).then(|| {
                Delivery::Other(format!(
                    "other_namespace {}",
                    String::from_utf8_lossy(&path.join(&b"::"[..]))
                ))
            })
        };
        if let Some(&(d, enclosed)) = self.names.get(&at) {
            return mismatch(d).unwrap_or_else(|| {
                if enclosed {
                    Delivery::Opening(members(unit, d, keys, files, spellings))
                } else {
                    Delivery::Begin
                }
            });
        }
        // A token used as an opening in one expansion may be an NNS
        // component in another. Keep every binding, even on a fork.
        let qualifiers = self.qualifiers.get_or_insert_with(|| {
            let mut refs = Qualifiers::default();
            let mut holders = super::holder::HolderCache::default();
            for (reference, r) in ast.written_refs.iter() {
                if r.role == RefRole::Nns && r.range.lo.is_macro() {
                    refs.bindings.entry(r.range.lo).or_default().insert(r.entity);
                }
                if matches!(r.role, RefRole::SpecTarget | RefRole::Redecl) && r.range.lo.is_macro()
                {
                    let mut link = r.qualifier.link();
                    while let QualLink::Entry(id) = link {
                        let q = ast.written_refs.get(id);
                        if q.range.lo.is_macro() {
                            let ds = refs.declarators.entry(q.range.lo).or_default();
                            ds.extend(r.entity);
                            ds.extend(
                                super::holder::lexical_writer_of(ast, reference, &mut holders)
                                    .filter(|&d| {
                                        !matches!(
                                            ast.decls.get(d).kind(),
                                            DeclKind::Namespace | DeclKind::TranslationUnit
                                        )
                                    }),
                            );
                        }
                        link = q.qualifier.link();
                    }
                }
            }
            refs
        });
        let Some(bindings) = qualifiers.bindings.get(&at) else { return other("other_role") };
        for &decl in bindings {
            let Some(d) = decl else { return other("unresolved") };
            if let Some(why) = mismatch(d) {
                return why;
            }
        }
        if let Some(decls) = qualifiers.declarators.get(&at) {
            let subjects = decls
                .iter()
                .filter_map(|&d| {
                    let entity = namespace_scope_unit(ast, keys, d);
                    unit_key(ast, unit.sm(), keys, files, entity)
                })
                .collect();
            return Delivery::Declarator(subjects);
        }
        Delivery::Qualifier
    }
}
