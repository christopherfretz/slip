namespace llvm { inline unsigned PowerOf2Ceil(unsigned x) { return x; } }
void f() {
  float b __attribute__((__vector_size__(8)));
  (void)b;
}
