import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
# Re-check g's own mutants, aimed at Q1 (punctuators formed across pieces).
M = {
 # J1: one_text checks only the two bytes at the cut, not every byte of the punctuator.
 "J1 one text at the cut only": [(C, "                    kind != Lex::Token || !(kiln_split(&text, lo, p, trigraphs) && one_text(lo, hi))", "                    kind != Lex::Token || !(kiln_split(&text, lo, p, trigraphs) && one_text(p - 1, p + 1))")],
 # J2: merge_runs does not restore the source of the bytes after the merged run.
 "J2 merge loses the source after the run": [(C, "        src.push((e, self.src_at(e)));\n", "")],
 # J3: origin merges two pieces whose offsets continue, whatever their ids.
 "J3 origin ignores the piece id": [(C, "                    id == next_id && off + (at - last.0) as u64 == next_off", "                    id == id + 0 * next_id && off + (at - last.0) as u64 == next_off")],
 # J4: text() does not mark its own bytes again after a carried edit's expansion.
 "J4 own text not re-marked after an edit": [(C, "            from(out, at);\n            out.push_bytes(&file[at as usize..edit.lo as usize], limit, path)?;", "            out.push_bytes(&file[at as usize..edit.lo as usize], limit, path)?;")],
 # L: the looser rule the implementer proposed (one file, consecutive offsets, any piece). Not a mutant: for Q2.
 "L looser rule": [(C, "        self.pieces += 1;\n        let piece = self.pieces;", "        self.pieces += 1;\n        let piece = file.as_ptr() as usize;")],
}
if sys.argv[1] == "--list":
    import os
    only = os.environ.get("ONLY")
    print("\n".join(m for m in M if not only or m.startswith(only))); sys.exit(0)
name = sys.argv[1]
for f, a, b in M[name]:
    p = R / f
    s = p.read_text()
    n = s.count(a)
    if n != 1:
        sys.exit(f"{name}: {f}: pattern found {n} times")
    p.write_text(s.replace(a, b))
print("applied", " ".join(sorted({f for f,_,_ in M[name]})))
