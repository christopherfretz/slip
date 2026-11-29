import subprocess, sys, os, re, time
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185"
B = W + "/crates/slip_digest/src/tree/"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-185/c/mut/results.txt"
# name, [(file, old, new, count)]
U = "union_bounds(extent.map(RelExtent::bounds), children_bounds)"
M = [
 ("C1 a(n) commits node bounds (extent U children), not children bounds", [
   ("merkle.rs", "        AuthChildren {\n            root: &auth_children_root,\n            bounds: children_bounds,", "        AuthChildren {\n            root: &auth_children_root,\n            bounds: union_bounds(extent.map(RelExtent::bounds), children_bounds),", 1),
   ("merkle.rs", "            AuthChildren {\n                root: &auth_children_root,\n                bounds: children_bounds,", "            AuthChildren {\n                root: &auth_children_root,\n                bounds: union_bounds(n.extent.map(RelExtent::bounds), children_bounds),", 1),
   ("merkle.rs", "                    AuthChildren {\n                        root: &auth_children_root,\n                        bounds: children_bounds,", "                    AuthChildren {\n                        root: &auth_children_root,\n                        bounds: union_bounds(n.extent.map(RelExtent::bounds), children_bounds),", 1),
 ]),
 ("C2 FullTree head bound uses remaining/34", [("wire.rs", "pub(crate) const MIN_TREE_NODE_BYTES: usize = 35;", "pub(crate) const MIN_TREE_NODE_BYTES: usize = 34;", 1)]),
 ("C3 places count bound dropped (items and bytes)", [("wire.rs", "if place_count > lim.items || place_count > dec.remaining() / MIN_PLACE_BYTES {", "if false {", 1)]),
 ("C4 MAX_TREE_NESTING checked after the re-entry", [("build.rs",
   "        if self.nesting >= MAX_TREE_NESTING {\n            self.note_cause(Some(Cause::Unaccounted(\"tree/nesting-limit\")));\n            return Self::make_placeholder(\"nesting/limit\");\n        }\n        self.nesting += 1;\n        let node = self.run_task_loop(initial);\n        self.nesting -= 1;\n        node",
   "        self.nesting += 1;\n        let node = self.run_task_loop(initial);\n        self.nesting -= 1;\n        if self.nesting >= MAX_TREE_NESTING {\n            self.note_cause(Some(Cause::Unaccounted(\"tree/nesting-limit\")));\n            return Self::make_placeholder(\"nesting/limit\");\n        }\n        node", 1)]),
 ("C5 leaf rule accepts a count-2 block (gap and run insertion)", [("locate.rs", "insert_pos.offer(at, *count == 1);", "insert_pos.offer(at, *count <= 2);", 2)]),
 ("C6 lexical_ctx written only on the entity root again", [
   ("build.rs", "        crate::decl_scope::lexical(self.w, s, d);\n", "        if is_root {\n            crate::decl_scope::lexical(self.w, s, d);\n        }\n", 1),
   ("build.rs", "    fn expand_decl_cold(\n        &mut self,\n        s: &mut Stream,\n", "    fn expand_decl_cold(\n        &mut self,\n        s: &mut Stream,\n        is_root: bool,\n", 1),
   ("build.rs", "self.expand_decl_cold(&mut s, d, e,", "self.expand_decl_cold(&mut s, is_root, d, e,", 1),
 ]),
 ("C7 builder does not expand the insertion-index child", [("spine.rs", "                            expand.extend(ans.pos);", "                            let _ = ans.pos;", 1)]),
 ("C8 pruned decode cost: Leaf node at d, not d+1", [("wire.rs", "                    SpineMerkle::Leaf(c) => stack.push(Item::Node(c, d + 1)),", "                    SpineMerkle::Leaf(c) => stack.push(Item::Node(c, d)),", 1)]),
]

_src = open("/Volumes/AgentWork/slip-helper/.build/impl-185-fr2/mut/mutants.py").read()
_ns = {}
exec(_src[_src.index("M = ["):_src.index("sel = sys.argv")], _ns)
for _name, _f, _old, _new, _cnt in _ns["M"]:
    if _old is None or _name.startswith(("N3", "N9", "M-WA2b", "M-WA2c")):
        continue
    if _name.startswith("LR2"):
        _old = "        if !e_exact {\n            return Err(TreeError::SpineTooShallow);"
        _new = "        if false && !e_exact {\n            return Err(TreeError::SpineTooShallow);"
    M.append(("I:" + _name, [(_f, _old, _new, _cnt)]))
sel = sys.argv[1:]
def run(cmd):
    p = subprocess.run(["bash", "-c", f"cd {W} && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1 && export SLIP_TEST_ROOT=/build/slip-helper/zz-185c && timeout 1500 cargo test -p slip_digest {cmd} 2>&1"], capture_output=True, text=True)
    return p.stdout + p.stderr
def verdict_of(out, where):
    failed = [f for f in re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M) if "zz" not in f]
    if "error[E" in out or "could not compile" in out:
        return "COMPILE-ERROR " + " ".join(l for l in out.splitlines() if l.startswith("error"))[:300]
    if failed:
        return f"KILLED ({where}) by " + ", ".join(failed)
    if "overflowed its stack" in out or "SIGABRT" in out or "signal: " in out:
        started = re.findall(r"^test (\S+) \.\.\. ", out, re.M)
        return f"KILLED ({where}) by abort (stack overflow); finished before it: {len(started)} tests; last lines: " + " | ".join(out.strip().splitlines()[-3:])[:300]
    if "test result: ok" not in out:
        return f"KILLED ({where}) other: " + " | ".join(out.strip().splitlines()[-3:])[:300]
    return None
for name, edits in M:
    if sel and not any(name.startswith(s + " ") for s in sel):
        continue
    files = sorted(set(f for f, *_ in edits))
    try:
        for f, old, new, cnt in edits:
            path = B + f
            src = open(path).read()
            c = src.count(old)
            assert c == cnt, (name, f, c)
            open(path, "w").write(src.replace(old, new))
        t0 = time.time()
        order = os.environ.get("ZZ_ORDER", "tree_spine,lib,corpus").split(",")
        cmds = {"tree_spine": "--test tree_spine --no-fail-fast", "lib": "--lib tree:: --no-fail-fast", "corpus": "--test tree_spine_corpus --no-fail-fast"}
        v = None
        for o in order:
            out = run(cmds[o])
            v = verdict_of(out, o)
            if v is not None:
                break
        if v is None:
            v = "SURVIVED"
        v += f" [{time.time()-t0:.0f}s]"
    finally:
        for f in files:
            subprocess.run(["git", "-C", W, "checkout", "--", "crates/slip_digest/src/tree/" + f])
    with open(LOG, "a") as fh:
        fh.write(f"{name}: {v}\n")
with open(LOG, "a") as fh:
    fh.write("DONE\n")
