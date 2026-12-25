struct B { int k; B(int) noexcept; };
struct [[nodiscard]] D : public B {
  int m = 1, w : 3;
  static int s;
  D(int a) : B(a), m{2} { ; }
  int f(int i = 0) const { return this->m + k; }
  enum E { e1, e2 = 5 };
};
namespace n { int v[2] = {1, 2}; void operator+(D, D); }
using namespace n;
namespace nn = n;
using n::v;
using A = int;
static_assert(sizeof(A) > 1, "small");
template <class T, int N> int t(T x) { return x + N; }
int g(int a, D d, D *p) {
  int i = 0, *q = &i;
  if (int c = a; c) i++; else --i;
  switch (a) { case 1: break; default: a += 2; }
  while (a < 3) { continue; }
  do a--; while (a);
  for (int j = 0; j != 2; ++j) goto out;
  for (int x : v) i = x ? x : *q;
  d + *p;
  try { throw D(1); } catch (const B &b) { delete p; }
  [&, y = 2](int z) { return (z) + y; }(static_cast<int>(v[0])), new D(4);
  asm("");
out:
  return t<int, 3>(d.f()) + int(noexcept(a));
}
