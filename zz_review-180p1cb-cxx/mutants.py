# Mutant runner for WP-180 P1c. One mutant at a time: patch, run the whole
# `rules` test binary (--no-fail-fast), record the failing tests, restore.
import hashlib, subprocess, sys, json, re
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-180p1cb"
MW = WT + "/crates/slip_digest/src/macro_walk.rs"
IN = WT + "/crates/slip_kiln/src/inclusions.rs"
OUT = "/tmp/claude-0/-Volumes-AgentWork-slip-helper/8e88b238-831b-4b87-8be1-13432dea7854/scratchpad/mut"
U9_INC_OLD = """            PpInc {
                ctx: slots.ctx(slot),
                at: file_of(slot, raw),
                file: inc.file,
                computed,
                skipped_guard,
                guard,
            }"""
U9_INC_NEW = """            let op_file: Option<FileId> = record
                .reads(IncIx::from_index(i))
                .iter()
                .filter_map(|r| r.def())
                .find_map(|d| {
                    let h = record.def(d).hash;
                    if h.is_valid() { sm.offset_of(sm.expansion_loc(h)).map(|(f, _)| f) } else { None }
                });
            PpInc {
                ctx: slots.ctx(slot),
                at: file_of(slot, raw),
                file: inc.file,
                computed,
                skipped_guard,
                guard,
                op_file,
            }"""
M = [
 ("R2", "G2 hit exempt for the own file", [(MW, """        if n.evented || r.state {
            own = true;
            own_exempt = true;
        }""", """        if n.evented || r.state {
            own = true;
            own_exempt |= n.evented;
        }""")]),
 ("R3", "G3 only for an entered or malformed row", [(IN, "let computed = inc.kind != IncKind::Embed\n", "let computed = inc.kind != IncKind::Embed\n                && matches!(inc.outcome, IncOutcome::Entered { .. } | IncOutcome::Malformed)\n")]),
 ("R4", "G4 (guard) ignores an unordered stream", [(MW, "            && (stream.unordered || g.is_none_or", "            && (false || g.is_none_or")]),
 ("R4o", "G4 (once) ignores an unordered stream", [(MW, "(stream.unordered || entered_infl.contains(&f))", "(false || entered_infl.contains(&f))")]),
 ("G4once", "G4 once/import skips off", [(MW, "        if inc.outcome == PpIncOutcome::SkippedOnce\n            && once.is_none()", "        if false\n            && once.is_none()")]),
 ("IncOff", "Inc marking off", [(MW, "                    entered_infl.insert(f);", "                    let _ = f;")]),
 ("IncAll", "Inc marks without influence", [(MW, "                if here\n                    && let Some(inc)", "                if let Some(inc)")]),
 ("File", "G2 ignores __FILE__", [(IN, "    Builtin::File,\n", "    Builtin::Counter,\n")]),
 ("FileName", "G2 ignores __FILE_NAME__", [(IN, "    Builtin::FileName,\n", "    Builtin::Counter,\n")]),
 ("BaseFile", "G2 ignores __BASE_FILE__", [(IN, "    Builtin::BaseFile,\n", "    Builtin::Counter,\n")]),
 ("U6", "G2 ignores __LINE__", [(IN, "    Builtin::Line,\n", "    Builtin::Counter,\n")]),
 ("U7", "G2 ignores __INCLUDE_LEVEL__", [(IN, "    Builtin::IncludeLevel,\n", "    Builtin::Counter,\n")]),
 ("U12", "G4 (guard) off", [(MW, "        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n            && guard.is_none()", "        if let PpIncOutcome::SkippedGuard(g) = inc.outcome\n            && false")]),
 ("OnceOwned", "once rule and Inc marking take owned files too", [(MW, "                    && !(classes.file_nonro)(f)\n                {\n                    entered_infl.insert(f);", "                {\n                    entered_infl.insert(f);"), (MW, "                !(classes.file_nonro)(f) && (stream.unordered || entered_infl.contains(&f))", "                (stream.unordered || entered_infl.contains(&f))")]),
 ("IncNonro", "Inc marks entries made from an owned file (nonro, not here)", [(MW, "                if here\n                    && let Some(inc)", "                if nonro\n                    && let Some(inc)")]),
 ("StateAnyDef", "G2 state read of any definition of the name, not only the builtin", [(IN, "def.source == DefSource::Builtin && state.contains", "state.contains")]),
]
sha = lambda p: hashlib.sha256(open(p, "rb").read()).hexdigest()
orig = {MW: open(MW).read(), IN: open(IN).read()}
base = {p: sha(p) for p in orig}
only = sys.argv[1:]
rows = []
for mid, desc, edits in M:
    if only and mid not in only:
        continue
    texts = dict(orig)
    for f, old, new in edits:
        assert texts[f].count(old) == 1, (mid, f, texts[f].count(old), old[:60])
        texts[f] = texts[f].replace(old, new)
    try:
        for f in orig:
            open(f, "w").write(texts[f])
        cmd = (f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh && "
               f"SLIP_TEST_ROOT=/build/slip-helper/zz-review-180p1cb cargo test -p slip_digest --test rules --test zz_review-180p1cb --no-fail-fast")
        r = subprocess.run(["bash", "-c", cmd], capture_output=True, text=True)
        out = r.stdout + r.stderr
        open(f"{OUT}/{mid}.log", "w").write(out)
        failed = re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M)
        fixtures = re.findall(r"^(rules/\S+):", out, re.M)
        compiled = "test result:" in out
    finally:
        for f in orig:
            open(f, "w").write(orig[f])
    restored = all(sha(p) == base[p] for p in orig)
    row = {"id": mid, "desc": desc, "compiled": compiled, "failed": failed, "fixtures": fixtures, "restored": restored}
    rows.append(row)
    print(json.dumps(row), flush=True)
    assert restored
json.dump(rows, open(f"{OUT}/result{'-' + '-'.join(only) if only else ''}.json", "w"), indent=1)
