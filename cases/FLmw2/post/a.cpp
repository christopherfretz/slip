namespace llvm { int x() { return 1; } int y() { return 2; } namespace cl { int z() { return 3; } } int use() { return x() + y() + cl::z(); } }
