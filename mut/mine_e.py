# Re-check e's own mutants (Q1-Q3). Usage: mine_e.py KEY (run in the worktree).
import sys
R='crates/slip_digest/src/reach.rs'
T='crates/slip_digest/tests/reach.rs'
O='crates/slip_digest/src/operands.rs'
M={
 # Q1: the tripwire matched by unit only (any node of the tripwire's unit passes)
 'E1-trip-unit-only': (T, """        .filter(|(k, _)| !KILN_K1_TRIPWIRE.contains(&k.as_str()))""",
  """        .filter(|(k, _)| {
            !KILN_K1_TRIPWIRE.iter().any(|t| {
                t.split_once(" unit=").map(|x| x.1) == k.split_once(" unit=").map(|x| x.1)
            })
        })"""),
 # Q2: name_lo recorded only for unqualified names
 'E2-site9-unqualified-only': (O, """    let lo = w.ast.written_refs.name_lo(r);
    w.record_site9(lo, unit);""", """    let lo = w.ast.written_refs.name_lo(r);
    if w.ast.written_refs.qualified_lo(r) == lo {
        w.record_site9(lo, unit);
    }"""),
 # Q3: the depth bound silently passes (include_chain keeps the partial chain)
 'E3-chain-bound-passes': (R, """        cur = inc;
    }
    None
}""", """        cur = inc;
    }
    Some(chain)
}"""),
 # Q3: locator-broken counted but not refused
 'E4-broken-counted-not-refused': (R, """            counts.locator_broken = 1;
            REACH_LOCATOR_BROKEN""", """            counts.locator_broken = 1;
            return counts;"""),
 # Q3: a skipped (Derived) owner's unrecordable extent does not break the locator
 'E5-skipped-unrecordable-ignored': (R, """                for ext in ast.decl_extents.rows_of(d) {
                    has_extent_row = true;
                    for span in extent_spans(ext) {
                        broken |= !record_locator_span(
                            sm,
                            span.lo,
                            span.hi,
                            LocateHit::Skipped,""", """                for ext in ast.decl_extents.rows_of(d) {
                    has_extent_row = true;
                    for span in extent_spans(ext) {
                        let _ = !record_locator_span(
                            sm,
                            span.lo,
                            span.hi,
                            LocateHit::Skipped,"""),
 # Q3 (N2): include_chain's bound split from the outward search's (8)
 'E6-chain-bound-split': (R, """    let mut cur = loc;
    for _ in 0..MAX_INCLUDE_DEPTH {
        chain.push(inclusion_pos(sm, cur)?);""", """    let mut cur = loc;
    for _ in 0..8 {
        chain.push(inclusion_pos(sm, cur)?);"""),
}
k=sys.argv[1]
f,a,b=M[k]
s=open(f).read()
assert s.count(a)==1, (k, s.count(a))
open(f,'w').write(s.replace(a,b))
print(f)
