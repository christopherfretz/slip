import subprocess, sys, os, re
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185"
B = W + "/crates/slip_digest/src/tree/"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-185/mut/results.txt"
M = [
 ("N1 callee omitted", "build.rs", "                self.write_tree_ref_opt(&mut s, resolved);\n                push_child_word(&mut s, &mut children, a, \"ExprNode/CallExpr.a\");", "                let _ = resolved;\n                push_child_word(&mut s, &mut children, a, \"ExprNode/CallExpr.a\");", 1),
 ("N2 hole repeated per element", "spine.rs", "            acc = acc.mul(&Sl2::from_digest(&d));\n        }\n        acc = acc.mul(&hole_m);\n        cursor = e.min(n);", "            acc = acc.mul(&Sl2::from_digest(&d));\n        }\n        for _ in s..=e { acc = acc.mul(&hole_m); }\n        cursor = e.min(n);", 1),
 ("N3 spine hole_digest not node_hole_marker", "spine.rs", "                    vals.push(node_hole_marker(n.expr_info));\n                    continue;\n                }\n                // Rule 5", None, 0),
 ("N4a check t skipped", "spine.rs", "    if recomputed_t != expected_tree_root {", "    if false && recomputed_t != expected_tree_root {", 1),
 ("N4b check a skipped", "spine.rs", "    if recomputed_a != expected_auth_root {", "    if false && recomputed_a != expected_auth_root {", 1),
 ("N5 locate spine.places[0]", "spine.rs", "    for &p in site_places {\n        holes.push(locate_in_spine(spine, p)?);\n    }\n    let hole_trie = HoleTrie::from_holes(&holes);\n    match &spine.body {", "    for &p in site_places {\n        holes.push(locate_in_spine(spine, *spine.places.first().unwrap_or(&p))?);\n    }\n    let hole_trie = HoleTrie::from_holes(&holes);\n    match &spine.body {", 1),
 ("N6 extent out of a(n)", "merkle.rs", "e.bool(true).uv(u64::from(ext.offset)).uv(u64::from(ext.len)).bool(ext.macro_expanded);", "let _ = ext; e.bool(true);", 1),
 ("N7 pruned ignored in spine locate", "locate.rs", "                if covers_bounds(*bounds, range) {\n                    return Err(TreeError::SpineTooShallow);", "                if false && covers_bounds(*bounds, range) {\n                    return Err(TreeError::SpineTooShallow);", 1),
 ("N8 insertion at first byte inside", "locate.rs", "    if range.is_empty() {\n        e_lo < range.offset && range.offset < e_hi\n    } else {\n        e_lo <= range.offset && range.end() <= e_hi", "    if range.is_empty() {\n        e_lo <= range.offset && range.offset < e_hi\n    } else {\n        e_lo <= range.offset && range.end() <= e_hi", 1),
 ("N9 shared node memoised by identity", "build.rs", "        let mut tasks = vec![initial];\n        let mut results: Vec<TreeNode> = Vec::new();\n", "        let mut tasks = vec![initial];\n        let mut results: Vec<TreeNode> = Vec::new();\n        let mut zz_seen = std::collections::HashSet::new();\n", 1),
 ("N10 inner equal-extent chosen", "locate.rs", "    flags.written()\n        && !flags.synthetic_list()\n        && !range.is_empty()", "    false && flags.written()\n        && !flags.synthetic_list()\n        && !range.is_empty()", 1),
 ("R1 a_merkle drops bounds", "merkle.rs", "    encode_bounds(&mut e, left.bounds);\n    encode_bounds(&mut e, right.bounds);", "    let _ = (left.bounds, right.bounds);", 1),
 ("R2 a_merkle drops counts", "merkle.rs", "    e.uv(u64::from(left.count)).uv(u64::from(right.count));", "    let _ = (left.count, right.count);", 1),
 ("R3 a_merkle drops any_unknown", "merkle.rs", "    e.bool(left.any_unknown).bool(right.any_unknown);", "    let _ = (left.any_unknown, right.any_unknown);", 1),
 ("R4 a(n) drops expr_info", "merkle.rs", "            e.bool(true).digest(&info.ty).u8(info.value_category as u8);", "            let _ = info; e.bool(true);", 1),
 ("R5 a(n) drops flags", "merkle.rs", "    e.digest(shallow).u8(flags.0);", "    e.digest(shallow); let _ = flags;", 1),
 ("R6 L2R absorption off", "spine.rs", "                if n.flags.l2r_scalar()", "                if false && n.flags.l2r_scalar()", 2),
 ("R7 rule C: two covering children keep first", "locate.rs", "                if covering.is_some() {\n                    // Tie rule 4: range spells more than one node -> unaligned.\n                    return Err(TreeError::Unaligned);\n                }\n                covering = Some((i, child));", "                if covering.is_some() {\n                    continue;\n                }\n                covering = Some((i, child));", 1),
 ("R8 SL2 decode accepts invalid", "sl2.rs", "        m.is_valid().then_some(m)", "        Some(m)", 1),
 ("R9 expr hole ignores value category", "merkle.rs", "    e.digest(&info.ty).u8(info.value_category as u8);\n    tagged_digest(TAG_HOLE_EXPR", "    e.digest(&info.ty);\n    tagged_digest(TAG_HOLE_EXPR", 1),
 ("R10 rule A: implicit node returned", "locate.rs", "        // Tie rule 1: an implicit node is never a hole.\n        if !cur.flags.written() {\n            return Err(TreeError::Unaligned);\n        }\n\n        return Ok(Hole::Node { path: NodePath(path) });", "        return Ok(Hole::Node { path: NodePath(path) });", 2),
]
sel = sys.argv[1:] 
def run(cmd):
    p = subprocess.run(["bash", "-c", f"cd {W} && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-185 && timeout 1200 cargo test -p slip_digest {cmd} 2>&1"], capture_output=True, text=True)
    return p.stdout
