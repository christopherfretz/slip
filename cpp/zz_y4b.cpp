#include <cstdio>
struct S { int bf : 4; };
constexpr bool K = true;
int x = 1; S s{3}; volatile int vy = 2;
int rd(const int& r) { x = 5; return r; }
int b1() { const int& r = K ? x : s.bf; x = 5; return r; }
int a1() { const int& r = x; x = 5; return r; }
int b4() { return rd(K ? x : s.bf); }
int a4() { return rd(x); }
int main() {
  int r[8]; int i = 0;
  x = 1; r[i++] = b1(); x = 1; r[i++] = a1();
  x = 1; r[i++] = b4(); x = 1; r[i++] = a4();
  std::printf("b1/a1 %d %d  b4/a4 %d %d\n", r[0], r[1], r[2], r[3]);
}
