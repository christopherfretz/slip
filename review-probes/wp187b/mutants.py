import subprocess, sys, re
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-187b"
ENV = "/Volumes/AgentWork/slip-helper/scripts/env.sh"
OUT = "/Volumes/AgentWork/slip-helper/.build/review-187/b/mut"
R = "crates/slip_digest/src/relax.rs"
OS = "crates/slip_digest/src/own_spelling.rs"
C = "crates/slip_verify/src/compare.rs"
MR = "crates/slip_model/src/relaxed.rs"
VJ = "crates/slip_cli/src/verify_job.rs"
DT = ["-p slip_digest --test relaxed"]
VT = ["-p slip_verify --test relaxed --test zz_review187b"]
M = {
 # first review's, re-applied
 "M2": ([(OS, "            lp.u8(0);\n            for &b in strict {", "            for &b in strict {")], DT),
 "M3a": ([(OS, "                    lp.u8(0);\n                    lp.count(0);\n                }\n            }\n            Fact::Oper",
              "                    lp.u8(0);\n                }\n            }\n            Fact::Oper")], DT),
 "M3b": ([(OS, "                    lp.u8(0);\n                    lp.count(0);\n                }\n            }\n            Fact::Chosen",
              "                    lp.u8(0);\n                }\n            }\n            Fact::Chosen")], DT),
 "M4": ([(R, "e.uv(0).bytes(b);", "e.uv(0); for &x in b { e.u8(x); }")], DT),
 "M5": ([(R, "        e.count(sorted.len());\n", "")], DT),
 # FR1's own, re-run
 "FR1-1": ([(C, "if alt_keys.binary_search(&key).is_ok() {", "if false {")], VT),
 "FR1-2": ([(C, "let Some(k) = e.key else {\n            return false;\n        };\n        if created.binary_search(&k).is_ok() {",
               "if e.key.is_some_and(|k| created.binary_search(&k).is_ok()) {")], VT),
 "FR1-3": ([(C, "if set_payload_digest_checked(&pre_s.elems) != Some(pre_s.payload)\n                || set_payload_digest_checked(&post_s.elems) != Some(post_s.payload)\n            {",
               "if false {")], VT),
 "FR1-11": ([(R, "let written_ok = wr.is_on() && wr.unrecorded().is_empty();", "let written_ok = wr.is_on();")],
            ["-p slip_digest --lib -- relax::", "-p slip_digest --test relaxed"]),
 "FR1-13": ([(R, "            assert!(\n                edit.start >= cursor", "            let _ = (\n                edit.start >= cursor")],
            ["-p slip_digest --lib -- relax::"]),
 # mine: ambiguity
 "A1": ([(OS, "        lp.uv(tag);\n", "")], DT),
 "A3": ([(R, "e.uv(1).bytes(p);", "e.uv(0).bytes(p);")], DT),
 # mine: Q1, Q2, Q4
 "B1": ([(C, "        keys.push(alt.alt_key);\n", "")], VT),
 "B2": ([(C, "try_step_2r(key, pk, qk, (&r, &a), alt_keys, cx", "try_step_2r(key, pk, qk, (&r, &a), &[], cx")], VT),
 "B3": ([(MR, "if refs.windows(2).any(|w| w[0] == w[1]) {", "if false {")], VT + ["-p slip_model --test relaxed"]),
 "B4": ([(C, "\n                || set_payload_digest_checked(&post_s.elems) != Some(post_s.payload)", "")], VT),
 "B5": ([(MR, "    e.count(refs.len());\n", ""), (MR, "    e.count(refs.len());\n", "")],
        VT + ["-p slip_model --test relaxed", "-p slip_digest --test relaxed", "-p slip_digest --test zz_review187b"]),
 "B6": ([(VJ, "    Relax::any_site_enabled() && has_namespace_rule(declared)\n", "    has_namespace_rule(declared)\n")],
        ["-p slip_cli --test verify_job"]),
 "B7": ([(VJ, "    let relax_on = relaxed_active(&params.declared);\n    if !relax_on {", "    let relax_on = true;\n    if !relax_on {")],
        ["-p slip_cli --test verify_job"]),
}
log = open(f"{OUT}/results.log", "a")
for name in sys.argv[1:]:
    reps, tests = M[name]
    files = sorted({f for f, _, _ in reps})
    texts = {f: open(f"{W}/{f}").read() for f in files}
    for f, old, new in reps:
        assert texts[f].count(old) >= 1, (name, old)
        texts[f] = texts[f].replace(old, new, 1)
    for f in files:
        open(f"{W}/{f}", "w").write(texts[f])
    out_all = ""
    rcs = []
    for t in tests:
        cmd = f"cd {W} && source {ENV} && cargo test {t} --no-fail-fast 2>&1" if " -- " not in t else \
              f"cd {W} && source {ENV} && cargo test {t.split(' -- ')[0]} --no-fail-fast -- {t.split(' -- ')[1]} 2>&1"
        r = subprocess.run(["bash", "-c", cmd], capture_output=True, text=True)
        out_all += f"\n===== {t} rc={r.returncode}\n" + r.stdout
        rcs.append(r.returncode)
    open(f"{OUT}/{name}.log", "w").write(out_all)
    failed = sorted(set(re.findall(r"^    (\S+)$", out_all, re.M)))
    compile_err = "error[E" in out_all or "could not compile" in out_all
    killed = any(rc != 0 for rc in rcs)
    sig = "137" if ("137" in out_all and "killed" in out_all) else ""
    log.write(f"{name} rcs={rcs} killed={killed} compile_error={compile_err} failed={failed} {sig}\n")
    log.flush()
    subprocess.run(["git", "-C", W, "checkout", "--"] + files, check=True)
log.write("DONE " + " ".join(sys.argv[1:]) + "\n")
