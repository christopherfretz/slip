import sys, pathlib
R = pathlib.Path("/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d")
C = "crates/slip_apply/src/compose.rs"
M = {
 # MF-1: merged runs keep emission order (the WA-1 bug).
 "F1 merge unsorted": [(C, "        items.sort_by_key(|it| it.node);\n", "")],
 # MF-1: runs meeting with no byte between only (not across [ \t]).
 "F2 merge only adjacent": [(C, "        if !blank(&self.bytes[at..]) || self.spells", "        if at != self.bytes.len() || self.spells")],
 # MF-1: runs placed after a run are never merged in emit_insertions.
 "F3 emit never merges": [(C, "        let meet = out.open_at_tail();", "        let meet: Option<usize> = None;")],
 # MF-1: two files' runs merge silently.
 "F4 cross-file check off": [(C, "        if items.iter().any(|it| it.file != items[0].file) {", "        if false && items.iter().any(|it| it.file != items[0].file) {")],
 # MF-2: no clamp check.
 "F5 clamp check off": [(C, "        check_clamps(bytes, &lexed.near, &clamps)?;\n", "")],
 # MF-2: clamp check only for elements (a line ending or splice passes).
 "F6 clamp blank off": [(C, "if in_element || !blank(&bytes[c_lo as usize..c_hi as usize]) {", "if in_element {")],
 # MF-2: clamp check only for non-blank bytes (part of a comment passes).
 "F7 clamp element off": [(C, "if in_element || !blank(&bytes[c_lo as usize..c_hi as usize]) {", "if !blank(&bytes[c_lo as usize..c_hi as usize]) {")],
 # MF-2 (§4.2): a token in the insertion gap passes.
 "F8 gap token off": [(C, "            if in_gap && kind != Lex::Comment {", "            if false && in_gap && kind != Lex::Comment {")],
 # MF-2 (§4.2): an offset inside a comment, literal or token passes.
 "F9 gap across off": [(C, "            if across(g_lo) || across(g_hi) {", "            if false && (across(g_lo) || across(g_hi)) {")],
 # SF-1: `??=` not a directive.
 "F10 no ??=": [(C, "        Some(b'?') if trigraphs && bytes[i..].starts_with(b\"??=\") => return true,\n", "")],
 # SF-1: `%:` not a directive.
 "F11 no %:": [(C, "        Some(b'%') if logical(bytes, i + 1, trigraphs).is_some_and(|c| c.0 == b':') => {", "        Some(b'%') if false => {")],
 # N-2: no check after a run.
 "F12 N-2 check off": [(C, "                    && starts_directive(&raw.bytes, p)", "                    && false")],
 # N-2/H7: import lines not directives.
 "F13 no import lines": [(C, "            matches!(next, Some((_, c)) if c == b'<' || c == b'\"' || c == b':' || ident_start(c))", "            false")],
 # N-2: module lines not directives.
 "F14 no module lines": [(C, "        b\"module\" => matches!(next, Some((_, c)) if c == b':' || c == b';' || ident_start(c)),", "        b\"module\" => false,")],
 # N-2: export lines not directives.
 "F15 no export lines": [(C, "        b\"export\" => next.is_some_and(|(j, c)| {", "        b\"export\" => false && next.is_some_and(|(j, c)| {")],
 # N-2: only the trigraphs-off reading after a run.
 "F16 N-2 trigraphs off only": [(C, "    [false, true].into_iter().any(|trigraphs| {", "    [false, false].into_iter().any(|trigraphs| {")],
 # SF-2: white space after a run not skipped before the line-end test.
 "F17 ends_line no skip": [(C, "                while p < next_at && matches!(raw.bytes[p], b' ' | b'\\t') {", "                while false && p < next_at && matches!(raw.bytes[p], b' ' | b'\\t') {")],
 # SF-3 (D5 analogue): the gap/clamp/directive checks under trigraphs-on only.
 "F18 D5 trigraphs-on only": [(C, "    for trigraphs in [false, true] {", "    for trigraphs in [true, true] {")],
 # D7 analogue: `\r` after a run is not a line ending.
 "F19 D7 no CR": [(C, "                    matches!(raw.bytes[p], b'\\n' | b'\\r')", "                    matches!(raw.bytes[p], b'\\n')")],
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
