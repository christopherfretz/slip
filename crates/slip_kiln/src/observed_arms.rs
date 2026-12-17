//! Cross-command identity and liveness of Kiln's A6 conditional waivers.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use kiln_driver::{AssumedObservedArms, SkippedDefinitionKind, WaivedArmTarget};
use kiln_pp::{CondKind, CondOutcome, IncOutcome, PpRecord, PpRecordScope};
use kiln_source::{FileId, Loc};
use slip_model::Digest;

use crate::Unit;

/// A physical directive waived by an observed-configurations placement answer.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Arm {
    pub file: String,
    pub content: Digest,
    pub chain: u32,
    pub arm: u32,
    pub lo: u32,
    pub hi: u32,
    pub kind: ArmKind,
    pub text: String,
}

/// The row of the preprocessing record needed to establish inactivity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ArmKind {
    Explicit,
    ImplicitElse,
    SkippedInclude,
    SkippedDefine,
    SkippedUndef,
}

/// Translates Kiln's buffer names to stable input paths. An unknown set or
/// ambiguous buffer name leaves the entire answer uncertified.
pub fn canonical(unit: &Unit<'_>, arms: &AssumedObservedArms) -> Option<BTreeSet<Arm>> {
    let arms = match arms {
        AssumedObservedArms::None => return Some(BTreeSet::new()),
        AssumedObservedArms::Known(arms) => arms,
        AssumedObservedArms::Unknown => return None,
    };
    let sm = unit.sm();
    let mut paths = BTreeMap::new();
    for file in sm.file_ids() {
        let path = unit.input_for_file(file);
        let entry = paths.entry(sm.file_name(file)).or_insert(path);
        if *entry != path {
            *entry = None;
        }
    }
    let mut cond_arms = HashSet::new();
    let mut skipped_incs = HashSet::new();
    for target in arms {
        match target {
            WaivedArmTarget::ConditionalArm { file, chain_id, arm_index, .. } => {
                cond_arms.insert((file.as_str(), *chain_id, *arm_index));
            }
            WaivedArmTarget::SkippedInclude { file, chain_id, arm_index, .. } => {
                skipped_incs.insert((file.as_str(), *chain_id, *arm_index));
            }
            WaivedArmTarget::SkippedDefinition { .. } => {}
        }
    }
    let mut out = BTreeSet::new();
    for target in arms {
        if let Some(arm) = canonical_target(target, &paths, &cond_arms, &skipped_incs).ok()? {
            out.insert(arm);
        }
    }
    Some(out)
}

fn canonical_target(
    target: &WaivedArmTarget,
    paths: &BTreeMap<&str, Option<&slip_model::FileRef>>,
    cond_arms: &HashSet<(&str, u32, u32)>,
    skipped_incs: &HashSet<(&str, u32, u32)>,
) -> Result<Option<Arm>, ()> {
    let (file, chain, arm, (lo, hi), kind, text) = match target {
        WaivedArmTarget::ConditionalArm {
            file,
            chain_id,
            arm_index,
            byte_range,
            condition_text,
        } => (
            file,
            *chain_id,
            *arm_index,
            *byte_range,
            if condition_text == "implicit #else" {
                ArmKind::ImplicitElse
            } else {
                ArmKind::Explicit
            },
            condition_text,
        ),
        WaivedArmTarget::SkippedInclude { file, chain_id, arm_index, byte_range, include_text } => {
            (file, *chain_id, *arm_index, *byte_range, ArmKind::SkippedInclude, include_text)
        }
        WaivedArmTarget::SkippedDefinition {
            arm_file,
            chain_id,
            arm_index,
            file,
            byte_range: (lo, hi),
            macro_name,
            kind,
        } => {
            if *lo >= *hi || macro_name.is_empty() || file.is_empty() || arm_file.is_empty() {
                return Err(());
            }
            // Kiln spec/ast.md §4.3.1 (WP-5319): every SkippedDefinition
            // must have its enclosing non-live ConditionalArm in the same set.
            if !cond_arms.contains(&(arm_file.as_str(), *chain_id, *arm_index)) {
                return Err(());
            }
            // The enclosing arm's buffer must resolve unambiguously.
            (*paths.get(arm_file.as_str()).ok_or(())?).ok_or(())?;
            if file != arm_file {
                // Directive supplied by a skipped header (not in unit.sm()).
                // Require the matching SkippedInclude in the same arm; the
                // enclosing ConditionalArm + SkippedInclude in `out` prove
                // the header is never entered through this arm in any command.
                if !skipped_incs.contains(&(arm_file.as_str(), *chain_id, *arm_index)) {
                    return Err(());
                }
                return Ok(None);
            }
            let arm_kind = match kind {
                SkippedDefinitionKind::Define => ArmKind::SkippedDefine,
                SkippedDefinitionKind::Undef => ArmKind::SkippedUndef,
            };
            (file, *chain_id, *arm_index, (*lo, *hi), arm_kind, macro_name)
        }
    };
    if lo >= hi {
        return Err(());
    }
    let input = (*paths.get(file.as_str()).ok_or(())?).ok_or(())?;
    let file = std::str::from_utf8(&input.path).map_err(|_| ())?.to_owned();
    Ok(Some(Arm { file, content: input.content, chain, arm, lo, hi, kind, text: text.clone() }))
}

