#!/usr/bin/env python3
"""mut_stage2.py <worktree>: puts SLIP_MUT-switched mutants of the stage-2 conditions into the tree.
Undo with git checkout of the files it prints."""
import sys, pathlib
root = pathlib.Path(sys.argv[1]); touched = {}
def rep(f, a, b, n=1):
    p = root / f; s = touched.get(p) or p.read_text()
    assert s.count(a) == n, (f, s.count(a), a)
    touched[p] = s.replace(a, b)
F = "crates/slip_reduce/src/fold.rs"
rep(F, "struct PendingOpening<'a> {", '''pub fn mutant(name: &str) -> bool {
    std::env::var("SLIP_MUT").is_ok_and(|v| v == name)
}

struct PendingOpening<'a> {''')
rep(F, "op.acc.unnamed.iter().filter(|u| u.using_directive())", 'op.acc.unnamed.iter().filter(|u| u.using_directive() || mutant("ALLKINDS"))')
rep(F, "if !u.using_directive() || !ties.contains_key(&id) {", 'if !(u.using_directive() || mutant("ALLKINDS")) || !ties.contains_key(&id) {')
rep(F, ".filter(|(_, (_, moving))| !moving.is_empty())", '.filter(|(_, (_, moving))| !moving.is_empty() || mutant("NOMOVER"))')
rep(F, '''    if !provisional_ties.is_empty() && (options.physical_only || !round_refuses(&pending_files)) {''',
 '''    if !provisional_ties.is_empty()
        && !mutant("NOTIE")
        && ((options.physical_only && !mutant("LADDER"))
            || !round_refuses(&pending_files)
            || mutant("REFUSED"))
    {''')
rep(F, '''                barriers.remove(&MemberBarrier {
                    lo: u.lo,
                    hi: u.hi,
                    kind: BarrierKind::Unrecognised,
                });''', '''                if !mutant("BARRIER") {
                    barriers.remove(&MemberBarrier {
                        lo: u.lo,
                        hi: u.hi,
                        kind: BarrierKind::Unrecognised,
                    });
                }''')
rep(F, "found.insert(id, u.tu_local().then(|| (u.key, file.clone())));", 'found.insert(id, (u.tu_local() && !mutant("LOCAL")).then(|| (u.key, file.clone())));')
rep(F, '''    for (&id, local) in &tied {
        all_member_units.insert(id);''', '''    for (&id, local) in &tied {
        if !mutant("MEMBERS") {
            all_member_units.insert(id);
        }''')
rep(F, "at: ties.get(key).map(|t| t.staying.clone()),", 'at: ties.get(key).filter(|_| !mutant("AT")).map(|t| t.staying.clone()),')
rep(F, "let tie_held = directive_ties.iter().map(|t| t.held.len() as u64).sum();", 'let tie_held = directive_ties.iter().map(|t| if mutant("HELD") { 1 } else { t.held.len() as u64 }).sum();')
rep(F, '''    let folded = fold_passes(summary, blobs, options)?;
''', '''    let folded = if mutant("BASIS") {
        match fold_from_summary(&summary, blobs, options, &mut FoldWork::default())? {
            Folded::Done(out) => *out,
            Folded::Tied(_) => return Err(FoldError::InvalidOptions("mutant".to_owned())),
        }
    } else {
        fold_passes(summary, blobs, options)?
    };
''')
S = "crates/slip_reduce/src/survey.rs"
rep(S, "        if all.is_empty() {\n            continue;", '        if all.is_empty() || crate::fold::mutant(if head == "directive_tie" { "NOTE" } else { "NOTEPROV" }) {\n            continue;')
P = "crates/slip_cli/src/migrate_run/publication.rs"; M = "slip_reduce::fold::mutant"
rep(P, '''            readers.entry(*reader).or_default().insert("nomination_only");''', f'''            if !{M}("NOMINATION") {{
                readers.entry(*reader).or_default().insert("nomination_only");
            }}''')
