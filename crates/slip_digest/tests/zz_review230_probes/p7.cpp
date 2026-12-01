struct P7 { int p, q; };
extern "C" { auto [p7a, p7b] = P7{1, 2}; namespace n7 { auto [p7c, p7d] = P7{3, 4}; } }
int p7_use() { return p7a + n7::p7c; }
