import sys
f='$NOTES/594-files/pr-r2.md'
s=open(f).read()
for k,v in {'RESULTS_TABLE':'''120 programs with one or more openings in an invocation, at C++23 in both modes:
none ends with `fold_error`. All 87 published images were built and run with
clang++ 19 and g++ 14, return the value of their source and verify.'''}.items():
    assert s.count(k)==1; s=s.replace(k,v)
open(f,'w').write(s)