rep(P, "            readers.entry(*reader).or_default().insert(NO_PRE_IMAGE_CAUSE);", f'''            if !{M}("PREIMAGE") {{
                readers.entry(*reader).or_default().insert(NO_PRE_IMAGE_CAUSE);
            }}''')
rep("crates/slip_cli/src/migrate_run/judge.rs", "let no_verdict = verdict.no_verdict();", f'let no_verdict = if {M}("JUDGED") {{ publication::NoVerdict::new() }} else {{ verdict.no_verdict() }};')
rep("crates/slip_cli/src/migrate_run/sweep.rs", "no_verdict: decision.no_verdict(),", f'no_verdict: if {M}("LADDERWIN") {{ publication::NoVerdict::new() }} else {{ decision.no_verdict() }},')
R = "crates/slip_cli/src/migrate_run.rs"
rep(R, "                final_no_verdict = Some(verdict.no_verdict());\n", f'                if !{M}("GATE") {{\n                    final_no_verdict = Some(verdict.no_verdict());\n                }}\n')
rep(R, "        if final_judged.is_some() {\n            final_no_verdict = Some(checked.verdict.no_verdict());", f'        if final_judged.is_some() && !{M}("LASTGATE") {{\n            final_no_verdict = Some(checked.verdict.no_verdict());')
rep(R, "if overlay_id.is_some() { final_no_verdict } else { Some(publication::NoVerdict::new()) };", f'if overlay_id.is_some() || {M}("NOTHING") {{ final_no_verdict }} else {{ Some(publication::NoVerdict::new()) }};')
rep(R, "    if without > 0 {\n", f'    if without > 0 && !{M}("STDOUT") {{\n')
X = "xtask/src/corpus/no_verdict.rs"
rep(X, "/// The `no_verdict=` field", '''pub fn mutant(name: &str) -> bool {
    std::env::var("SLIP_MUT").is_ok_and(|v| v == name)
}

/// The `no_verdict=` field''')
rep(X, "    match (outcome, reasons) {", '''    let keep = match outcome {
        UnitOutcome::Verified => mutant("XVER"),
        UnitOutcome::VerifiedByOutcome => mutant("XVBO"),
        UnitOutcome::Unchanged => mutant("XUNCH"),
        _ => false,
    };
    if keep {
        return (outcome, cause);
    }
    if mutant("XALL") && let Some(reasons) = reasons {
        return (UnitOutcome::Unverified, Some(format!("no_verdict:{}", reasons.join(","))));
    }
    match (outcome, reasons) {''')
rep(X, "        if total != Some(readers.len() as u64) {", '        if total != Some(readers.len() as u64) && !mutant("XTOTAL") {')
G = "xtask/src/corpus/migrate.rs"
rep(G, "if ev.clang.is_some() && outcome == earned {", 'if ev.clang.is_some() && (outcome == earned || no_verdict::mutant("XJUDGED")) {')
rep(G, "totals.unverified - withheld,", 'if no_verdict::mutant("XRESIDUE") { totals.unverified } else { totals.unverified - withheld },')
rep(G, "readers.observers().find(|id| !known.contains(id))", 'readers.observers().find(|id| !known.contains(id) && !no_verdict::mutant("XUNIT"))')
L = "crates/slip_cli/src/migrate_run/sweep/ledger.rs"
rep(L, "judged.partition(|id| unverified.contains_key(id));", f'judged.partition(|id| unverified.contains_key(id) && !{M}("LEDGER"));')
rep("crates/slip_cli/src/migrate_run/sweep/evidence.rs", "let unrejected = &previous.accepted | &previous.no_verdict;", f'let unrejected = if {M}("HARM") {{ previous.accepted.clone() }} else {{ &previous.accepted | &previous.no_verdict }};')
for p, s in touched.items():
    p.write_text(s); print(p.relative_to(root))
