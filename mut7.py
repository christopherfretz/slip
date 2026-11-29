import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
# Ports of the FR3 mutants (mut4d.py) whose code FR4 rewrote.
M = {
 "C1'' no splice closing between items": [(C, "                    out.push_bytes(prev, limit, path)?;\n                    out.close_splices(prev, limit, path)?;\n", "                    out.push_bytes(prev, limit, path)?;\n")],
 "C5'' no splice closing before a run": [(C, "                out.close_splices(first_eol, limit, path)?;\n", "")],
 "C1'' (SF-C) no splice closing after the last": [(C, "                out.close_splices(eol, limit, path)?;\n", "")],
 "C2'' (SF-C omit) splice_open dropped": [(C, "let write_eol = !(run.after_code && ends_line && !splice_open(&out.bytes));", "let write_eol = !(run.after_code && ends_line);")],
 "R2'' a run ending an insertion is not a line end": [(C, "                    next == Some(Mark::End)\n", "                    false\n")],
 "B2'' spaced splice in the scanner": [(C, "    while q < bytes.len() && matches!(bytes[q], b' ' | b'\\t' | 0x0b | 0x0c) {\n        q += 1;\n    }\n    match (bytes.get(q), bytes.get(q + 1)) {", "    while false && q < bytes.len() && matches!(bytes[q], b' ' | b'\\t' | 0x0b | 0x0c) {\n        q += 1;\n    }\n    match (bytes.get(q), bytes.get(q + 1)) {")],
 "T2'' one trigraph reading (off) in the checks": [(C, "    for trigraphs in [false, true] {\n        let lexed = scan(bytes,", "    for trigraphs in [false, false] {\n        let lexed = scan(bytes,")],
}
if sys.argv[1] == "--list":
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
