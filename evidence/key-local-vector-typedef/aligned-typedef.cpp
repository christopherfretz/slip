namespace llvm { inline unsigned PowerOf2Ceil(unsigned x) { return x; } }
void f() {
  typedef int I __attribute__((aligned(8)));
  I a;
  (void)a;
}
