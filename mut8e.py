import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
M = {
 # Q1: runs merge across a splice (`\` and a line ending count as blank for the merge).
 "E1 merge across splice": [(C, "        if !blank(&self.bytes[at..]) || self.spells", "        if !self.bytes[at..].iter().all(|&b| matches!(b, b' ' | b'\\t' | b'\\\\' | b'\\n')) || self.spells")],
 # Q1 (§4.2): the gap rule's comment check off: a gap end inside a comment passes.
 "E2 gap across a comment passes": [(C, "            if across(g_lo) || across(g_hi) || across(ie.token.lo) || across(ie.token.hi) {", "            if (across(g_lo) || across(g_hi) || across(ie.token.lo) || across(ie.token.hi)) && kind != Lex::Comment {")],
 # Q1 (§4.2): a comment opener is not read through a splice.
 "E3 comment opener not through splices": [(C, "    let (second, mut j) = logical(bytes, i + 1, trigraphs)?;", "    let (second, mut j) = bytes.get(i + 1).map(|&c| (c, i + 2))?;")],
 # Q1 (N-2): `module` is a directive keyword whatever follows.
 "E4 module always a directive": [(C, "        b\"module\" => matches!(next, Some((_, c)) if c == b':' || c == b';' || ident_start(c)),", "        b\"module\" => true,")],
 # Q1 (N-2): the check also after a run at a line start.
 "E5 N-2 check at line starts too": [(C, "                    && !run.was_bol\n", "")],
 # Q1 (N-2): `#` after a `/* */` at the start of the text after a run is not seen.
 "E6 next_token stops at a block comment": [(C, "                Some((end, _)) if logical(bytes, i + 1, trigraphs).map(|c| c.0) == Some(b'*') => {\n                    i = end;\n                }", "                Some((_, _)) if logical(bytes, i + 1, trigraphs).map(|c| c.0) == Some(b'*') => {\n                    return None;\n                }")],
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
