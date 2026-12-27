namespace llvm { int other() { return 1; } }
int use() { return llvm::other(); }
