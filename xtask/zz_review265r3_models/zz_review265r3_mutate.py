#!/usr/bin/env python3
"""review-265r3 mutants: the handback's (zz_mutate3_copy.py, the implementer's
mutate3.py verbatim) plus mine. Run from the worktree root.
  zz_review265r3_mutate.py NAME          apply in place, print touched paths
  zz_review265r3_mutate.py --hash NAME   SHA-256 committed | mutated"""
import hashlib, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import zz_mutate3_copy as m

EXPR_NODE = "                write_node(w, s, e, keep, false, &mut items);\n"
LINT = m.LINT
MINE = {
    # WA-1: the "ends the metering" exit used mid-walk, then the list rebuilt.
    "RT-expr": [(m.EXPR, [(EXPR_NODE, EXPR_NODE +
        "                let zz_v = std::mem::take(&mut stack).into_vec();\n"
        "                std::hint::black_box(zz_v.iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n"
        "                stack.extend(zz_v);\n"
        "                stack.bind(w.digest_work.expr());\n", 1)])],
    "RT-chain": [(m.UNITS, [(m.CHAIN_D,
        "            let zz_v = out.finish();\n"
        "            std::hint::black_box(zz_v.iter().any(|&prev| prev == d));\n"
        "            out = ChainList::with_buffer(Vec::new(), self.digest_work.chain());\n"
        "            for zz in zz_v {\n"
        "                out.push(zz);\n"
        "            }\n" + m.CHAIN_D, 1)])],
    # Kernel A: `bind` stops delivering the reads counted before it (re-pin needed for lint).
    "K-deliver": [(m.KA, [("            steps.add(self.total.get());\n", "            let _ = self.total.get();\n", 1)])],
    # Clause 7 forgets `core` and `alloc`.
    "M-core-alloc": [(LINT, [("            .filter(|n| matches!(*n, \"std\" | \"core\" | \"alloc\") || idents.contains(n))\n",
                              "            .filter(|n| matches!(*n, \"std\") || idents.contains(n))\n", 1)])],
    # Clause 6 counts a build script as a library target.
    "M-custom-build": [(LINT, [("matches!(k, \"bin\" | \"example\" | \"test\" | \"bench\" | \"custom-build\")",
                                "matches!(k, \"bin\" | \"example\" | \"test\" | \"bench\")", 1)])],
    # Clause 4 lets `derive` through.
    "M-attr-derive": [(LINT, [("const ATTRIBUTES: &[&str] = &[\"inline\", \"allow\", \"expect\", \"doc\", \"cfg\"];",
                               "const ATTRIBUTES: &[&str] = &[\"inline\", \"allow\", \"expect\", \"doc\", \"cfg\", \"derive\"];", 1)])],
}
m.MUTANTS.update(MINE)

if __name__ == "__main__":
    if sys.argv[1] == "--hash":
        h = lambda b: hashlib.sha256(b).hexdigest()
        for name in sys.argv[2:]:
            for path, s in m.mutate(name, False).items():
                print(f"{name} | {path} | {h(open(path,'rb').read())} | {h(s.encode())}")
    else:
        print(" ".join(m.mutate(sys.argv[1], True)))
