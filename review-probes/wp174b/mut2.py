import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174b")
C = "crates/slip_apply/src/compose.rs"
L = "crates/slip_model/src/landings.rs"
M = {
 # first review's survivors / not run
 "D4": [(C, "if record_spells && let Some(key) = key {", "if record_spells && let Some(key) = key && e < lay.edits() {")],
 "X1": [("crates/slip_reduce/src/outcome.rs", "        if keep.is_empty() {\n            InsertOutcome::Live", "        if true {\n            InsertOutcome::Live")],
 "X5": [("crates/slip_reduce/src/geometry.rs", "            his.last_above(r, pos).map(|q| ord[q])", "            his.last_above(r, pos.saturating_sub(1)).map(|q| ord[q])")],
 "X2": [("crates/slip_reduce/src/set.rs", "if !self.live_inserts.is_empty() && !blocking.is_empty() {", "if false && !blocking.is_empty() {")],
 "D5": [("crates/slip_verify/src/conclude.rs", "if residue || set.has_refusals() ||", "if residue || !set.refusals.is_empty() ||")],
 "D6": [("crates/slip_verify/src/conclude.rs", "!= Category::Mention) || set.has_refusals();", "!= Category::Mention) || !set.refusals.is_empty();")],
 # FR1 fixes reverted
 "W1": [(L, "&& copies[copy_at[m]..copy_at[m + 1]].iter().any(|c2| {", "&& copies.iter().any(|c2| {")],
 "S1": [(C, "if let Some(eol) = other.leading_insert_eol {", "if let Some(eol) = other.leading_insert_eol.filter(|_| false) {")],
 "S3a": [("crates/slip_model/src/formats/editset.rs", "        if e.subjects.is_empty() {\n            return Some((Loc::InsertSubjects(i), \"an insertion edit has no subjects\"));", "        if false {\n            return Some((Loc::InsertSubjects(i), \"an insertion edit has no subjects\"));")],
 "S3b": [("crates/slip_model/src/formats/editset.rs", "        if e.observers == 0 {", "        if false {")],
 "S3c": [("crates/slip_model/src/formats/editset.rs", "        if e.votes < e.observers {", "        if false {")],
 "N1": [("crates/slip_reduce/src/set.rs", "let out = insert_site(&s, claims, &observed, cx.selected);\n        self.sites += 1;", "let out = insert_site(&s, claims, &observed, cx.selected);")],
 "N2": [(C, "    fn push_bytes(&mut self, slice: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {\n        if (self.bytes.len() as u64).saturating_add(slice.len() as u64) > limit {", "    fn push_bytes(&mut self, slice: &[u8], limit: u64, path: &[u8]) -> Result<(), ApplyError> {\n        if false && (self.bytes.len() as u64).saturating_add(slice.len() as u64) > limit {")],
 # mine (Q1/Q2)
 "B1": [(L, "if token_replaced && carried_anywhere[idx] {", "if token_replaced {")],
 "B2": [(L, "if carried_reps.iter().any(|&m| ed[m].lo < ie.at && ie.at < ed[m].hi) {", "if carried_reps.iter().any(|&m| ed[m].lo <= ie.at && ie.at < ed[m].hi) {")],
 "B3": [(L, "                                && c2.lo <= ie.token.lo\n                                && ie.token.hi <= c2.hi", "                                && c2.lo <= ie.token.lo")],
 "B4": [(C, "        if let Some(eol) = other.leading_insert_eol {\n            let line_start", "        let pre_len = self.bytes.len() as u64;\n        if let Some(eol) = other.leading_insert_eol {\n            let line_start"),
        (C, "            let shift = self.bytes.len() as u64;\n            self.spells.extend(other.spells", "            let shift = pre_len;\n            self.spells.extend(other.spells")],
 "B5": [(C, "        } else if in_expansion && line_start == 0 {\n            // An expansion buffer", "        } else if in_expansion && false {\n            // An expansion buffer")],
 "B6": [(C, "            } else if in_expansion && line_start == 0 {\n                self.leading_insert_eol.get_or_insert(eol);", "            } else if false {\n                self.leading_insert_eol.get_or_insert(eol);")],
 "B7": [(L, "let handled_by_inner_copy = carried_reps.iter().any(|&m| {", "let handled_by_inner_copy = carried_reps.iter().take(1).any(|&m| {")],
 "B8": [(C, "            let only_ws_no_spell = !at_bol\n                && tail.iter().all(|&b| b == b' ' || b == b'\\t')\n                && self.spells.last()", "            let only_ws_no_spell = !at_bol\n                && tail.iter().all(|&b| b == b' ' || b == b'\\t' || b == b';')\n                && self.spells.last()")],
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
