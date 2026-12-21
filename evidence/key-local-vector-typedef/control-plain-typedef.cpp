namespace llvm { inline unsigned PowerOf2Ceil(unsigned x) { return x; } }
static inline float load2(const void *p) {
  typedef float F;
  F b = *(const F *)p;
  return b;
}
unsigned use(unsigned n) { return llvm::PowerOf2Ceil(n); }
