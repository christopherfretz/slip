import sys
p = sys.argv[1]
s = open(p).read()
a = "                if !uncovered {\n                    continue;\n                }"
b = a + """
                if options.wraps == Wraps::Wired {
                    for &b in subtree {
                        for m in &direct_stayers[b] {
                            let cov = runs_all[b].iter().any(|run| run.lo <= m.lo && m.hi <= run.hi);
                            if !cov && !block_refused[b] && !refused_spans_all[b].contains(&(m.lo, m.hi)) {
                                panic!("ZZ252-GAP: file {} block {} stayer {}..{} not covered, block not refused, span not refused; runs {:?}", String::from_utf8_lossy(file), ordered[b].0, m.lo, m.hi, runs_all[b]);
                            }
                        }
                    }
                }"""
assert s.count(a) == 1
s = s.replace(a, b)
open(p, "w").write(s)
