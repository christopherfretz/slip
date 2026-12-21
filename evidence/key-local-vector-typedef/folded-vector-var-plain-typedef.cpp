namespace llvm { inline unsigned PowerOf2Ceil(unsigned x) { return x; } }
void f() {
  typedef int I;
  I i;
  float v __attribute__((__vector_size__(8)));
  (void)i; (void)v;
}
