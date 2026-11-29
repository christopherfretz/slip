import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
L = "crates/slip_model/src/landings.rs"
M = {
 # Q1: marks not carried through a copy (settle never sees a copy's runs).
 "D1 marks dropped in append": [(C, "        self.marks.extend(other.marks.iter().map(|&(at, m)| (at + shift, m)));\n", "")],
 # Q1: a mark lost when an expansion holds more than one run (depth 2+).
 "D2 append keeps 4 marks": [(C, "self.marks.extend(other.marks.iter().map(|&(at, m)| (at + shift, m)));", "self.marks.extend(other.marks.iter().take(4).map(|&(at, m)| (at + shift, m)));")],
 # Q1: signed shift clamped at zero (sign lost when white space is held back).
 "D3 shift unsigned": [(C, "let shift = self.bytes.len() as i64 - from as i64;", "let shift = self.bytes.len().saturating_sub(from) as i64;")],
 # Q3: close_splices writes the line ending once.
 "D4 close_splices once": [(C, "        while splice_open(&self.bytes) {", "        if splice_open(&self.bytes) {")],
 # Q3: directive check under the trigraph reading only.
 "D5 directives trigraph-on only": [(C, "let readings = [scan_directives(bytes, false), scan_directives(bytes, true)];", "let readings = [scan_directives(bytes, true), scan_directives(bytes, true)];")],
 # Q1: a landing starting exactly at a mark goes with the segment before.
 "D6 landing boundary": [(C, "            if lo >= to as u64 && to < raw.bytes.len() {", "            if lo > to as u64 && to < raw.bytes.len() {")],
 # Q1: a `\r` next byte is not a line end (CRLF omission).
 "D7 next_ends_line no CR": [(C, "|| matches!(raw.bytes.get(at), Some(b'\\n' | b'\\r'));", "|| matches!(raw.bytes.get(at), Some(b'\\n'));")],
 # Q1: after_code measured from the last landing, not the line start.
 "D8 after_code from keep": [(C, "                let after_code = ws > line_start;", "                let after_code = ws > keep;")],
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
