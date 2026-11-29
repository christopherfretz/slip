import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
# FR5: one mutant per ruling that undoes it, and the new code's parts.
M = {
 # MF-1: runs sorted by claim across source gaps (the FR4 behaviour).
 "G1 sort across gaps": [(C, "            let to = from + items[from..].iter().take_while(|it| (it.file, it.gap) == key).count();", "            let _ = key;\n            let to = items.len();")],
 # MF-1: a merged second run's `after` tokens not moved with it.
 "G2 second-run anchor not moved": [(C, "                *tok = tok.and_then(|(back, len)| Some((back.checked_sub(moved)?, len)));", "                *tok = tok.and_then(|(back, len)| Some((back, len + 0 * moved)));")],
 # MF-2: the post-image context check off.
 "G3 context check off": [(C, "            check_contexts(&post, path)?;\n", "")],
 # MF-2: the post-image context check under the trigraphs-off reading only.
 "G4 context check trigraphs off only": [(C, "    for trigraphs in [false, true] {\n        let lexed = scan(&text,", "    for trigraphs in [false, false] {\n        let lexed = scan(&text,")],
 # MF-2: a run strictly inside a token of the post-image passes.
 "G5 context token join passes": [(C, "                    kind != Lex::Token || !(kiln_split(&text, lo, p, trigraphs) && one_text(lo, hi))", "                    kind != Lex::Token")],
 # SF-1: punctuators lexed one character at a time (no maximal munch).
 "G6 punctuator edge check off": [(C, "        let end = punctuator_end(bytes, i, trigraphs);", "        let end = punctuator_end(bytes, i, trigraphs).min(i + 1);")],
 # SF-1: bound-token ends not checked (only the gap's).
 "G7 token ends not checked": [(C, "            if across(g_lo) || across(g_hi) || across(ie.token.lo) || across(ie.token.hi) {", "            if across(g_lo) || across(g_hi) {")],
 # SF-1: Kiln's `>` splits not excepted.
 "G8 no Kiln split": [(C, "                    && !(kind == Lex::Token && kiln_split(bytes, e_lo, x, trigraphs))", "")],
 # SF-1: an empty gap inside a split `>>` counted as a token between.
 "G9 empty gap in a token": [(C, "            let in_gap = e_lo < g_hi && e_hi > g_lo && g_lo < g_hi;", "            let in_gap = e_lo < g_hi && e_hi > g_lo;")],
 # SF-1: UCNs not read as identifier characters.
 "G10 no UCN identifiers": [(C, "        if ident_start(b) || ucn_end(bytes, i, trigraphs).is_some() {", "        if ident_start(b) {")],
 # MF-2 variant: `??/` not an escape in a literal.
 "G11 no trigraph escape in literals": [(C, "            b'\\\\' => match pchar(bytes, next, trigraphs) {", "            b'\\\\' if false => match pchar(bytes, next, trigraphs) {")],
 # SF-3: raw strings not read.
 "G12 raw strings not read": [(C, "            let raw_prefix = matches!(&word[..len.min(8)], b\"R\" | b\"uR\" | b\"UR\" | b\"LR\" | b\"u8R\");", "            let raw_prefix = false && matches!(&word[..len.min(8)], b\"R\" | b\"uR\" | b\"UR\" | b\"LR\" | b\"u8R\");")],
 # MF-2: a copy between an `after` insertion's bound token and its run makes the token unknown (the FR5-before-c02004 behaviour).
 "G13 anchor unknown across a copy": [(C, "        (s_lo <= lo && hi <= s_hi).then(|| self.skeleton - (at + hi - s_lo))", "        (k + 1 == self.stretches.len() && s_lo <= lo && hi <= s_hi).then(|| self.skeleton - (at + hi - s_lo))")],
 # MF-2: what a copy writes not measured.
 "G14 copies not measured": [(C, "            own.skeleton += x.skeleton_len();", "            own.skeleton += 0 * x.skeleton_len();")],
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
