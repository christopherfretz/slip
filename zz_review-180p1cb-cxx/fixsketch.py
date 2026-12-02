# Apply (arg "apply") or revert (arg "revert") the reviewer's fix sketch to macro_walk.rs.
import sys, hashlib
MW = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-180p1cb/crates/slip_digest/src/macro_walk.rs"
BK = "/tmp/claude-0/-Volumes-AgentWork-slip-helper/8e88b238-831b-4b87-8be1-13432dea7854/scratchpad/macro_walk.rs.orig"
E = [
 # (b) approx: a read-only file with an influenced taken group in its own text is marked (an influenced #pragma once).
 ("""                    step_group(&mut stack, kind, here, &here_cmd, taken, ro_ctx, reads);
""", """                    step_group(&mut stack, kind, here, &here_cmd, taken, ro_ctx, reads);
                if taken && infl(&stack) && let Some(f) = ev.file && !file_nonro {
                    entered_infl.insert(f);
                }
"""),
 # (a): guard and once skips judged whatever the skipped row's context (the skipped file is read-only).
 ("""        let ro = inc.ctx == PpCtx::Unknown || ro_ctx(classes, inc.ctx, at_nonro);
        if !ro {
            continue;
        }
        if inc.computed && computed.is_none() {""", """        let ro = inc.ctx == PpCtx::Unknown || ro_ctx(classes, inc.ctx, at_nonro);
        if ro && inc.computed && computed.is_none() {"""),
]
if sys.argv[1] == "apply":
    s = open(MW).read(); open(BK, "w").write(s)
    for o, n in E:
        assert s.count(o) == 1, o[:50]; s = s.replace(o, n)
    open(MW, "w").write(s)
else:
    open(MW, "w").write(open(BK).read())
print(hashlib.sha256(open(MW, "rb").read()).hexdigest())
