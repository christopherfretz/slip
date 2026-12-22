# trim-generate.py <slip checkout>: keep only the generate targets that the slice and the closure read (all made by llvm-min-tblgen).
# Needed at C++23: llvm-tblgen itself (utils/TableGen/Common/GlobalISel) does not compile with clang++-19 there, and is outside both.
import re,sys
p=sys.argv[1]+'/bench/corpora.toml'; t=open(p).read()
t,n=re.subn(r'^generate = \[\n.*?^\]\n','''generate = [
  "intrinsics_gen", "omp_gen", "acc_gen", "vt_gen", "llvm_vcsrevision_h",
  "AArch64TargetParserTableGen", "ARMTargetParserTableGen", "RISCVTargetParserTableGen",
]
''',t,count=1,flags=re.S|re.M)
assert n==1; open(p,'w').write(t)