type EnteredFiles<'a> = BTreeMap<&'a [u8], BTreeSet<Loc>>;

/// Returns the complete preprocessing record and all entered physical paths
/// when this command parsed cleanly with no gaps, images, or unresolved includes.
/// Any incompleteness returns `None` so callers fail closed.
fn complete_entries<'a>(unit: &'a Unit<'_>) -> Option<(&'a PpRecord, EnteredFiles<'a>)> {
    if unit.errors() != 0 {
        return None;
    }
    let pp = unit.pp_record()?;
    if pp.scope() != PpRecordScope::Full
        || !pp.gaps().is_empty()
        || !pp.images().is_empty()
        || pp.incs().iter().any(|inc| {
            matches!(
                inc.outcome,
                IncOutcome::Imported
                    | IncOutcome::DepthLimit
                    | IncOutcome::AfterDepthLimit
                    | IncOutcome::NotFound
                    | IncOutcome::Malformed
            )
        })
    {
        return None;
    }
    let main = pp.main_file()?;
    let sm = unit.sm();
    let mut entries = BTreeMap::<&[u8], BTreeSet<Loc>>::new();
    let mut enter = |file: FileId, base: Loc| {
        let path = unit.real_path(file)?;
        if sm.offset_of(base) != Some((file, 0)) {
            return None;
        }
        entries.entry(path).or_default().insert(base);
        Some(())
    };
    for file in std::iter::once(main).chain(pp.prefix_main_files().iter().copied()) {
        enter(file, sm.file_span(file).lo)?;
    }
    for inc in pp.incs() {
        if let IncOutcome::Entered { base } = inc.outcome {
            inc.file.and_then(|file| enter(file, base))?;
        }
    }
    Some((pp, entries))
}

/// Returns the target physical file paths provably never read by this command.
/// Uses Kiln's complete, gap-free preprocessing record plus the shard's recorded
/// inputs; any incomplete record fails closed (returns empty).
pub fn absent_files(unit: &Unit<'_>, targets: &BTreeSet<String>) -> BTreeSet<String> {
    if targets.is_empty() {
        return BTreeSet::new();
    }
    let Some((_, entries)) = complete_entries(unit) else {
        return BTreeSet::new();
    };
    targets
        .iter()
        .filter(|target| {
            let path = target.as_bytes();
            !entries.contains_key(path) && !unit.inputs().iter().any(|input| input.path == path)
        })
        .cloned()
        .collect()
}

/// Returns the targets inactive in every entered instance of this command.
/// A complete record also proves inactivity when the command did not read
/// the target file. A recorded input with missing instance evidence is unknown.
pub fn inactive(unit: &Unit<'_>, targets: &BTreeSet<Arm>) -> BTreeSet<Arm> {
    if targets.is_empty() {
        return BTreeSet::new();
    }
    let Some((pp, entries)) = complete_entries(unit) else {
        return BTreeSet::new();
    };
    let sm = unit.sm();
    let index = InactiveIndex::build(pp);
    targets
        .iter()
        .filter(|target| {
            let path = target.file.as_bytes();
            let Some(bases) = entries.get(path) else {
                return !unit.inputs().iter().any(|input| input.path == path);
            };
            if !unit
                .inputs()
                .iter()
                .any(|input| input.path == path && input.content == target.content)
            {
                return false;
            }
            bases.iter().all(|&base| index.inactive_at(sm, pp, base, target))
        })
        .cloned()
        .collect()
}

