import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
L = "crates/slip_model/src/landings.rs"
M = {
 # FR1 survivors
 "B3": [(L, "                                && c2.lo <= ie.token.lo\n                                && ie.token.hi <= c2.hi", "                                && c2.lo <= ie.token.lo")],
 "B7": [(L, "let handled_by_inner_copy = carried_reps.iter().any(|&m| {", "let handled_by_inner_copy = carried_reps.iter().take(1).any(|&m| {")],
 "B8": [(C, "            let only_ws_no_spell = !at_bol\n                && tail.iter().all(|&b| b == b' ' || b == b'\\t')\n                && self.spells.last()", "            let only_ws_no_spell = !at_bol\n                && tail.iter().all(|&b| b == b' ' || b == b'\\t' || b == b';')\n                && self.spells.last()")],
 "N2": [(C, "    fn push_bytes(&mut self, slice: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {\n        if (self.bytes.len() as u64).saturating_add(slice.len() as u64) > limit {", "    fn push_bytes(&mut self, slice: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {\n        if false && (self.bytes.len() as u64).saturating_add(slice.len() as u64) > limit {")],
 # neon's FR2 mutants (reconstructed from the handback table)
 "MF1a": [(L, "    if !set.insertions.edits.is_empty() && has_dependent(set) {\n        return Err(LayoutError::DependentWithInsertions);", "    if false && !set.insertions.edits.is_empty() && has_dependent(set) {\n        return Err(LayoutError::DependentWithInsertions);")],
 "MF1b": [(L, "    set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Dependent { .. })))\n        || set\n            .insertions", "    set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Dependent { .. })))\n        || false && set\n            .insertions")],
 "SF1": [(C, "    let mut prev = line_start - 1;\n    if prev > 0 && bytes[prev - 1] == b'\\r' {", "    if true {\n        return false;\n    }\n    let mut prev = line_start - 1;\n    if prev > 0 && bytes[prev - 1] == b'\\r' {")],
 "SF2": [(C, "            if only_ws_no_spell {\n                pending_ws = self.bytes.split_off(line_start);", "            if false && only_ws_no_spell {\n                pending_ws = self.bytes.split_off(line_start);")],
 # mine
 "C1": [(C, "if idx > 0 && preceded_by_line_splice(&out.bytes, out.bytes.len()) {", "if false && idx > 0 && preceded_by_line_splice(&out.bytes, out.bytes.len()) {")],
 "C2": [(C, "                || out.leading_insert.is_some_and(|(_, s)| s == line_start));", "                || false);")],
 "C3": [(C, "self.leading_insert = Some((prev_eol, self.bytes.len() + other_split));", "self.leading_insert = Some((prev_eol, other_split));")],
 "C4": [(C, "    let mut prev = line_start - 1;\n    if prev > 0 && bytes[prev - 1] == b'\\r' {", "    let mut prev = line_start - 1;\n    if false && prev > 0 && bytes[prev - 1] == b'\\r' {")],
 "C5": [(C, "            if spliced || started_after_code {\n                self.push_bytes(eol, limit, path)?;", "            if started_after_code {\n                self.push_bytes(eol, limit, path)?;")],
 "C6": [(C, "let shift = if hi <= split_u64 { shift1 } else { shift2 };", "let shift = if hi <= split_u64 { shift1 } else { shift1 };")],
}
name = sys.argv[1]
for f, a, b in M[name]:
    p = R / f
    s = p.read_text()
    n = s.count(a)
    if n != 1:
        sys.exit(f"{name}: {f}: pattern found {n} times")
    p.write_text(s.replace(a, b))
print("applied", name, " ".join(sorted({f for f,_,_ in M[name]})))
