namespace llvm {
inline unsigned PowerOf2Ceil(unsigned x) { return x; }
}

static inline float load2(const void *p) {
  typedef float v2f __attribute__((__vector_size__(8)));
  struct S {
    v2f u;
  } __attribute__((__packed__, __may_alias__));
  v2f b = ((const S *)p)->u;
  return b[0];
}

unsigned use(unsigned n) { return llvm::PowerOf2Ceil(n); }