struct InactiveIndex<'a> {
    conds: HashMap<Loc, usize>,
    live_includes: HashSet<Loc>,
    skipped_includes: HashMap<Loc, &'a kiln_pp::SkippedInclusion>,
    live_macros: HashSet<Loc>,
    skipped_macros: HashMap<Loc, &'a kiln_pp::SkippedMacro>,
}

impl<'a> InactiveIndex<'a> {
    fn build(pp: &'a PpRecord) -> Self {
        Self {
            conds: pp.conds().iter().enumerate().map(|(index, row)| (row.hash, index)).collect(),
            live_includes: pp.incs().iter().map(|row| row.hash).collect(),
            skipped_includes: pp.skipped_inclusions().iter().map(|row| (row.hash, row)).collect(),
            live_macros: pp
                .defs()
                .iter()
                .map(|row| row.hash)
                .chain(pp.undefs().iter().map(|row| row.hash))
                .collect(),
            skipped_macros: pp.skipped_macros().iter().map(|row| (row.hash, row)).collect(),
        }
    }

    fn inactive_at(
        &self,
        sm: &kiln_source::SourceManager,
        pp: &PpRecord,
        base: Loc,
        target: &Arm,
    ) -> bool {
        let Some(at) = sm.loc_in_range_of(base, target.lo) else { return false };
        let Some(end) = sm.loc_in_range_of(base, target.hi) else { return false };
        if at >= end {
            return false;
        }
        match target.kind {
            ArmKind::Explicit => self.conds.get(&at).is_some_and(|&index| {
                let row = &pp.conds()[index];
                row.kind() != CondKind::Endif
                    && row.opener().is_some()
                    && row.end >= end
                    && skipped(row.outcome())
            }),
            ArmKind::ImplicitElse => self.conds.get(&at).is_some_and(|&index| {
                pp.conds()[index].end >= end && implicit_else_dead(pp, index)
            }),
            ArmKind::SkippedInclude => {
                !self.live_includes.contains(&at)
                    && self.skipped_includes.get(&at).is_some_and(|row| {
                        row.end >= end
                            && row.cond().is_some_and(|cond| {
                                skipped(pp.cond(cond).outcome())
                                    && pp
                                        .group(sm, cond)
                                        .is_some_and(|group| group.lo <= at && at < group.hi)
                            })
                    })
            }
            ArmKind::SkippedDefine | ArmKind::SkippedUndef => {
                !self.live_macros.contains(&at)
                    && self.skipped_macros.get(&at).is_some_and(|row| {
                        let kind_ok = match target.kind {
                            ArmKind::SkippedDefine => row.is_define(),
                            ArmKind::SkippedUndef => row.is_undef(),
                            _ => false,
                        };
                        kind_ok
                            && row.end >= end
                            && row.name() == Some(target.text.as_str())
                            && row.cond().is_some_and(|cond| {
                                skipped(pp.cond(cond).outcome())
                                    && pp
                                        .group(sm, cond)
                                        .is_some_and(|group| group.lo <= at && at < group.hi)
                            })
                    })
            }
        }
    }
}

fn skipped(outcome: CondOutcome) -> bool {
    matches!(outcome, CondOutcome::NotTaken | CondOutcome::NotEvaluated | CondOutcome::Dead)
}

fn implicit_else_dead(pp: &PpRecord, end: usize) -> bool {
    let endif = &pp.conds()[end];
    let Some(opener) = endif.opener() else { return false };
    if endif.kind() != CondKind::Endif || !pp.cond(opener).kind().is_opener() {
        return false;
    }
    let mut index = opener;
    let mut taken = false;
    let mut all_dead = true;
    while index.index() < end {
        let row = pp.cond(index);
        if row.opener() != Some(opener) || matches!(row.kind(), CondKind::Else | CondKind::Endif) {
            return false;
        }
        taken |= row.outcome() == CondOutcome::Taken;
        all_dead &= row.outcome() == CondOutcome::Dead;
        let Some(next) = row.next() else { return false };
        if next.index() <= index.index() {
            return false;
        }
        index = next;
    }
    index.index() == end
        && ((taken && endif.outcome() == CondOutcome::Closes)
            || (all_dead && endif.outcome() == CondOutcome::Dead))
}
