//! A nested guarded pair can change lookup at a retained namespace head.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::ns_lookup::{
    NamespaceLookupAt, NsRef, SplitDirectivePair, SplitGuardedImport, SplitNomineeEmptiness,
};
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, WrittenRefId};
use slip_kiln::kiln::requal::{RequalSession, SplitSegmentRefusal};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_model::migrate::{DirectiveAfter, MigrateRule};

use super::retained::{Projection, added_directive};
use super::rows::{Proposal, Row};
use super::udir::{AfterImage, UdirEdit};
use super::world::World;

struct Head {
    terminal: WrittenRefId,
    first: WrittenRefId,
    expected: Vec<NsRef>,
}

#[derive(Clone, Copy, Debug)]
enum Decision {
    Keep,
    Omit,
    Refuse,
}

pub(super) fn check(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &World<'_>,
    rows: &[Row],
    image: &mut AfterImage,
) -> bool {
    let ([old_root], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else {
        return false;
    };
    let (Ok(old_root), Ok(new_root)) =
        (std::str::from_utf8(old_root), std::str::from_utf8(new_root))
    else {
        return false;
    };
    let candidates: HashSet<_> = image
        .values()
        .filter(|applied| applied.after == DirectiveAfter::PairGuarded)
        .filter_map(|applied| match &applied.edit {
            UdirEdit::Pair { path, omit_guard: false, .. } => path.get(1).copied(),
            _ => None,
        })
        .collect();
    if candidates.is_empty() {
        return false;
    }
    let ast = unit.ast();
    let (old_root, new_root) = (ast.symbols().intern(old_root), ast.symbols().intern(new_root));
    let heads = retained_heads(unit, rows, &candidates);
    let changes: Vec<_> = image
        .iter()
        .filter(|(_, applied)| applied.after == DirectiveAfter::PairGuarded)
        .filter_map(|(&decl, applied)| {
            let UdirEdit::Pair { at, path, omit_guard: false, .. } = &applied.edit else {
                return None;
            };
            let child = *path.get(1)?;
            let heads = heads.get(&child)?;
            let trace = unit.main_file().is_some_and(|file| {
                unit.sm().file_name(file).ends_with("CommandLine.cpp")
                    && std::env::var_os("SLIP_PROBE_GUARDED_COMMANDLINE").is_some()
            });
            let outcome =
                decide(unit, world, image, decl, path, (old_root, new_root), heads, trace);
            if trace {
                eprintln!("guard-check pair={at} path={path:?} decision={outcome:?}");
            }
            let answer = outcome.unwrap_or(Decision::Refuse);
            (!matches!(answer, Decision::Keep)).then_some((decl, answer))
        })
        .collect();
    for &(decl, answer) in &changes {
        let applied = image.get_mut(&decl).unwrap();
        let UdirEdit::Pair { file, at, semi_lo, rooted, omit_guard, subjects, .. } =
            &mut applied.edit
        else {
            unreachable!("only a guarded pair was checked");
        };
        match answer {
            Decision::Omit => {
                *rooted = true;
                *omit_guard = true;
            }
            Decision::Refuse => {
                applied.after = DirectiveAfter::RefuseVisibility;
                applied.edit = UdirEdit::RefuseVisibility {
                    file: *file,
                    lo: *semi_lo,
                    hi: *at,
                    subjects: subjects.clone(),
                };
            }
            Decision::Keep => unreachable!("no change"),
        }
    }
    !changes.is_empty()
}

/// Only schedule written namespace heads that P0 leaves as written.
/// The recorded name indexes the query, whose result proves the binding.
fn retained_heads(
    unit: &Unit<'_>,
    rows: &[Row],
    candidates: &HashSet<Symbol>,
) -> BTreeMap<Symbol, Vec<Head>> {
    let ast = unit.ast();
    let refs = &ast.written_refs;
    let rewritten: HashSet<_> = rows
        .iter()
        .filter(|r| {
            r.site.is_some() && matches!(r.proposal, Proposal::Reroot | Proposal::Spell { .. })
        })
        .map(|r| r.terminal)
        .collect();
    let terminals: BTreeSet<_> = rows.iter().map(|r| r.terminal).collect();
    let Ok(original) =
        NamespaceLookupAt::new(ast, unit.sm(), &slip_kiln::kiln::ast::NsCounterfactual::NONE)
    else {
        return BTreeMap::new();
    };
    let mut heads = BTreeMap::<_, Vec<_>>::new();
    for terminal in terminals.into_iter().filter(|id| !rewritten.contains(id)) {
        if refs.get(terminal).role == RefRole::UsingDirective {
            continue;
        }
        let mut first = terminal;
        let mut chain = vec![terminal];
        while let QualLink::Entry(previous) = refs.get(first).qualifier.link() {
            first = previous;
            chain.push(previous);
        }
        let row = refs.get(first);
        if !matches!(row.qualifier.link(), QualLink::None | QualLink::Global)
            || !matches!(row.role, RefRole::Nns | RefRole::NamespaceAlias)
        {
            continue;
        }
        let name =
            refs.lookup_names(first).iter().find_map(|name| name.as_ident()).or_else(|| {
                row.found.or(row.entity).and_then(|d| ast.decls.get(d).name().as_ident())
            });
        let Some(name) = name.filter(|name| candidates.contains(name)) else { continue };
        let expected = chain
            .into_iter()
            .rev()
            .map_while(|id| {
                let entity = refs.get(id).entity?;
                matches!(
                    ast.decls.get(entity).kind(),
                    DeclKind::Namespace | DeclKind::NamespaceAlias
                )
                .then(|| original.namespace(NsRef::Real(entity)).ok())
                .flatten()
            })
            .collect::<Vec<_>>();
        if !expected.is_empty() {
            heads.entry(name).or_default().push(Head { terminal, first, expected });
        }
    }
    heads
}

fn decide(
    unit: &Unit<'_>,
    world: &World<'_>,
    image: &AfterImage,
    decl: DeclId,
    path: &[Symbol],
    (old_root, new_root): (Symbol, Symbol),
    heads: &[Head],
    trace: bool,
) -> Option<Decision> {
    let ast = unit.ast();
    let sm = unit.sm();
    let refs = &ast.written_refs;
    let report = |stage: &str, error: SplitSegmentRefusal| {
        if trace {
            let boundary = error.boundary.and_then(|loc| {
                sm.offset_of(sm.expansion_loc(loc)).map(|(file, offset)| {
                    let path = sm.file_name(file);
                    let name = path.rsplit('/').next().unwrap_or(path);
                    (name, offset)
                })
            });
            eprintln!(
                "guard-check stage={stage} reason={:?} segment={:?} opening={:?} decl={:?} boundary={boundary:?}",
                error.reason, error.segment, error.opening, error.decl
            );
        }
    };
    let Some(applied) = image.get(&decl) else {
        if trace {
            eprintln!("guard-check stage=no-image-edit");
        }
        return None;
    };
    let UdirEdit::Pair { file, at, .. } = applied.edit else {
        if trace {
            eprintln!("guard-check stage=image-edit-is-not-pair");
        }
        return None;
    };
    let anchor = added_directive(unit, decl, file, at, path, None)
        .inspect_err(|&error| report("guard-anchor", error))
        .ok()?
        .at;
    let heads: Vec<_> = heads
        .iter()
        .filter(|head| {
            let written = sm.expansion_loc(refs.get(head.first).range.lo);
            written == anchor || is_before_in_tu(sm, anchor, written)
        })
        .collect();
    if heads.is_empty() {
        return Some(Decision::Keep);
    }
    if trace {
        eprintln!("guard-check stage=retained-heads count={}", heads.len());
    }
    let Some(openings) = world.retained_openings() else {
        if trace {
            eprintln!(
                "guard-check stage=no-retained-openings refused={} wrapped={}",
                world.has_refused_openings(),
                world.has_wrapped_openings()
            );
            let refused = world.refused_openings_for_probe().collect::<BTreeSet<_>>();
            for opening in refused {
                let loc = sm.expansion_loc(ast.decls.get(opening).loc());
                let location = sm.offset_of(loc).map(|(file, offset)| {
                    let path = sm.file_name(file);
                    (path.rsplit('/').next().unwrap_or(path), offset)
                });
                eprintln!(
                    "guard-check stage=refused-opening opening={opening:?} location={location:?}"
                );
            }
        }
        return None;
    };
    let projection = Projection::from_plan(unit, &openings)
        .inspect_err(|&error| report("w1-projection", error))
        .ok()?;
    let Some(pp) = unit.pp_record() else {
        if trace {
            eprintln!("guard-check stage=no-pp-record");
        }
        return None;
    };
    let mut additions = Vec::new();
    for (&other, applied) in image.iter().filter(|&(other, _)| *other != decl) {
        match &applied.edit {
            UdirEdit::Pair { file, at, path, rooted: false, omit_guard: false, .. } => {
                additions.push((
                    other,
                    added_directive(
                        unit,
                        other,
                        *file,
                        *at,
                        path,
                        Some(&projection.pair_boundaries),
                    )
                    .inspect_err(|&error| report("other-directive-anchor", error))
                    .ok()?,
                ));
            }
            UdirEdit::RefuseVisibility { .. } => {}
            // The Kiln query models one rooted nomination replacement.
            UdirEdit::Pair { .. } | UdirEdit::Retarget { .. } => {
                if trace {
                    eprintln!(
                        "guard-check cannot compose other={other:?} after={:?}",
                        applied.after
                    );
                }
                return None;
            }
        }
    }
    additions.sort_unstable_by_key(|(decl, _)| *decl);
    let added: Vec<_> = additions.into_iter().map(|(_, directive)| directive).collect();
    let retained: Vec<_> = std::iter::once(old_root).chain(path.iter().skip(1).copied()).collect();
    let session = |guard| {
        RequalSession::with_split_directive_pair(
            ast,
            sm,
            pp,
            (&projection.edited, &projection.segments),
            new_root,
            &added,
            SplitDirectivePair { retained_directive: decl, retained: &retained, guard },
        )
        .inspect_err(|err| {
            if trace {
                eprintln!("guard-check projection guard={} error={err:?}", guard.is_some());
            }
        })
        .ok()
    };
    let guarded = session(Some(SplitGuardedImport { at: anchor, target: path, id: at }))?;
    let preserves = |session: &RequalSession<'_, '_>, head: &Head| {
        let answer = session.retained_namespace_lookup(head.terminal);
        if trace {
            let loc = sm.expansion_loc(refs.get(head.first).range.lo);
            let offset = sm.offset_of(loc).map(|(_, offset)| offset);
            eprintln!(
                "guard-check head offset={offset:?} role={:?} expected={:?} answer={answer:?}",
                refs.get(head.terminal).role,
                head.expected
            );
        }
        let answer = answer.ok()?;
        Some(
            answer.components.len() == head.expected.len()
                && answer.components.iter().zip(&head.expected).all(|(binding, expected)| {
                    !binding.ambiguous && binding.nominees.as_slice() == [*expected]
                }),
        )
    };
    if heads.iter().all(|head| preserves(&guarded, head) == Some(true)) {
        return Some(Decision::Keep);
    }
    let unguarded = session(None)?;
    let Some(old) = ast.using_target(decl) else {
        if trace {
            eprintln!("guard-check stage=no-using-target");
        }
        return None;
    };
    let emptiness = unguarded.split_nominee_emptiness(old);
    if trace {
        eprintln!("guard-check nominee={old:?} emptiness={emptiness:?}");
    }
    if emptiness.ok()? != SplitNomineeEmptiness::Empty
        || !heads.iter().all(|head| {
            !refs.get(head.first).range.lo.is_macro() && preserves(&unguarded, head) == Some(true)
        })
    {
        return Some(Decision::Refuse);
    }
    // A missing answer does not prove that withholding the guard repairs the
    // view. Both alternatives must be understood in this observer.
    if heads.iter().any(|head| preserves(&guarded, head).is_none()) {
        return Some(Decision::Refuse);
    }
    Some(Decision::Omit)
}