for name, f, old, new, cnt in M:
    if sel and not any(name.startswith(s) for s in sel):
        continue
    path = B + f
    src = open(path).read()
    if name.startswith("N3"):
        # holed_spine_node (second occurrence) uses hole_digest()
        idx = [m.start() for m in re.finditer(re.escape("vals.push(node_hole_marker(n.expr_info));"), src)]
        assert len(idx) == 2, idx
        src2 = src[:idx[1]] + "vals.push(hole_digest());" + src[idx[1] + len("vals.push(node_hole_marker(n.expr_info));"):]
    else:
        c = src.count(old)
        assert c == cnt, (name, c)
        src2 = src.replace(old, new)
        if name.startswith("N9"):
            o2 = "                BuildTask::Expr { e, keep_paren, decayed } => {\n"
            assert src2.count(o2) == 1
            src2 = src2.replace(o2, o2 + "                    if !zz_seen.insert(e) { results.push(Self::make_placeholder(\"zz/memo\")); continue; }\n")
    open(path, "w").write(src2)
    try:
        out = run("--test tree_spine --no-fail-fast")
        failed = re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M)
        res = re.findall(r"test result: .*", out)
        if "error[E" in out or "could not compile" in out:
            verdict = "COMPILE-ERROR " + "\n".join(l for l in out.splitlines() if l.startswith("error"))[:400]
        elif failed:
            verdict = "KILLED by " + ", ".join(failed)
        else:
            out2 = run("--lib tree:: --no-fail-fast")
            failed2 = re.findall(r"^test (\S+) \.\.\. FAILED", out2, re.M)
            verdict = ("KILLED (lib) by " + ", ".join(failed2)) if failed2 else "SURVIVED " + " | ".join(res) + " | lib " + " | ".join(re.findall(r"test result: .*", out2))
    finally:
        subprocess.run(["git", "-C", W, "checkout", "--", "crates/slip_digest/src/tree/" + f])
    with open(LOG, "a") as fh:
        fh.write(f"{name}: {verdict}\n")
with open(LOG, "a") as fh:
    fh.write("DONE\n")
