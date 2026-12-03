import sys
p = sys.argv[1]; name = sys.argv[2]
s = open(p).read()
M = {
 "off": [("if !uncovered {\n                    continue;\n                }", "if true || !uncovered {\n                    continue;\n                }")],
 "pins_direct": [(".extend(subtree_movers[r].iter().copied());\n                for &b in subtree {", ".extend(direct_movers[r].iter().map(|m| m.key));\n                for &b in subtree {")],
 "dskip_revert": [("} else if total_movers[i] == 0 {", "} else if total_movers[i] == 0 && !ordered[i].1.barriers.iter().any(|b| b.kind == BarrierKind::SkippedGroup) {")],
 "runs_kept": [("                for &b in subtree {\n                    block_refused[b] = true;\n                    runs_all[b].clear();\n                }\n                stay_not_honoured_roots += 1;", "                for &b in subtree {\n                    block_refused[b] = true;\n                }\n                stay_not_honoured_roots += 1;")],
 "cov_key": [("&& runs_all[b].iter().any(|run| run.lo <= m.lo && m.hi <= run.hi))", "&& runs_all.iter().any(|rs| rs.iter().any(|run| run.keys.contains(&m.key))))")],
 "o1_skip_refused_root": [("if root_of[r] != r || dispositions[r] == BlockDisposition::AllStayers {", "if root_of[r] != r || dispositions[r] == BlockDisposition::AllStayers || block_refused[r] {")],
 "o2_direct_only": [("let uncovered = subtree.iter().any(|&b| {", "let uncovered = [r].iter().any(|&b| {")],
}
for a, b in M[name]:
    assert s.count(a) == 1, (name, a, s.count(a))
    s = s.replace(a, b)
open(p, "w").write(s)
print("applied", name)
