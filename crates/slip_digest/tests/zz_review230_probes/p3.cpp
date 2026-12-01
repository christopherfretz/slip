extern "C" {
  extern "C++" { int p3_cpp_in_c(int) { return 1; } int p3_cppvar = 2; }
  int p3_c_fn(int) { return 3; }
  namespace n3 { extern "C++" { int p3_cpp_ns(int) { return 4; } } int p3_c_ns(int) { return 5; } }
  extern "C++" { inline int p3_host() { extern int p3_blk_cpp; return p3_blk_cpp; } }
}
int p3_blk_cpp = 1;
int p3_use() { return p3_host(); }
