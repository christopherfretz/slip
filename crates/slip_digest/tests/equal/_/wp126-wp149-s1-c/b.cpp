// std: c++20
// WP-126 / WP-149 S1 (c): `friend int B::f(const X&);` in a class template verifies under rename f -> g.
namespace n {
class X;
struct B { int g(const X&); };
template <class T> class Y { int p = 3; friend int B::g(const X&); };
class X { int p = 3; friend int n::B::g(const X&); };
int B::g(const X& x) { Y<int> y; (void)y; return x.p; }
}
int u() { n::B b; n::X* x = nullptr; return x ? b.g(*x) : 0; }
