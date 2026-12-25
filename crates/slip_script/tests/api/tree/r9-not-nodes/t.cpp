struct S *p;
struct P { int x, y; };
P make() { return P{1, 2}; }
void f() {
  auto [a, b] = make();
  P q = {.x = 3, .y = a};
}
using A = struct { int m; };
