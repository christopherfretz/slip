import sys
# usage: mut.py <file> <old-file> <new-file>
p, o, n = sys.argv[1], open(sys.argv[2]).read(), open(sys.argv[3]).read()
s = open(p).read()
c = s.count(o)
if c != 1:
    sys.exit(f"pattern count {c} in {p}")
open(p, 'w').write(s.replace(o, n))
print("applied", p)
