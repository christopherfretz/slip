import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
# FR6: one mutant per ruling that undoes it.
M = {
 # WA-1: the `>` split allowed again at a piece boundary (any split passes).
 "I1 split at a piece boundary": [(C, "                    kind != Lex::Token || !(kiln_split(&text, lo, p, trigraphs) && one_text(lo, hi))", "                    kind != Lex::Token || !(kiln_split(&text, lo, p, trigraphs) && (one_text(lo, hi) || true))")],
 # WA-1, narrower: the same piece not required (contiguous offsets of any piece pass).
 "I2 split needs offsets only": [(C, "            if prev.is_some_and(|(p_id, p_off)| (p_id, p_off + 1) != (id, off)) {", "            if prev.is_some_and(|(_, p_off)| p_off + 1 != off) {")],
 # WA-1, narrower: contiguity not required (one piece passes).
 "I3 split needs one piece only": [(C, "            if prev.is_some_and(|(p_id, p_off)| (p_id, p_off + 1) != (id, off)) {", "            if prev.is_some_and(|(p_id, _)| p_id != id) {")],
 # SF-2: the CRLF line end read as two characters again.
 "I4 CRLF read as two characters": [(C, "            b'\\r' if bytes.get(i + 1) == Some(&b'\\n') => break,\n", "")],
}
if sys.argv[1] == "--list":
    import os
    only = os.environ.get("ONLY")
    if only:
        print("\n".join(m for m in M if m.startswith(only))); sys.exit(0)
    print("\n".join(M)); sys.exit(0)
name = sys.argv[1]
for f, a, b in M[name]:
    p = R / f
    s = p.read_text()
    n = s.count(a)
    if n != 1:
        sys.exit(f"{name}: {f}: pattern found {n} times")
    p.write_text(s.replace(a, b))
print("applied", " ".join(sorted({f for f,_,_ in M[name]})))
