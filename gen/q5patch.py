import sys
p = sys.argv[1]
s = open(p).read()
old = "        let done = seen.is_empty();\n        rounds.push(seen);\n"
assert s.count(old) == 1
new = """        // Q5 (proposed): a root opening refused at its own bounds writes no run anywhere
        // in its subtree, in every round (`spec/migrate.md` §4.4 nesting split, MF-A).
        for part in out.file_parts.values() {
            let bl = &part.blocks;
            for b in bl {
                let nested = bl.iter().any(|o| {
                    o.open_offset != b.open_offset
                        && o.body_lo <= b.open_offset
                        && b.close_offset <= o.body_hi
                });
                if nested || !b.refusals.iter().any(|r| r.lo == b.open_offset && r.hi == b.close_offset) {
                    continue;
                }
                for c in bl.iter().filter(|c| b.open_offset <= c.open_offset && c.close_offset <= b.close_offset) {
                    assert!(c.runs.is_empty(), "{tag}: runs at {} under a root refused at {}", c.open_offset, b.open_offset);
                }
            }
        }
""" + old
s = s.replace(old, new)
open(p, 'w').write(s)
