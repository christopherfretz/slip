namespace llvm { inline unsigned PowerOf2Ceil(unsigned x) { return x; } }
void f() {
  typedef float v2f __attribute__((__vector_size__(8)));
  v2f b;
  (void)b;
}
