namespace legacy { struct S { int v; };
template <class F> int run(F f, S s) { return f(s); }
inline int f(S s) {
  auto p = [](S x) { return x.v; };
  auto g1 = [](auto x) { return x.v + 1; };
  auto g2 = [](auto x) { return x.v + 2; };
  return run(p, s) + 10 * run(g1, s) + 100 * run(g2, s);
} }
int main() { return legacy::f(legacy::S{1}) == 321 ? 0 : 1; }
