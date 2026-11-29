import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
L = "crates/slip_model/src/landings.rs"
RD = "crates/slip_reduce/src/lib.rs"
M = {
 # --- the FR2 re-check's mutants (mut3.py), as written, where their code still exists
 "B3": [(L, "                                && c2.lo <= ie.token.lo\n                                && ie.token.hi <= c2.hi", "                                && c2.lo <= ie.token.lo")],
 "B7": [(L, "let handled_by_inner_copy = carried_reps.iter().any(|&m| {", "let handled_by_inner_copy = carried_reps.iter().take(1).any(|&m| {")],
 "N2": [(C, "    fn push_bytes(&mut self, slice: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {\n        if (self.bytes.len() as u64).saturating_add(slice.len() as u64) > limit {", "    fn push_bytes(&mut self, slice: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {\n        if false && (self.bytes.len() as u64).saturating_add(slice.len() as u64) > limit {")],
 "MF1a": [(L, "    if !set.insertions.edits.is_empty() && has_dependent(set) {\n        return Err(LayoutError::DependentWithInsertions);", "    if false && !set.insertions.edits.is_empty() && has_dependent(set) {\n        return Err(LayoutError::DependentWithInsertions);")],
 "MF1b": [(L, "    set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Dependent { .. })))\n        || set\n            .insertions", "    set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Dependent { .. })))\n        || false && set\n            .insertions")],
 # --- analogues of mut3.py's mutants whose code FR3 replaced
 "B8'": [(C, "while ws > keep && matches!(out.bytes[ws - 1], b' ' | b'\\t') {", "while ws > keep && matches!(out.bytes[ws - 1], b' ' | b'\\t' | b';') {")],
 "SF1'": [(C, "pub(crate) fn splice_open(bytes: &[u8]) -> bool {\n", "pub(crate) fn splice_open(bytes: &[u8]) -> bool {\n    if bytes.len() < usize::MAX {\n        return false;\n    }\n")],
 "SF2'": [(C, "let pending_ws = out.bytes.split_off(ws);\n                let after_code = ws > line_start;", "let ws = out.bytes.len();\n                let pending_ws = out.bytes.split_off(ws);\n                let after_code = ws > line_start;")],
 "C1'": [(C, "                if let Some(eol) = run.eol.take() {\n                    out.push_bytes(eol, limit, path)?;\n                    out.close_splices(eol, limit, path)?;", "                if let Some(eol) = run.eol.take() {\n                    out.push_bytes(eol, limit, path)?;")],
 "C4'": [(C, "        [.., b'\\r', b'\\n'] | [.., b'\\n', b'\\r'] => i -= 2,\n", "")],
 "C5'": [(C, "                if after_code {\n                    out.push_bytes(eol, limit, path)?;\n                }\n                out.close_splices(eol, limit, path)?;", "                if after_code {\n                    out.push_bytes(eol, limit, path)?;\n                }")],
 "C6'": [(C, "let keep = out.spells.last().map_or(0, |s| s.1 as usize).max(line_start);", "let keep = line_start;")],
 # --- one per FR3 ruling (and the hardening that came with them)
 "A1 (SF-A,N-1,N-2)": [(C, "                }\n            }\n        }\n        Ok(out)\n    }\n\n    /// Appends the text of", "                }\n            }\n        }\n        if !out.marks.is_empty() {\n            out = settle(&out, limit, path)?;\n        }\n        Ok(out)\n    }\n\n    /// Appends the text of")],
 "B1 (SF-B)": [(C, "    while i > 0 && matches!(bytes[i - 1], b' ' | b'\\t' | 0x0b | 0x0c) {", "    while false && i > 0 && matches!(bytes[i - 1], b' ' | b'\\t' | 0x0b | 0x0c) {")],
 "B2 (SF-B dir)": [(C, "        while q < n && matches!(bytes[q], b' ' | b'\\t' | 0x0b | 0x0c) {", "        while false && q < n && matches!(bytes[q], b' ' | b'\\t' | 0x0b | 0x0c) {")],
 "C1 (SF-C)": [(C, "                    out.push_bytes(eol, limit, path)?;\n                }\n                out.close_splices(eol, limit, path)?;\n                out.push_bytes(&run.pending_ws, limit, path)?;", "                    out.push_bytes(eol, limit, path)?;\n                }\n                out.push_bytes(&run.pending_ws, limit, path)?;")],
 "C2 (SF-C omit)": [(C, "if !(run.after_code && next_ends_line && !splice_open(&out.bytes)) {", "if !(run.after_code && next_ends_line) {")],
 "D1 (SF-D)": [(L, "                (ie.at, ie.side, ie.rank)\n            });\n        }\n        for (idx, ie) in ins_ed.iter().enumerate() {", "                (ie.at.clamp(c.lo, c.hi), ie.side, ie.rank)\n            });\n        }\n        for (idx, ie) in ins_ed.iter().enumerate() {")],
 "R1 (runs meet)": [(C, "if matches!(raw.marks.get(k), Some(&(a, Mark::Open(_))) if a == at) {", "if false && matches!(raw.marks.get(k), Some(&(a, Mark::Open(_))) if a == at) {")],
 "R2 (next is End)": [(C, "let next_ends_line = matches!(raw.marks.get(k), Some(&(a, Mark::End(_))) if a == at)", "let next_ends_line = false")],
 "F1 (float after code)": [(C, "let pending_ws = out.bytes.split_off(ws);\n                let after_code = ws > line_start;", "let ws = if ws == line_start { ws } else { out.bytes.len() };\n                let pending_ws = out.bytes.split_off(ws);\n                let after_code = ws > line_start;")],
 "T1 (??/)": [(C, "    bytes[..i].ends_with(b\"\\\\\") || bytes[..i].ends_with(b\"??/\")", "    bytes[..i].ends_with(b\"\\\\\")")],
 "T2 (dir ??/)": [(C, "let readings = [scan_directives(bytes, false), scan_directives(bytes, true)];", "let readings = [scan_directives(bytes, false), scan_directives(bytes, false)];")],
 "CR1 (lone CR)": [(C, "        [.., b'\\n' | b'\\r'] => i -= 1,", "        [.., b'\\n'] => i -= 1,")],
 "CR2 (dir lone CR)": [(C, "        if b == b'\\n' || b == b'\\r' {\n            i += 1;\n            at_bol = true;", "        if b == b'\\n' {\n            i += 1;\n            at_bol = true;")],
 "N3": [(L, "    fn refuse_insertions(&self) -> Result<(), LayoutError> {\n        if self.inserts() == 0 {", "    fn refuse_insertions(&self) -> Result<(), LayoutError> {\n        if true || self.inserts() == 0 {")],
 "N4": [(RD, "    if set.state == slip_model::editset::SetState::Accepted\n        && !set.insertions.edits.is_empty()", "    if false && set.state == slip_model::editset::SetState::Accepted\n        && !set.insertions.edits.is_empty()")],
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
