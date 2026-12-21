namespace llvm { inline unsigned PowerOf2Ceil(unsigned x) { return x; } }
typedef float v2f __attribute__((__vector_size__(8)));
float f() {
  v2f b = {};
  return b[0];
}
unsigned use(unsigned n) { return llvm::PowerOf2Ceil(n); }
