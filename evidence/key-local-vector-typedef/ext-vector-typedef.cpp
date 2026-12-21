namespace llvm { inline unsigned PowerOf2Ceil(unsigned x) { return x; } }
void f() {
  typedef float v2f __attribute__((ext_vector_type(2)));
  v2f a;
  (void)a;
}
