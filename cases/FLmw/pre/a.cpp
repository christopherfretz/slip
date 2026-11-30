namespace llvm { int x() { return 1; } namespace cl { int y() { return 2; } int z() { return 3; } } int use() { return x() + cl::y() + cl::z(); } }
