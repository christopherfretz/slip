// Before/after for e10 (decltype(auto)) and e11 (lambda capture); EDIT=1 is the edited program.
#include <cstdio>
constexpr bool K = true;
#if EDIT
#define SEL(a, b) a
#define SELP(a, b) a
#else
#define SEL(a, b) K ? a : b
#define SELP(a, b) (K ? a : b)
#endif
int x = 1, y = 2;
struct SM { int m; } sm{1}, sn{2};
int b1() { x = 1; decltype(auto) r = SEL(x, y); r = 5; return x; }
int b2() { sm.m = 1; decltype(auto) r = SEL(sm.m, sn.m); r = 7; return sm.m; }
decltype(auto) b3() { return SEL(sm.m, sn.m); }
int b3u() { sm.m = 1; const auto& rr = b3(); sm.m = 9; return rr; }
#if EDIT
int b5() { x = 1; decltype(auto) r = (x); r = 5; return x; }
#else
int b5() { x = 1; decltype(auto) r = K ? (x) : 1; r = 5; return x; }
#endif
int cnt = 0;
struct N { int v; N(int v) : v(v) {} N(const N& o) : v(o.v) { ++cnt; } };
int l1() { cnt = 0; N a(1), b(2); auto l = [=] { return SELP(a, b).v; }; (void)l; return cnt; }
#if EDIT
int l2() { cnt = 0; N a(1), b(2); auto l = [=] { return a.v; }; (void)l; return cnt; }
#else
int l2() { cnt = 0; N a(1), b(2); auto l = [=] { if (K) return a.v; else return b.v; }; (void)l; return cnt; }
#endif
int l3() { int a = 1, b = 2; auto l = [=] { return SEL(a, b); }; return sizeof(l); }
int l4() { cnt = 0; N a(1), b(2); auto l = [=] { return SEL(a.v, b.v); }; (void)l; return cnt; }
int main() { printf("EDIT=%d b1=%d b2=%d b3u=%d b5=%d l1=%d l2=%d l3=%d l4=%d\n", EDIT, b1(), b2(), b3u(), b5(), l1(), l2(), l3(), l4()); }
