extern "C" {
  inline int p5_host() { auto l = [] { extern int p5_lv; return p5_lv; }; return l(); }
  namespace n5 { inline int p5_host2() { auto l = [] { extern int p5_lv2; return p5_lv2; }; return l(); } }
}
int p5_lv = 1;
extern "C" int p5_lv2 = 2;
int p5_use() { return p5_host() + n5::p5_host2(); }
