struct T2 { int a; int b; };
T2 mk();
struct Poly { virtual ~Poly(); }; extern Poly& poly;
namespace std { class type_info { public: const char* name() const; }; }
void f() {
  int i = 0; const int ci = 1; T2 t{};
  auto l1 = [i] { return i; };
  auto l2 = [&i] { i = 1; };
  auto l3 = [=] { return i; };
  auto l4 = [&] { return i; };
  auto l5 = [j = i] { return j; };
  auto l6 = [&j = i] { j = 1; };
  auto l7 = [&] { return sizeof(i); };
  auto [x, y] = t;
  auto& [rx, ry] = t;
  x = 1; rx = 2; int q = x;
  (void)typeid(i); (void)typeid(poly);
  for (int k = 0; k < i; ++k) {}
  static_cast<void>(i);
  int z = ({ i; });
}
template<class U> void d(U u, int i) {
  u = 1; int a = u; g0(u); u + 1; bv0(i, u); u.m(i); i = u; i; int b = i; u(i); &u; u++;
}
struct M { int a; M(int i) : a(i) {} int get() { return a; } int gc() const { return this->a; } };
struct N { int& r; int c; N(int& i) : r(i), c(i) {} };
