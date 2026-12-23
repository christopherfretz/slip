namespace llvm { inline int cand(long) { return 0; } inline int use() { int a = cand(1); return a + pick<Tag>(0); } }
