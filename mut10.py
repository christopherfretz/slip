import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
# Re-check f's own mutants.
M = {
 # H1: the stretch key compares files only (gaps ignored).
 "H1 gap key file only": [(C, "            let key = (items[from].file, items[from].gap);\n            let to = from + items[from..].iter().take_while(|it| (it.file, it.gap) == key).count();", "            let key = items[from].file;\n            let to = from + items[from..].iter().take_while(|it| it.file == key).count();")],
 # H2: the post-image context check under the trigraphs-on reading only.
 "H2 context check trigraphs on only": [(C, "    for trigraphs in [false, true] {\n        let lexed = scan(&text,", "    for trigraphs in [true, true] {\n        let lexed = scan(&text,")],
 # H3: the `>` split allowance widened to a cut after any `>` of the punctuator.
 "H3 kiln split any greater": [(C, "    let (x, mut i) = (x as usize, lo as usize);\n    while let Some((b'>', next))", "    if bytes[lo as usize..(x as usize).min(bytes.len())].contains(&b'>') {\n        return true;\n    }\n    let (x, mut i) = (x as usize, lo as usize);\n    while let Some((b'>', next))")],
 # H4: a copy measured by its source bytes, not by what it writes.
 "H4 copy measured by source bytes": [(C, "            own.skeleton += x.skeleton_len();", "            own.skeleton += edit.hi - edit.lo;")],
 # H5: a run at a directive's end with its after token inside passes.
 "H5 directive end token not checked": [(C, "                && (p < d_hi || token_in(d_lo, d_hi))", "                && (p < d_hi || 0 * d_hi > 0)")],
 # H6: tabs do not join two offsets into one source gap.
 "H6 tab not in source gap": [(C, "    while s > 0 && matches!(file[s - 1], b' ' | b'\\t') {\n        s -= 1;", "    while s > 0 && matches!(file[s - 1], b' ') {\n        s -= 1;")],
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
