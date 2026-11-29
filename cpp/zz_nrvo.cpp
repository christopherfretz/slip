#include <cstdio>
constexpr bool K = true;
struct M { int s = 0; M() {} M(const M&) : s(1) {} M(M&&) : s(2) {} };
#if EDIT
M n1() { M a, b; { return a; } }
struct T { int m = 1; unsigned long g() { auto l = [&] { { return 1; } }; return sizeof(l); } };
int n3() { int a = 1, b = 2; auto l = [&] { return a; }; return sizeof(l); }
#else
M n1() { M a, b; if (K) return a; else return b; }
struct T { int m = 1; unsigned long g() { auto l = [&] { if (K) return 1; else return m; }; return sizeof(l); } };
int n3() { int a = 1, b = 2; auto l = [&] { return K ? a : b; }; return sizeof(l); }
#endif
int main() { T t; printf("EDIT=%d n1.s=%d n2=%lu n3=%d\n", EDIT, n1().s, t.g(), n3()); }
